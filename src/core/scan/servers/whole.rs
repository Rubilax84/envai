//! A file of servers as a whole: what it is trusted by, what a judge is given
//! of it, and what of its text no line of a server tells.

use std::path::Path;

use super::super::read::{self, sha256};
use super::{Kind, LARGEST, every, found, identity, kind, masked, may_be_bare, taken_out, written};
use crate::core::recall::mask::mask;

/// The SHA-256 of the servers alone, where the file at the real path `path`
/// is trusted by them: an agent's state, and a list that holds nothing
/// beside them. None where it is trusted by its `bytes`.
pub fn sha256_of(path: &Path, bytes: &[u8]) -> Option<String> {
    let is_state = kind(path)? == Kind::State;
    let largest = if is_state { LARGEST } else { read::LARGEST };
    if bytes.len() as u64 > largest {
        return None;
    }
    let found = found(path, bytes).ok()?;
    (is_state || !found.beside).then(|| sha256(&identity(&found)))
}

/// Whether the file of servers at the real path `path` can be read as one,
/// and holds what a judge may read.
pub fn is_for_judge(path: &Path, bytes: &[u8]) -> bool {
    found(path, bytes).is_ok_and(|found| !found.is_empty())
}

/// What a judge is given of the file of servers at the real path `path`:
/// each server as it is shown, and of a list its text too, with the same
/// values masked; nothing where it holds nothing. None where it cannot be
/// read as one: the rules told of that.
pub fn for_judge(path: &Path, bytes: &[u8]) -> Option<String> {
    let found = found(path, bytes).ok()?;
    let lines = every(&found).shown.into_iter();
    let lines: String = lines.map(|line| line + "\n").collect();
    if kind(path) == Some(Kind::State) || found.is_empty() {
        return Some(lines);
    }
    let text = mask(&masked(&read::decoded(bytes)));
    Some(format!("{lines}\n{text}"))
}

/// The text of a file of these names with what its servers' lines hold
/// masked, and what may be secret; all but that where its servers cannot be
/// read, as nothing was told of them.
pub fn untold<'a>(names: impl IntoIterator<Item = &'a Path>, bytes: &[u8]) -> String {
    let text = read::decoded(bytes);
    let bare = names.into_iter().any(may_be_bare);
    match taken_out(bare, bytes) {
        Ok(found) => written::untold(&text, found.is_bare),
        Err(_) => masked(&text),
    }
}
