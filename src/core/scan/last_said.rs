//! What a person was last told of in a folder, so that a start says it again
//! only once it is something else. Of the folder and of what was found only
//! hashes are kept, beside the scan's other stores, and only for the folders
//! something was last said in.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::{Finding, sha256, store};

const LAST_SAID: &str = "last-said.json";
/// The most folders remembered, under 20 KB in all: the one that was said
/// something in longest ago goes first, and is told once more.
const MOST: usize = 100;

#[derive(Debug, Serialize, Deserialize)]
struct Said {
    folder: String,
    found: String,
}

/// Whether what was `found` for a start in `folder` is something else than
/// at the last one, which it is from now on compared with. A store that
/// cannot be read says so of anything found, and one that cannot be written
/// will the next time.
pub fn is_news(config_dir: &Path, folder: &Path, found: &[&Finding]) -> bool {
    let all: Vec<Said> = store::load(config_dir, LAST_SAID);
    let folder = sha256(folder.as_os_str().as_bytes());
    let found = (!found.is_empty()).then(|| hash(found));
    let last = all.iter().find(|said| said.folder == folder);
    if last.map(|said| &said.found) == found.as_ref() {
        return false;
    }
    let is_news = found.is_some();
    let _ = remember(config_dir, all, folder, found);
    is_news
}

fn remember(
    config_dir: &Path,
    mut all: Vec<Said>,
    folder: String,
    found: Option<String>,
) -> Result<()> {
    all.retain(|said| said.folder != folder);
    all.extend(found.map(|found| Said { folder, found }));
    let over = all.len().saturating_sub(MOST);
    store::save(config_dir, LAST_SAID, &all.split_off(over))
}

/// Which rule fired where: what makes it the same finding as another.
pub fn place(finding: &Finding) -> (&'static str, &Path, usize) {
    (finding.rule.id, &finding.file, finding.line)
}

/// The same for the same rules at the same lines of the same files, in
/// whatever order and however often each was found.
fn hash(found: &[&Finding]) -> String {
    let places = found.iter().map(|finding| place(finding));
    let mut bytes = Vec::new();
    for (rule, file, line) in places.collect::<BTreeSet<_>>() {
        let line = line.to_string();
        for part in [OsStr::new(rule), file.as_os_str(), OsStr::new(&line)] {
            bytes.extend_from_slice(part.as_bytes());
            // None of them can hold it, so no two sets are written alike.
            bytes.push(0);
        }
    }
    sha256(&bytes)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{Finding, LAST_SAID, MOST, Said, store};
    use crate::core::scan::UNOPENED;

    fn found(file: &str, line: usize) -> Finding {
        Finding {
            file: file.into(),
            line,
            rule: &UNOPENED,
            excerpt: "a secret".into(),
            sha256: None,
        }
    }

    fn folder(n: usize) -> PathBuf {
        format!("/work/{n}").into()
    }

    fn is_news(config_dir: &Path, folder: &Path, found: &[Finding]) -> bool {
        super::is_news(config_dir, folder, &found.iter().collect::<Vec<_>>())
    }

    #[test]
    fn the_same_is_news_once_and_again_after_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let is_news = |found: &[Finding]| is_news(dir.path(), &folder(0), found);
        assert!(!is_news(&[]), "nothing was found");
        assert!(is_news(&[found("a", 1), found("b", 2)]));
        assert!(!is_news(&[found("b", 2), found("a", 1), found("a", 1)]));
        assert!(is_news(&[found("a", 1)]), "one is gone");
        assert!(is_news(&[found("a", 2)]), "another line");
        assert!(is_news(&[found("c", 2)]), "another file");
        assert!(!is_news(&[found("c", 2)]), "compared with the last one");
        assert!(!is_news(&[]));
        assert!(is_news(&[found("c", 2)]), "it is back");
    }

    #[test]
    fn another_rule_at_the_same_place_is_news() {
        let dir = tempfile::tempdir().unwrap();
        assert!(is_news(dir.path(), &folder(0), &[found("a", 1)]));
        let other = Finding {
            rule: &crate::core::scan::OPAQUE,
            ..found("a", 1)
        };
        assert!(is_news(dir.path(), &folder(0), &[other]));
    }

    #[test]
    fn folders_do_not_share_it_and_the_oldest_is_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let is_news = |n| is_news(dir.path(), &folder(n), &[found("a", 1)]);
        for n in 0..=MOST {
            assert!(is_news(n), "{n}");
        }
        assert!(!is_news(1) && !is_news(MOST));
        let kept: Vec<Said> = store::load(dir.path(), LAST_SAID);
        assert_eq!(kept.len(), MOST);
        assert!(is_news(0), "it was forgotten");
    }

    #[test]
    fn only_hashes_are_kept() {
        let dir = tempfile::tempdir().unwrap();
        is_news(dir.path(), &folder(0), &[found("/work/0/CLAUDE.md", 1)]);
        let text = fs::read_to_string(store::file(dir.path(), LAST_SAID)).unwrap();
        for word in ["work", "CLAUDE", "secret", UNOPENED.id] {
            assert!(!text.contains(word), "{word} in {text}");
        }
    }

    #[test]
    fn a_store_that_cannot_be_read_or_written_says_it() {
        let dir = tempfile::tempdir().unwrap();
        let it = [found("a", 1)];
        assert!(is_news(dir.path(), &folder(0), &it));
        let file = store::file(dir.path(), LAST_SAID);
        fs::write(&file, "{\"a\": ").unwrap();
        assert!(is_news(dir.path(), &folder(0), &it), "spoilt");
        assert!(!is_news(dir.path(), &folder(0), &it), "written anew");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        for _ in 0..2 {
            assert!(
                is_news(dir.path(), &folder(0), &it),
                "a folder in its place"
            );
        }
    }
}
