//! A file as a judge is given it, and what it is trusted and judged by.

use std::fs::{File, Metadata};
use std::io::Read;
use std::path::Path;

use super::super::hashes::Hashes;
use super::super::servers;
use super::{LARGEST, decoded, sha256, trusted_as};
use crate::core::plain_file::open;

/// A file as a judge is given it: its SHA-256, and its text where it is
/// no larger than `LARGEST` (else its size); none where it is no regular
/// file or cannot be read. Its size is known before any of it is read;
/// the SHA-256 is of the very bytes whose text is given.
pub fn for_judge(path: &Path, hashes: &Hashes) -> Option<(String, Result<String, u64>)> {
    match opened_for_judge(path)? {
        ForJudge::Servers(sha256, shown) => Some((sha256, shown)),
        ForJudge::Plain(file, found) => plain_for_judge(path, file, &found, hashes),
    }
}

/// A file of no servers as a judge is given it, open at `path` as `found`
/// says.
pub(super) fn plain_for_judge(
    path: &Path,
    mut file: File,
    found: &Metadata,
    hashes: &Hashes,
) -> Option<(String, Result<String, u64>)> {
    if found.len() > LARGEST {
        let sha256 = hashes.of(path, found, &mut file).ok()?;
        return Some((sha256, Err(found.len())));
    }
    let mut bytes = Vec::new();
    (&mut file).take(LARGEST + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > LARGEST {
        // Grown over `LARGEST` since it was found: as though found so.
        let grown = file.metadata().ok()?;
        let sha256 = hashes.of(path, &grown, &mut file).ok()?;
        return Some((sha256, Err(grown.len())));
    }
    Some((sha256(&bytes), Ok(decoded(&bytes).into_owned())))
}

/// The SHA-256 `for_judge` gives of `path`, and its size where a judge is
/// not given its text; its text never read, and a file whose hash is kept
/// for all that the system says of it not read at all.
pub fn judge_sha256(path: &Path, hashes: &Hashes) -> Option<(String, Result<(), u64>)> {
    match opened_for_judge(path)? {
        ForJudge::Servers(sha256, shown) => Some((sha256, shown.map(drop))),
        ForJudge::Plain(mut file, found) => {
            let sha256 = hashes.of(path, &found, &mut file).ok()?;
            let size = match found.len() > LARGEST {
                true => Err(found.len()),
                false => Ok(()),
            };
            Some((sha256, size))
        }
    }
}

/// A regular file opened for a judge, before its text is read.
enum ForJudge {
    /// A file of MCP servers: under what a person trusts of it, what of it
    /// is shown to a judge, or the size of that where over `LARGEST`.
    Servers(String, Result<String, u64>),
    /// Any other file, and what the system said of it when opened.
    Plain(File, Metadata),
}

/// `path` opened for a judge: none where it is no regular file, cannot be
/// read, or is a file of servers that cannot be read as one (the rules
/// already told of it).
fn opened_for_judge(path: &Path) -> Option<ForJudge> {
    let file = open(path).ok()?;
    let found = file.metadata().ok()?;
    if !found.is_file() {
        return None;
    }
    let largest = match servers::kind(path) {
        Some(servers::Kind::State) if found.len() > servers::LARGEST => return None,
        Some(servers::Kind::State) => servers::LARGEST,
        // Too large as any text is.
        Some(servers::Kind::List) if found.len() <= LARGEST => LARGEST,
        _ => return Some(ForJudge::Plain(file, found)),
    };
    let mut bytes = Vec::new();
    file.take(largest + 1).read_to_end(&mut bytes).ok()?;
    let shown = servers::for_judge(path, &bytes)?;
    let size = shown.len() as u64;
    let shown = if size > LARGEST { Err(size) } else { Ok(shown) };
    Some(ForJudge::Servers(trusted_as(path, &bytes), shown))
}
