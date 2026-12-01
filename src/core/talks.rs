//! The conversations a profile had, as Claude wrote them down: enough of each
//! to find it again. Only the ends of a file are read, for it can be long.

use std::cmp::Reverse;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

use super::text::printable;

const KEPT_IN: &str = "projects";
const END: u64 = 64 * 1024;
/// So many are looked into for one that can be gone on with.
const LOOKED_AT: usize = 8;
const TITLE: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talk {
    pub id: String,
    pub folder: PathBuf,
    pub title: String,
    pub when: SystemTime,
}

/// The newest, the latest first.
pub fn recent(profile: &Path, most: usize) -> Vec<Talk> {
    let mut files: Vec<_> = files(profile).collect();
    files.sort_by_key(|(path, when)| (Reverse(*when), path.clone()));
    let looked = files.into_iter().take(most * LOOKED_AT);
    let talks = looked.filter_map(|(path, when)| talk(&path, when));
    talks.take(most).collect()
}

fn files(profile: &Path) -> impl Iterator<Item = (PathBuf, SystemTime)> {
    let projects = fs::read_dir(profile.join(KEPT_IN)).into_iter().flatten();
    let entries = projects
        .flatten()
        .flat_map(|project| fs::read_dir(project.path()).into_iter().flatten().flatten());
    entries.filter_map(|entry| {
        let meta = entry.metadata().ok().filter(fs::Metadata::is_file)?;
        let path = entry.path();
        let written = path.extension().is_some_and(|ending| ending == "jsonl");
        written.then_some((path, meta.modified().ok()?))
    })
}

fn talk(path: &Path, when: SystemTime) -> Option<Talk> {
    let lines = ends(path)?;
    let id = path.file_stem()?.to_str()?;
    let project = path.parent()?.file_name()?.to_str()?;
    let mut read = Found::default();
    for line in &lines {
        read.take(line, project);
    }
    let passed_by = [read.by_agent, read.by_program].contains(&Some(true));
    if passed_by || read.elsewhere || !is_an_id(id) {
        return None;
    }
    let title = read.custom.or(read.own).or(read.last).or(read.first)?;
    let title: String = title.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(Talk {
        id: id.into(),
        folder: read.folder.or(read.any_folder)?,
        title: printable(&title.chars().take(TITLE).collect::<String>()),
        when,
    })
}

/// It goes to Claude as an argument.
fn is_an_id(text: &str) -> bool {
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
        file.seek(SeekFrom::Start(END.max(long - END))).ok()?;
        file.take(END).read_to_end(&mut bytes).ok()?;
    }
    let lines = bytes.split(|byte| *byte == b'\n');
    Some(
        lines
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect(),
    )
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

/// What a person said first, and not what was said for them.
fn asked(line: &Value) -> Option<String> {
    let text = line["message"]["content"].as_str()?;
    let said = !text.starts_with('<') && line["isMeta"] != Value::Bool(true);
    said.then(|| text.to_owned())
}

/// Claude names the folder of a project by its path. A long one is cut.
fn kept_under(folder: &Path, project: &str) -> bool {
    let plain = |c: char| if c.is_ascii_alphanumeric() { c } else { '-' };
    let name: String = folder.to_string_lossy().chars().map(plain).collect();
    const LONGEST: usize = 200;
    name == project || (name.len() > LONGEST && project.starts_with(&name[..LONGEST]))
}
