//! What envai remembers of one copy, in a file of its own. Two commands may
//! be at one copy, and one of them may wait for its person's answer as long
//! as they think, so what is changed is read again under a lock first.

use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::core::agent::AgentKind;
use crate::core::fsutil::{lock_file, write_atomic};

const ABOUT: &str = "about.json";
/// One for all the copies, beside their folders: no copy is called so.
const LOCK: &str = ".lock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct About {
    /// Tells it from a later copy of the same name. One made by an envai
    /// before 0.35.2 has none, and its time tells it.
    #[serde(default)]
    pub(super) id: String,
    /// The project it was made from.
    pub project: PathBuf,
    /// The folder of the project the agent starts in.
    pub inside: PathBuf,
    pub agent: AgentKind,
    /// The profile its agent runs on, by name.
    pub profile: String,
    /// Its agent starts only where the project is out of its reach. Written
    /// only then: an envai that knows none of it leaves it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sealed: bool,
    /// When it was made, in UTC.
    pub made: String,
    /// What it was made from, and what was taken since: git's name of it.
    pub(super) base: String,
    /// What it held when its changes were last shown to a person.
    #[serde(default)]
    pub(super) seen: Option<String>,
}

impl About {
    fn is_of_the_same(&self, other: &Self) -> bool {
        let told = |it: &Self| (it.id.clone(), it.made.clone(), it.project.clone());
        told(self) == told(other)
    }
}

/// Where one copy's is kept.
pub struct Record {
    dir: PathBuf,
}

impl Record {
    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// One that cannot be looked at may be there, and `read` says why not.
    pub fn is_there(&self) -> bool {
        let found = self.file().symlink_metadata();
        !found.is_err_and(|error| {
            matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory)
        })
    }

    pub fn read(&self) -> Result<About> {
        let file = self.file();
        let cannot = || format!("cannot read {}", file.display());
        let bytes = fs::read(&file).with_context(cannot)?;
        serde_json::from_slice(&bytes).with_context(cannot)
    }

    pub fn write(&self, about: &About) -> Result<()> {
        write_atomic(&self.file(), &serde_json::to_vec_pretty(about)?)
    }

    /// Held for a change of the copy `known` is of, which may be gone, or
    /// another in its place, since `known` was read.
    pub fn hold(&self, known: &About) -> Result<Held<'_>> {
        let lock = lock_all(self.dir.parent().unwrap_or(Path::new("")))?;
        if !self.is_there() {
            bail!("the copy was dropped meanwhile: nothing was changed")
        }
        let about = self.read()?;
        if !about.is_of_the_same(known) {
            bail!("the copy was dropped meanwhile and a new one has its name: nothing was changed")
        }
        Ok(Held {
            record: self,
            about,
            _lock: lock,
        })
    }

    fn file(&self) -> PathBuf {
        self.dir.join(ABOUT)
    }
}

/// While it lives, nobody else changes a record kept in `kept` or takes a
/// name for a new one.
pub(super) fn lock_all(kept: &Path) -> Result<File> {
    let path = kept.join(LOCK);
    let file = lock_file(&path).with_context(|| format!("cannot open {}", path.display()))?;
    file.lock()
        .with_context(|| format!("cannot lock {}", path.display()))?;
    Ok(file)
}

/// Nobody else changes any copy's record while this lives.
pub struct Held<'a> {
    record: &'a Record,
    about: About,
    _lock: File,
}

impl Held<'_> {
    /// As it is now.
    pub fn about(&self) -> &About {
        &self.about
    }

    /// Changed by `how` and written; as it is then.
    pub fn change(mut self, how: impl FnOnce(&mut About)) -> Result<About> {
        how(&mut self.about);
        self.record.write(&self.about)?;
        Ok(self.about)
    }

    /// Gone, with all that is kept of the copy.
    pub fn forget(self) -> Result<()> {
        let dir = &self.record.dir;
        fs::remove_dir_all(dir).with_context(|| format!("cannot forget {}", dir.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(id: &str, made: &str) -> About {
        About {
            id: id.into(),
            project: "/p".into(),
            inside: "".into(),
            agent: AgentKind::Codex,
            profile: "codex".into(),
            sealed: false,
            made: made.into(),
            base: "b".into(),
            seen: None,
        }
    }

    #[test]
    fn another_copy_of_the_name_or_none_is_not_changed() {
        let dir = tempfile::tempdir().unwrap();
        let record = Record::at(dir.path().join("app"));
        let known = about("1", "t");
        let why = |known: &About| record.hold(known).err().unwrap().to_string();
        assert!(why(&known).contains("dropped meanwhile: nothing"));
        fs::create_dir(dir.path().join("app")).unwrap();
        for other in [about("2", "t"), about("", "t"), about("1", "u")] {
            record.write(&other).unwrap();
            assert!(why(&known).contains("a new one has its name"));
        }
        fs::write(dir.path().join("app/about.json"), "{").unwrap();
        assert!(why(&known).contains("cannot read"));
    }

    #[test]
    fn one_an_older_envai_made_is_known_by_its_time() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("app")).unwrap();
        let record = Record::at(dir.path().join("app"));
        let old = r#"{"project":"/p","inside":"","agent":"codex","profile":"codex",
            "made":"t","base":"b"}"#;
        fs::write(dir.path().join("app/about.json"), old).unwrap();
        let known = record.read().unwrap();
        assert_eq!(known, about("", "t"));
        let held = record.hold(&known).unwrap();
        let now = held.change(|it| it.seen = Some("s".into())).unwrap();
        assert_eq!(record.read().unwrap(), now);
        assert!(record.hold(&about("", "u")).is_err());
        record.hold(&known).unwrap().forget().unwrap();
        assert!(!record.is_there());
    }
}
