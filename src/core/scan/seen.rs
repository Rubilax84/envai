//! The files a start found that no judge has seen, each by its real path
//! with the SHA-256 of its bytes then: so the next start knows a file new
//! or changed since from the backlog, which it leaves to the watch and to
//! `envai scan --judge`. Kept until the file is judged, trusted or gone.
//! Before the first start there is no list, and all is the backlog.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::Result;

use super::store;

const FILE: &str = "seen.json";

#[derive(Debug, Default)]
pub struct Seen {
    begun: bool,
    kept: BTreeMap<String, String>,
    now: BTreeMap<String, String>,
}

impl Seen {
    pub fn load(config_dir: &Path) -> Self {
        let begun = store::file(config_dir, FILE).exists();
        let kept: BTreeMap<String, String> = store::load(config_dir, FILE);
        Self {
            begun,
            now: kept.clone(),
            kept,
        }
    }

    pub fn begun(&self) -> bool {
        self.begun
    }

    /// Whether `file`, unjudged, is new or changed since a start found it,
    /// keeping only the original backlog. New bytes stay eligible until judged.
    pub fn is_new(&mut self, file: &Path, sha256: &str) -> bool {
        let key = file.to_string_lossy().into_owned();
        let new = self.begun && self.kept.get(&key).is_none_or(|kept| kept != sha256);
        if !new {
            self.now.insert(key, sha256.to_owned());
        }
        new
    }

    /// That `file` no longer waits for a judge.
    pub fn done(&mut self, file: &Path) {
        self.now.remove(&*file.to_string_lossy());
    }

    /// Written where it changed, or where there was none yet; without the
    /// files that are gone.
    pub fn save(mut self, config_dir: &Path) -> Result<()> {
        self.now
            .retain(|path, _| fs::symlink_metadata(path).is_ok());
        match self.begun && self.now == self.kept {
            true => Ok(()),
            false => store::save(config_dir, FILE, &self.now),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_new_once_the_list_is_begun_and_again_when_it_changes() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let old = dir.path().join("old.md");
        let other = dir.path().join("other.md");
        fs::write(&old, "a").unwrap();
        fs::write(&other, "b").unwrap();
        let mut first = Seen::load(&config);
        assert!(
            !first.is_new(&old, "1"),
            "before the first start, the backlog"
        );
        assert!(!first.is_new(&other, "2"));
        first.save(&config).unwrap();
        let mut next = Seen::load(&config);
        assert!(!next.is_new(&old, "1"), "found before, unchanged");
        assert!(next.is_new(&old, "9"), "changed");
        let new = dir.path().join("new.md");
        fs::write(&new, "c").unwrap();
        assert!(next.is_new(&new, "3"), "new");
        next.done(&other);
        next.save(&config).unwrap();
        let mut then = Seen::load(&config);
        assert!(then.is_new(&old, "9"), "still pending");
        assert!(
            then.is_new(&other, "2"),
            "judged, then found unjudged again"
        );
        fs::remove_file(&new).unwrap();
        then.save(&config).unwrap();
        let kept: BTreeMap<String, String> = store::load(&config, FILE);
        assert!(!kept.contains_key(&*new.to_string_lossy()), "gone");
    }

    #[test]
    fn an_empty_list_is_begun_and_one_not_changed_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        Seen::load(dir.path()).save(dir.path()).unwrap();
        let file = store::file(dir.path(), FILE);
        assert!(file.exists(), "begun with nothing found");
        fs::write(&file, "{}\n ").unwrap();
        Seen::load(dir.path()).save(dir.path()).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "{}\n ",
            "not written again"
        );
    }
}
