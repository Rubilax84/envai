//! Bounded archive inspection, an archive inside one included. Member paths
//! are display names only.
use super::{Finding, Kind, Taken, archives, checked, read, zip};
use std::{
    ffi::{OsStr, OsString},
    io::Read,
    path::Path,
};

pub const TOTAL: usize = 8 * 1024 * 1024;
pub const COUNT: usize = 2000;
pub const RATIO: usize = 200;
/// How deep an archive may lie: in one that is in the file itself.
const DEEPEST: usize = 2;

pub fn scan(path: &Path, data: &[u8], hash: &str) -> Option<Vec<Finding>> {
    let mut opened = Opened {
        hash,
        members: TOTAL,
        inflated: TOTAL,
        count: COUNT,
        findings: Vec::new(),
    };
    opened.archive(path.as_os_str(), data, 0)?;
    Some(opened.findings)
}

/// A file opened with all the archives in it: what is left of its limits,
/// which they share, and what was found.
struct Opened<'a> {
    hash: &'a str,
    /// Bytes of members.
    members: usize,
    /// Bytes gzip may still give: an archive of nothing but padding costs
    /// no member.
    inflated: usize,
    count: usize,
    findings: Vec<Finding>,
}

impl Opened<'_> {
    /// Reads the archive named `label`; none where any of it cannot be.
    fn archive(&mut self, label: &OsStr, data: &[u8], depth: usize) -> Option<()> {
        let name = label.to_string_lossy().to_ascii_lowercase();
        if archives::is_zip(&name) {
            return zip::visit(data, |name, bytes| self.member(label, name, bytes, depth));
        }
        if name.ends_with(".tgz") || name.ends_with(".tar.gz") {
            let limit = self.inflated.min(data.len().saturating_mul(RATIO));
            let mut plain = Vec::new();
            let mut decoder = flate2::bufread::GzDecoder::new(data);
            (&mut decoder)
                .take(limit as u64 + 1)
                .read_to_end(&mut plain)
                .ok()?;
            if plain.len() > limit || !decoder.get_ref().is_empty() {
                return None;
            }
            self.inflated -= plain.len();
            return self.tar(label, &plain, depth);
        }
        name.ends_with(".tar")
            .then(|| self.tar(label, data, depth))?
    }

    fn tar(&mut self, label: &OsStr, raw: &[u8], depth: usize) -> Option<()> {
        if raw.len() < 1024 || !raw.len().is_multiple_of(512) || !raw.ends_with(&[0; 1024]) {
            return None;
        }
        let mut archive = tar::Archive::new(raw);
        for (i, entry) in archive.entries().ok()?.raw(true).enumerate() {
            let mut entry = entry.ok()?;
            if i >= COUNT || entry.size() > read::LARGEST {
                return None;
            }
            let ty = entry.header().entry_type();
            if ty.is_dir() && entry.size() == 0 {
                continue;
            }
            if !ty.is_file() {
                return None;
            }
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).ok()?;
            self.member(label, entry.path().ok()?.to_str()?, &bytes, depth)?;
        }
        archive.into_inner().iter().all(|b| *b == 0).then_some(())
    }

    /// Reads `name`, a member of the archive `of`.
    fn member(&mut self, of: &OsStr, name: &str, bytes: &[u8], depth: usize) -> Option<()> {
        self.members = self.members.checked_sub(bytes.len())?;
        self.count = self.count.checked_sub(1)?;
        if name.len() > 1024 || name.contains('\0') {
            return None;
        }
        let inner = Path::new(name);
        let mut label = OsString::from(of);
        label.push("!");
        label.push(name);
        if archives::named(inner) {
            return match depth + 1 < DEEPEST {
                true => self.archive(&label, bytes, depth + 1),
                false => None,
            };
        }
        // An archive under another name is hidden, not packed.
        if bytes.starts_with(b"PK\x03\x04") || bytes.get(257..262) == Some(b"ustar") {
            return None;
        }
        if read::is_shown(bytes) {
            return Some(());
        }
        if !read::is_text(bytes) || read::is_program(bytes) {
            return None;
        }
        let taken = Taken {
            path: label.into(),
            kind: Kind::of(inner),
            in_tree: false,
        };
        self.findings
            .extend(checked(&taken, bytes, self.hash, None));
        Some(())
    }
}
