//! What a person is asked of a start that a danger stops, as JSON for the
//! program that asks in envai's place. Paths and what was found stand as
//! they are: whoever shows them makes them safe to show.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::core::asker;
use crate::core::scan::{Finding, Severity};
use crate::ui::watch::{meaning, plain};

/// A file with a danger, and all that was found in it: a yes is to the whole
/// of it, as it was read.
pub struct StoppedFile<'a> {
    pub file: &'a Path,
    sha256: &'a str,
    found: Vec<&'a Finding>,
}

impl<'a> StoppedFile<'a> {
    /// Every file of `found` with a danger, in the order found. None where
    /// one could not be read, or was read as two different things: a yes to
    /// the rest would start nothing.
    pub fn all_of(found: &'a [Finding]) -> Option<Vec<Self>> {
        let mut files: Vec<Self> = Vec::new();
        for danger in found
            .iter()
            .filter(|it| it.rule.severity == Severity::Danger)
        {
            if files.iter().any(|known| known.file == danger.file) {
                continue;
            }
            let sha256 = danger.sha256.as_deref()?;
            let found: Vec<_> = found.iter().filter(|it| it.file == danger.file).collect();
            if found.iter().any(|it| it.sha256.as_deref() != Some(sha256)) {
                return None;
            }
            files.push(Self {
                file: &danger.file,
                sha256,
                found,
            });
        }
        (!files.is_empty()).then_some(files)
    }

    /// What is trusted on a yes.
    pub fn as_read(&self) -> (PathBuf, String) {
        (self.file.to_path_buf(), self.sha256.to_owned())
    }
}

/// Whether `title` may start in `cwd`, with `files` trusted as they are.
pub fn start_asked(title: &str, cwd: &Path, files: &[StoppedFile]) -> Value {
    json!({
        "version": asker::VERSION,
        "kind": "start",
        "start": {
            "agent": title,
            "folder": cwd.to_string_lossy(),
            "files": files.iter().map(file).collect::<Vec<_>>(),
        },
    })
}

/// Said at the terminal while the answer is waited for.
pub fn asked_at_a_start(title: &str, files: usize) -> String {
    let what = match files {
        1 => "a file it would read could make it harm you".to_owned(),
        _ => format!("{files} files it would read could make it harm you"),
    };
    format!("{title} waits, as {what}. You are asked on the screen; Ctrl+C ends the start")
}

fn file(stopped: &StoppedFile) -> Value {
    json!({
        "path": stopped.file.to_string_lossy(),
        "digest": stopped.sha256,
        "findings": stopped.found.iter().map(|it| finding(it)).collect::<Vec<_>>(),
    })
}

fn finding(found: &Finding) -> Value {
    let is_danger = found.rule.severity == Severity::Danger;
    json!({
        "file": found.file.to_string_lossy(),
        "line": (found.line > 0).then_some(found.line),
        "rule": found.rule.id,
        "says": match is_danger {
            true => plain(found.rule.id),
            false => found.rule.why.into(),
        },
        "means": is_danger.then(|| meaning(found.rule.id)).flatten(),
        "text": found.excerpt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scan::{README_COMMAND, Rule, STOPPED, UNREADABLE};

    fn found(file: &str, sha256: Option<&str>, rule: &'static Rule) -> Finding {
        Finding {
            file: file.into(),
            line: 3,
            rule,
            excerpt: "x".into(),
            sha256: sha256.map(str::to_owned),
        }
    }

    #[test]
    fn each_file_with_a_danger_is_asked_of_once_with_all_found_in_it() {
        let all = [
            found("/quiet", Some("q"), &README_COMMAND),
            found("/a", Some("a"), &README_COMMAND),
            found("/a", Some("a"), &STOPPED),
            found("/b", Some("b"), &UNREADABLE),
            found("/a", Some("a"), &UNREADABLE),
        ];
        let files = StoppedFile::all_of(&all).unwrap();
        let read: Vec<_> = files.iter().map(StoppedFile::as_read).collect();
        assert_eq!(read, [("/a".into(), "a".into()), ("/b".into(), "b".into())]);
        let asked = start_asked("Claude", Path::new("/work"), &files);
        assert_eq!(asked["kind"], "start");
        assert_eq!(asked["start"]["agent"], "Claude");
        assert_eq!(asked["start"]["folder"], "/work");
        let first = &asked["start"]["files"][0];
        assert_eq!(
            (&first["path"], &first["digest"]),
            (&"/a".into(), &"a".into())
        );
        let found = first["findings"].as_array().unwrap();
        let says: Vec<_> = found
            .iter()
            .map(|it| it["says"].as_str().unwrap())
            .collect();
        assert_eq!(
            says,
            [
                README_COMMAND.why,
                &plain(STOPPED.id),
                &plain(UNREADABLE.id)
            ]
        );
        assert!(found[0]["means"].is_null() && found[1]["means"].is_string());
        assert_eq!(found[0]["line"], 3);
    }

    #[test]
    fn what_a_yes_could_not_start_is_not_asked_of() {
        let none = |found: &[Finding]| StoppedFile::all_of(found).is_none();
        assert!(none(&[]));
        assert!(none(&[found("/a", Some("a"), &README_COMMAND)]));
        assert!(none(&[
            found("/a", Some("a"), &STOPPED),
            found("/b", None, &UNREADABLE)
        ]));
        let twice = [
            found("/a", Some("a"), &STOPPED),
            found("/a", Some("other"), &STOPPED),
        ];
        assert!(none(&twice), "read as two different things");
    }

    #[test]
    fn the_terminal_says_who_waits_and_why() {
        assert!(asked_at_a_start("Claude", 1).starts_with("Claude waits, as a file"));
        assert!(asked_at_a_start("Codex", 2).contains("2 files"));
    }
}
