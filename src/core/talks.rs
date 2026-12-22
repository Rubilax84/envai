//! The conversations a profile had, as Claude wrote them down: enough of each
//! to find it again. Only the ends of a file are read, for it can be long.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use super::agent::AgentKind;
use super::recall::entry::{Entry, EntryKind};
use super::recall::mask::mask;
use super::recall::transcript;
use super::sessions::Session;
use super::text::printable;

mod antigravity;
mod claude;
mod codex;

/// Does envai read this agent's conversation history?
pub(crate) fn has_history(agent: AgentKind) -> bool {
    matches!(agent, AgentKind::Claude | AgentKind::Codex)
}

pub(crate) const KEPT_IN: &str = "projects";
const END: u64 = 64 * 1024;
/// So many are looked into for one that can be gone on with.
const LOOKED_AT: usize = 8;
const TITLE: usize = 120;
const SHELL_MODE: &str = "<bash-input>";
/// Conversations kept for the history screen.
pub(crate) const HISTORY: usize = 50;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talk {
    pub id: String,
    pub folder: PathBuf,
    pub title: String,
    pub when: SystemTime,
}

/// Finds the conversations of one profile, and keeps what it read of them
/// for the next time.
pub(crate) trait Reader: Send {
    /// The newest, the latest first, and what the `running` sessions talk of
    /// where the agent keeps it.
    fn recent(&mut self, home: &Path, most: usize, running: &[Session]) -> Vec<Talk>;
}

pub(crate) fn reader(agent: AgentKind) -> Box<dyn Reader> {
    match agent {
        AgentKind::Claude => Box::new(claude::History::default()),
        AgentKind::Codex => Box::new(codex::History::default()),
        AgentKind::Antigravity => Box::new(antigravity::History::default()),
    }
}

/// The newest of a Claude profile, the latest first.
pub fn recent(profile: &Path, most: usize) -> Vec<Talk> {
    claude::History::default().recent(profile, most, &[])
}

fn files(profile: &Path) -> impl Iterator<Item = (PathBuf, SystemTime)> {
    let projects = fs::read_dir(profile.join(KEPT_IN)).into_iter().flatten();
    projects
        .flatten()
        .flat_map(|project| project_files(&project.path(), false))
}

/// The `.jsonl` transcripts in one project folder, and optionally its
/// `<session>/subagents/agent-*.jsonl` files. Symlinks are not followed.
pub(crate) fn project_files(project: &Path, include_subagents: bool) -> Vec<(PathBuf, SystemTime)> {
    let Ok(entries) = fs::read_dir(project) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_file() {
            if let Some(item) = jsonl_entry(&path, false) {
                found.push(item);
            }
        } else if include_subagents && kind.is_dir() {
            let subagents = path.join("subagents");
            let real_dir = fs::symlink_metadata(&subagents).is_ok_and(|found| found.is_dir());
            if let Some(subs) = real_dir.then(|| fs::read_dir(subagents).ok()).flatten() {
                for sub in subs.flatten() {
                    if sub.file_type().is_ok_and(|k| k.is_file())
                        && let Some(item) = jsonl_entry(&sub.path(), true)
                    {
                        found.push(item);
                    }
                }
            }
        }
    }
    found
}

fn jsonl_entry(path: &Path, agent_only: bool) -> Option<(PathBuf, SystemTime)> {
    if path.extension().is_none_or(|ending| ending != "jsonl") {
        return None;
    }
    if agent_only {
        let stem = path.file_stem()?.to_str()?;
        if !stem.starts_with("agent-") {
            return None;
        }
    }
    let meta = fs::metadata(path).ok()?;
    Some((path.to_path_buf(), meta.modified().ok()?))
}

/// What a transcript tells of its conversation.
struct Told {
    id: String,
    folder: PathBuf,
    title: String,
    /// Not an agent's or a program's own.
    is_a_persons: bool,
}

impl Told {
    fn at(&self, when: SystemTime) -> Talk {
        Talk {
            id: self.id.clone(),
            folder: self.folder.clone(),
            title: self.title.clone(),
            when,
        }
    }
}

/// None for one that went on under another number, or says nothing yet.
fn told(path: &Path) -> Option<Told> {
    let lines = ends(path)?;
    let id = path.file_stem()?.to_str()?;
    let project = path.parent()?.file_name()?.to_str()?;
    let mut read = Found::default();
    for line in &lines {
        read.take(line, project);
    }
    if read.elsewhere || !is_an_id(id) {
        return None;
    }
    // The last prompt stands in where the first is past what is read. Both
    // are masked while they are whole: a cut secret is known no more.
    let last = read.last.filter(|last| !last.starts_with('<'));
    let said = || read.first.or_else(|| last.map(|last| mask(&last)));
    let title = read.custom.or(read.own).or_else(said)?;

    Some(Told {
        id: id.into(),
        folder: read.folder.or(read.any_folder)?,
        title: clean(&title),
        is_a_persons: ![read.by_agent, read.by_program].contains(&Some(true)),
    })
}

pub(crate) fn label(folder: &Path, id: &str) -> String {
    let project = folder
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Codex");
    let short: String = id.chars().take(8).collect();
    let project: String = project.chars().take(TITLE - 9).collect();
    clean(&format!("{project} {short}"))
}

fn clean(title: &str) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    printable(&title.chars().take(TITLE).collect::<String>())
}

/// It goes to the agent as an argument.
pub(crate) fn is_an_id(text: &str) -> bool {
    let plain = text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain && text.starts_with(|c: char| c.is_ascii_alphanumeric())
}

/// What stands whole in the first part of the file and in the last.
fn ends(path: &Path) -> Option<Vec<Value>> {
    let mut file = File::open(path).ok()?;
    let long = file.metadata().ok()?.len();
    let mut bytes = Vec::new();
    file.by_ref().take(END).read_to_end(&mut bytes).ok()?;
    if long > END {
        bytes.push(b'\n');
        read_last(&mut file, long, END, &mut bytes)?;
    }
    Some(whole_lines(&bytes))
}

/// The lines that stand whole in the last `most` bytes of a transcript,
/// oldest first: a long one is not read from its start.
pub(crate) fn last_lines(path: &Path, most: u64) -> Option<Vec<Value>> {
    let mut file = File::open(path).ok()?;
    let long = file.metadata().ok()?.len();
    let mut bytes = Vec::new();
    read_last(&mut file, long, most, &mut bytes)?;
    Some(whole_lines(&bytes))
}

fn read_last(file: &mut File, long: u64, most: u64, bytes: &mut Vec<u8>) -> Option<()> {
    file.seek(SeekFrom::Start(long.saturating_sub(most))).ok()?;
    file.take(most).read_to_end(bytes).ok()?;
    Some(())
}

/// A line cut where the read began is no JSON, so it is left out.
fn whole_lines(bytes: &[u8]) -> Vec<Value> {
    let lines = bytes.split(|byte| *byte == b'\n');
    lines
        .filter_map(|line| serde_json::from_slice(line).ok())
        .collect()
}

/// What was come upon so far. Of a title the last counts.
#[derive(Default)]
struct Found {
    custom: Option<String>,
    own: Option<String>,
    last: Option<String>,
    first: Option<String>,
    /// The one the file is kept under, and any at all.
    folder: Option<PathBuf>,
    any_folder: Option<PathBuf>,
    /// An agent's or a program's, by the first line that says so or not.
    by_agent: Option<bool>,
    by_program: Option<bool>,
    /// It went on under another number.
    elsewhere: bool,
}

impl Found {
    fn take(&mut self, line: &Value, project: &str) {
        let text = |name: &str| line[name].as_str().map(str::to_owned);
        match line["type"].as_str() {
            Some("custom-title") => self.custom = text("customTitle").or(self.custom.take()),
            Some("ai-title") => self.own = text("aiTitle").or(self.own.take()),
            Some("last-prompt") => self.last = text("lastPrompt").or(self.last.take()),
            Some("user") if self.first.is_none() => self.first = asked(line),
            Some("continued-in") => self.elsewhere = true,
            _ => {}
        }
        if let Some(by) = line["entrypoint"].as_str() {
            self.by_program.get_or_insert(by.starts_with("sdk"));
        }
        if let Some(by_agent) = line["isSidechain"].as_bool() {
            self.by_agent.get_or_insert(by_agent);
        }
        let Some(folder) = text("cwd").map(PathBuf::from) else {
            return;
        };
        if self.folder.is_none() && kept_under(&folder, project) {
            self.folder = Some(folder.clone());
        }
        self.any_folder.get_or_insert(folder);
    }
}

/// What a person said in this line, as recall reads it: masked, and without
/// what was said for them. A command run in shell mode is no message.
fn asked(line: &Value) -> Option<String> {
    let raw = line["message"]["content"].as_str().unwrap_or_default();
    let is_a_command = raw.trim_start().starts_with(SHELL_MODE);
    let entries = || transcript::entries_from_str(&line.to_string());
    (!is_a_command).then(entries).and_then(first_words)
}

/// The first of them a person said. One that opens with a tag is a wrapper
/// of some program around the conversation.
fn first_words(entries: Vec<Entry>) -> Option<String> {
    entries
        .into_iter()
        .find(|entry| entry.kind == EntryKind::User && !entry.text.starts_with('<'))
        .map(|entry| entry.text)
}

/// Claude names a project folder by replacing every non-ASCII-alphanumeric
/// character with `-`.
pub fn slug(folder: &Path) -> String {
    folder
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// Claude names the folder of a project by its path. A long one is cut.
fn kept_under(folder: &Path, project: &str) -> bool {
    let name = slug(folder);
    const LONGEST: usize = 200;
    name == project || (name.len() > LONGEST && project.starts_with(&name[..LONGEST]))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn a_symlinked_subagents_folder_is_not_followed() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join("project");
        let elsewhere = dir.path().join("elsewhere");
        for folder in [
            project.join("one/subagents"),
            project.join("two"),
            elsewhere.clone(),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        for file in [
            project.join("one.jsonl"),
            project.join("one/subagents/agent-a.jsonl"),
            elsewhere.join("agent-b.jsonl"),
        ] {
            fs::write(file, "{}\n").unwrap();
        }
        symlink(&elsewhere, project.join("two/subagents")).unwrap();
        let mut found: Vec<_> = project_files(&project, true)
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        found.sort();
        assert_eq!(
            found,
            [
                project.join("one/subagents/agent-a.jsonl"),
                project.join("one.jsonl")
            ]
        );
        let alone: Vec<_> = project_files(&project, false)
            .into_iter()
            .map(|(path, _)| path)
            .collect();
        assert_eq!(alone, [project.join("one.jsonl")]);
    }
}
