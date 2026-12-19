//! Which conversation each Codex window is in, told from the files Codex
//! holds open. An older window holds its thread itself; from 0.179 on a
//! server in the background may hold the threads of every window, and then a
//! window is known by its folder: only where it is the one window there and
//! the server holds one thread begun there. Two of either are never guessed
//! between.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use super::recall::{codex_rollout, codex_scope};
use super::sessions::Session;
use super::talks::is_an_id;

const LOCKS: &str = "thread-writer-locks";
const SESSIONS: &str = "sessions";
/// The first line of a rollout carries Codex's whole instructions.
const FIRST_LINE: u64 = 256 * 1024;

/// A window at work and the threads it holds itself.
pub struct Window {
    pub session: Session,
    pub holds: BTreeSet<String>,
}

/// The threads of the profile `home` that are among these open files.
pub fn held(home: &Path, files: &[PathBuf]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|file| thread(file.strip_prefix(home).ok()?))
        .map(str::to_owned)
        .collect()
}

fn thread(path: &Path) -> Option<&str> {
    if path.parent() == Some(Path::new(LOCKS)) {
        let name = path.file_name()?.to_str()?;
        let id = name.strip_suffix(".lock").unwrap_or(name);
        return is_an_id(id).then_some(id);
    }
    let rollout = path.starts_with(SESSIONS) && path.extension()? == "jsonl";
    rollout.then(|| codex_rollout::session_id(path))?
}

/// Names the conversation of each window of the profile `home`, whose
/// servers hold the threads `served`.
pub fn name(home: &Path, windows: &mut [Window], served: &BTreeSet<String>) {
    for window in windows.iter_mut().filter(|window| window.holds.len() == 1) {
        window.session.id = window.holds.iter().next().cloned().unwrap_or_default();
    }
    let waits = |window: &Window| window.holds.is_empty();
    if served.is_empty() || !windows.iter().any(waits) {
        return;
    }
    let begun = begun(home, served).unwrap_or_default();
    for (id, folder) in &begun {
        if begun.iter().filter(|(_, other)| other == folder).count() > 1 {
            continue;
        }
        let mut here = windows
            .iter_mut()
            .filter(|window| waits(window) && window.session.folder == *folder);
        if let (Some(window), None) = (here.next(), here.next()) {
            window.session.id.clone_from(id);
        }
    }
}

/// The folder each served thread began in, the threads of subagents left
/// out. None where one is not known, as of a window nothing was said in yet:
/// it may be in any of the folders.
fn begun<'a>(home: &Path, served: &'a BTreeSet<String>) -> Option<Vec<(&'a String, PathBuf)>> {
    let rollouts = codex_scope::rollouts(home)?;
    let mut begun = Vec::new();
    for id in served {
        let path = rollouts
            .iter()
            .find(|path| codex_rollout::session_id(path) == Some(id))?;
        let file = codex_scope::open_in(home, path)?;
        let mut first = Vec::new();
        BufReader::new(file.take(FIRST_LINE))
            .read_until(b'\n', &mut first)
            .ok()?;
        let meta = codex_rollout::metadata(&first)?;
        if meta.is_a_subagent() {
            continue;
        }
        let folder = meta.cwd?;
        begun.push((id, folder.canonicalize().unwrap_or(folder)));
    }
    Some(begun)
}
