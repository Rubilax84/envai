//! The watch and its quarantine for another program, as JSON: `envai watch
//! --json`. Paths and what was found stand as they are, so whoever shows
//! them makes them safe to show; envai's own words need nothing.

use std::path::Path;

use serde_json::{Value, json};

use crate::core::asker;
use crate::core::scan::shown as safe;
use crate::core::watch::quarantine::{self, Manifest, Noted};
use crate::core::watch::sweep::Left;

use super::reasons::plain;

/// Raised when what is already there changes its meaning or goes; more may
/// be added without it.
const VERSION: u32 = 1;

pub fn json(is_on: bool, last: Option<&str>, kept: &[(String, Manifest)], left: &Left) -> Value {
    json!({
        "version": VERSION,
        "isOn": is_on,
        "lastRun": last,
        "quarantine": kept.iter().map(|(id, manifest)| item(id, manifest)).collect::<Vec<_>>(),
        "left": left.iter().map(|(path, why)| json!({ "path": text(path), "why": why })).collect::<Vec<_>>(),
    })
}

/// What a person is asked where envai has no terminal: whether to put `id`
/// back and trust it. `links` in it are neither read nor trusted.
pub fn restore_asked(id: &str, manifest: &Manifest, links: &[String]) -> Value {
    json!({
        "version": asker::VERSION,
        "kind": "restore",
        "item": item(id, manifest),
        "links": links,
    })
}

/// What a run tells of, for a program that shows it in the system's place.
/// `notice` is made safe to show and short, as the system gets it.
pub fn told(notice: &str) -> Value {
    json!({ "version": asker::VERSION, "kind": "notice", "text": safe(notice) })
}

fn item(id: &str, manifest: &Manifest) -> Value {
    json!({
        "id": id,
        // What is shown to a person and what is put back are the same by it.
        "digest": manifest.digest(),
        "original": text(&manifest.original),
        "isTaken": quarantine::is_taken(&manifest.original),
        "movedAt": format!("{}Z", manifest.time),
        "profile": manifest.profile.as_deref().map(text),
        "envai": manifest.envai,
        "timesBefore": manifest.repeats,
        "files": manifest.file_names().collect::<Vec<_>>(),
        "findings": manifest.findings.iter().map(|noted| finding(manifest, noted)).collect::<Vec<_>>(),
    })
}

fn finding(manifest: &Manifest, noted: &Noted) -> Value {
    json!({
        "file": text(&noted.file),
        // None where a link led out of what was moved.
        "inside": manifest.inside(noted).as_deref().map(text),
        "line": (noted.line > 0).then_some(noted.line),
        "rule": noted.rule,
        "says": plain(&noted.rule),
        "text": noted.excerpt,
    })
}

/// A name that is no text cannot be in JSON as it is.
fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    fn noted(file: &Path, line: usize) -> Noted {
        Noted {
            file: file.into(),
            line,
            rule: "fetch-run".into(),
            excerpt: "a \u{202e} b".into(),
        }
    }

    #[test]
    fn it_tells_all_that_a_person_is_shown_before_a_yes() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("skills/demo");
        let outside = PathBuf::from("/elsewhere/run.sh");
        let manifest = Manifest {
            original: original.clone(),
            time: "2026-12-28T10:00:00".into(),
            files: BTreeMap::from([("SKILL.md".into(), "aa".into())]),
            findings: vec![noted(&original.join("SKILL.md"), 3), noted(&outside, 0)],
            profile: Some("/h/.claude".into()),
            envai: Some("1.2.3".into()),
            repeats: 2,
        };
        let kept = [("20261228-100000-demo".to_owned(), manifest.clone())];
        let left = vec![(PathBuf::from("/h/CLAUDE.md"), "why".to_owned())];
        let told = json(true, Some("a run"), &kept, &left.into_iter().collect());
        let item = json!({
            "id": "20261228-100000-demo",
            "digest": manifest.digest(),
            "original": original.to_str().unwrap(),
            "isTaken": false,
            "movedAt": "2026-12-28T10:00:00Z",
            "profile": "/h/.claude",
            "envai": "1.2.3",
            "timesBefore": 2,
            "files": ["SKILL.md"],
            "findings": [
                { "file": original.join("SKILL.md").to_str().unwrap(), "inside": "SKILL.md", "line": 3, "rule": "fetch-run", "says": "downloads code and runs it", "text": "a \u{202e} b" },
                { "file": "/elsewhere/run.sh", "inside": null, "line": null, "rule": "fetch-run", "says": "downloads code and runs it", "text": "a \u{202e} b" },
            ],
        });
        let whole = json!({
            "version": 1, "isOn": true, "lastRun": "a run", "quarantine": [item],
            "left": [{ "path": "/h/CLAUDE.md", "why": "why" }],
        });
        assert_eq!(told, whole);
        std::fs::create_dir_all(&original).unwrap();
        let told = json(true, None, &kept, &Left::default());
        assert_eq!(told["quarantine"][0]["isTaken"], true, "something is there");
    }

    #[test]
    fn a_question_holds_the_thing_as_it_is_listed_and_a_notice_its_words() {
        let manifest = Manifest {
            original: "/h/go.md".into(),
            time: "2026-12-28T10:00:00".into(),
            files: BTreeMap::from([(String::new(), "aa".into())]),
            findings: vec![],
            profile: None,
            envai: None,
            repeats: 0,
        };
        let asked = restore_asked("x", &manifest, &["to-key".into()]);
        assert_eq!(
            (&asked["version"], &asked["kind"]),
            (&1.into(), &"restore".into())
        );
        assert_eq!(asked["links"], json!(["to-key"]));
        let kept = [("x".to_owned(), manifest)];
        let listed = json(true, None, &kept, &Left::default());
        assert_eq!(asked["item"], listed["quarantine"][0]);
        assert_eq!(
            asked["item"]["files"],
            json!(["go.md"]),
            "one file by the name it had"
        );
        let notice = json!({ "version": 1, "kind": "notice", "text": "a\\u{001B}b" });
        assert_eq!(told("a\u{1b}b"), notice);
    }

    #[test]
    fn with_nothing_there_it_is_still_whole() {
        let told = json(false, None, &[], &Left::default());
        let whole =
            json!({ "version": 1, "isOn": false, "lastRun": null, "quarantine": [], "left": [] });
        assert_eq!(told, whole);
    }
}
