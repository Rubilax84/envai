//! Bounded archive inspection. Member paths are display names only.
use super::{Finding, Kind, Taken, archives, checked, read, zip};
use std::{io::Read, path::Path};

pub const TOTAL: usize = 8 * 1024 * 1024;
pub const COUNT: usize = 2000;
pub const RATIO: usize = 200;

pub fn scan(path: &Path, data: &[u8], hash: &str) -> Option<Vec<Finding>> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let mut findings = Vec::new();
    let mut remaining = TOTAL;
    let mut member = |name: &str, bytes: &[u8]| {
        remaining = remaining.checked_sub(bytes.len())?;
        let inner = Path::new(name);
        if name.len() > 1024
            || name.contains('\0')
            || archives::named(inner)
            || bytes.starts_with(b"PK\x03\x04")
            || bytes.starts_with(b"\x1f\x8b")
            || bytes.get(257..262) == Some(b"ustar")
        {
            return None;
        }
        if read::is_shown(bytes) {
            return Some(());
        }
        if !read::is_text(bytes) || read::is_program(bytes) {
            return None;
        }
        let mut label = path.as_os_str().to_owned();
        label.push("!");
        label.push(name);
        let taken = Taken {
            path: label.into(),
            kind: Kind::of(inner),
            in_tree: false,
        };
        findings.extend(checked(&taken, bytes, hash, None));
        Some(())
    };
    if name.ends_with(".zip") {
        zip::visit(data, &mut member)?;
    } else {
        let mut plain = Vec::new();
        let raw = if name.ends_with(".tgz") || name.ends_with(".tar.gz") {
            let limit = TOTAL.min(data.len() * RATIO);
            let mut decoder = flate2::bufread::GzDecoder::new(data);
            (&mut decoder)
                .take(limit as u64 + 1)
                .read_to_end(&mut plain)
                .ok()?;
            if plain.len() > limit || !decoder.get_ref().is_empty() {
                return None;
            }
            &plain[..]
        } else if name.ends_with(".tar") {
            data
        } else {
            return None;
        };
        if raw.len() < 1024 || raw.len() % 512 != 0 || !raw.ends_with(&[0; 1024]) {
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
            member(entry.path().ok()?.to_str()?, &bytes)?;
        }
        if archive.into_inner().iter().any(|b| *b != 0) {
            return None;
        }
    }
    Some(findings)
}
