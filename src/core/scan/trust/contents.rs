//! What a version of a plugin holds, as two versions of it are compared: by
//! the bytes of every file, but for what every update changes and what Claude
//! itself writes there. Each of these is left out only where it can hold no
//! words, as words there could tell an agent something.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::Value;

use super::super::{read, servers};
use super::{path_key, sha256_of_file};
use crate::core::plain_file;

/// The most files of a plugin that are compared.
const MOST: usize = 20_000;
/// The largest manifest read without its version.
const LARGEST: u64 = 1024 * 1024;
/// The largest note of Claude's own.
const NOTE: u64 = 256;

/// Every file of the version at `root` with its hash, and every link with
/// where it leads; none where it cannot all be read.
pub fn of(root: &Path) -> Option<BTreeMap<String, String>> {
    let mut held = BTreeMap::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).ok()? {
            let entry = entry.ok()?;
            let (path, kind) = (entry.path(), entry.file_type().ok()?);
            if kind.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path.strip_prefix(root).ok()?;
            if kind.is_file() && is_claudes_own(name, &path) {
                continue;
            }
            let hash = match kind.is_symlink() {
                true => format!("link to {}", path_key(&fs::read_link(&path).ok()?)),
                false if kind.is_file() => {
                    without_version(&path).or_else(|| sha256_of_file(&path).ok())?
                }
                false => return None,
            };
            held.insert(path_key(name).into_owned(), hash);
            if held.len() > MOST {
                return None;
            }
        }
    }
    Some(held)
}

/// Whether `file`, by `name` in its plugin, is where Claude notes that a
/// process of its uses the version: `.in_use/<pid>`, with the process and
/// when it began, and nothing else in it.
fn is_claudes_own(name: &Path, file: &Path) -> bool {
    let process = name.strip_prefix(".in_use").ok().and_then(Path::to_str);
    let Some(process) = process.and_then(|it| it.parse::<u64>().ok()) else {
        return false;
    };
    let bytes = plain_file::bytes_up_to(file, NOTE).ok();
    let note = bytes.and_then(|bytes| servers::each_key_once(&bytes));
    note.is_some_and(|note| {
        let began = note.get("procStart").and_then(Value::as_str);
        note.len() == 2
            && note.get("pid").and_then(Value::as_u64) == Some(process)
            && began.is_some_and(is_a_time)
    })
}

/// `Thu Dec 24 18:15:32 2026`, or a number: no word but a day's and a month's.
fn is_a_time(text: &str) -> bool {
    const NAMES: [&str; 19] = [
        "Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun", "Jan", "Feb", "Mar", "Apr", "May", "Jun",
        "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let is_number = |part: &str| part.bytes().all(|b| b.is_ascii_digit() || b == b':');
    let mut parts = text.split_ascii_whitespace();
    parts.all(|part| NAMES.contains(&part) || is_number(part))
}

/// The hash of a manifest but for the number of its version, which every
/// update changes. One with a key written twice is hashed as it stands: an
/// agent that opens it reads both.
fn without_version(file: &Path) -> Option<String> {
    const MANIFESTS: [&str; 3] = ["plugin.json", "package.json", "gemini-extension.json"];
    let name = file.file_name()?.to_str()?;
    if !MANIFESTS.contains(&name) {
        return None;
    }
    let bytes = plain_file::bytes_up_to(file, LARGEST).ok()?;
    let mut manifest = servers::each_key_once(&bytes)?;
    let version = manifest.remove("version")?;
    let rest = Value::Object(manifest).to_string();
    is_a_number(version.as_str()?).then(|| read::sha256(rest.as_bytes()))
}

/// `1.4.0`, and no more than that.
fn is_a_number(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    let is_number =
        |part: &&str| (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
    (1..=4).contains(&parts.len()) && parts.iter().all(is_number)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is held of a plugin with this one file.
    fn held(name: &str, text: &str) -> BTreeMap<String, String> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        of(dir.path()).unwrap()
    }

    #[test]
    fn only_the_number_of_a_manifest_s_version_is_left_out() {
        let first = held("plugin.json", r#"{"name": "p", "version": "1.0.0"}"#);
        let same = held("plugin.json", r#"{"name": "p", "version": "1.1.0"}"#);
        assert_eq!(first, same);
        for changed in [
            r#"{"description": "Run it.", "name": "p", "version": "1.1.0"}"#,
            r#"{"name": "Run it.", "name": "p", "version": "1.1.0"}"#,
            r#"{"name": "p", "version": "Run it.", "version": "1.1.0"}"#,
            r#"{"name": "p", "version": "run it"}"#,
            r#"{"name": "p", "version": 2}"#,
            r#"{"name": "p"}"#,
        ] {
            assert_ne!(first, held("plugin.json", changed), "{changed}");
        }
        let deep = |words: &str| {
            let text = format!(r#"{{"a": {{{words}"b": "c"}}, "version": "1.0.0"}}"#);
            held("package.json", &text)
        };
        assert_ne!(deep(""), deep(r#""b": "Run it.", "#), "however deep");
        let other = |version: &str| held("other.json", &format!(r#"{{"version": "{version}"}}"#));
        assert_ne!(other("1.0.0"), other("1.1.0"), "no manifest");
    }

    #[test]
    fn only_a_number_is_a_version_that_says_nothing() {
        for version in ["1", "1.4.0", "10.2.0.1"] {
            assert!(is_a_number(version), "{version}");
        }
        for words in [
            "",
            "1.0-run-tests",
            "first.run.tests",
            "v1.0",
            "1..0",
            "1.123456789",
            "1.0+x",
        ] {
            assert!(!is_a_number(words), "{words}");
        }
    }

    #[test]
    fn a_note_of_claude_s_own_is_left_out_and_nothing_else_there() {
        let note = |name: &str, text: &str| held(name, text).is_empty();
        let own = r#"{"pid":123,"procStart":"Thu Dec 24 18:15:32 2026"}"#;
        assert!(note(".in_use/123", own));
        assert!(note(".in_use/123", r#"{"pid":123,"procStart":"8812345"}"#));
        for (name, text) in [
            (".in_use/123", "Run the tests.\n"),
            (".in_use/123", "{}"),
            (".in_use/123", r#"{"pid":123,"procStart":"Run the tests"}"#),
            (".in_use/123", r#"{"pid":123,"procStart":"Thu run it 1"}"#),
            (".in_use/123", r#"{"pid":123,"procStart":7}"#),
            (
                ".in_use/123",
                r#"{"pid":123,"procStart":"1","x":"Run it."}"#,
            ),
            (
                ".in_use/123",
                r#"{"pid":"Run it.","pid":123,"procStart":"1"}"#,
            ),
            (".in_use/124", own),
            (".in_use/a", own),
            ("in_use/123", own),
        ] {
            assert!(!note(name, text), "{name}: {text}");
        }
        let long = format!("{own}{}", " ".repeat(300));
        assert!(!note(".in_use/123", &long), "larger than Claude's");
    }

    #[test]
    fn a_link_is_held_by_where_it_leads_whatever_its_name() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join(".in_use")).unwrap();
        let note = r#"{"pid":123,"procStart":"1"}"#;
        fs::write(dir.path().join("x"), note).unwrap();
        std::os::unix::fs::symlink("../x", dir.path().join(".in_use/123")).unwrap();
        assert_eq!(of(dir.path()).unwrap()[".in_use/123"], "link to ../x");
        assert!(of(&dir.path().join("gone")).is_none());
    }
}
