//! That the watch is on, kept in envai's own folder when it is turned on:
//! what it was set up with, so a launch can tell with one look at the unit
//! file that it was turned off or changed by something else. Or that a
//! person turned it off, so that setting envai up never turns it on again.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::core::scan::store;

const FILE: &str = "watch.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    /// The envai the unit starts.
    pub binary: PathBuf,
    pub unit: PathBuf,
    /// The unit file as written: its size and when.
    pub size: u64,
    pub modified: i64,
    pub modified_nanos: i64,
}

/// What `watch.json` holds: the watch as it was turned on, or that a
/// person turned it off.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Kept {
    On(State),
    Off { turned_off: bool },
}

impl State {
    /// As the unit file `unit` is now, written for `binary`.
    pub fn of(binary: &Path, unit: &Path) -> Result<Self> {
        let found = fs::metadata(unit)?;
        Ok(Self {
            binary: binary.into(),
            unit: unit.into(),
            size: found.size(),
            modified: found.mtime(),
            modified_nanos: found.mtime_nsec(),
        })
    }

    /// None where the watch is off.
    pub fn load(config_dir: &Path) -> Option<Self> {
        match store::load::<Option<Kept>>(config_dir, FILE) {
            Some(Kept::On(state)) => Some(state),
            _ => None,
        }
    }

    pub fn save(&self, config_dir: &Path) -> Result<()> {
        store::save(config_dir, FILE, &Kept::On(self.clone()))
    }

    /// That a person turned it off.
    pub fn turned_off(config_dir: &Path) -> Result<()> {
        store::save(config_dir, FILE, &Kept::Off { turned_off: true })
    }

    /// Whether a person turned it off, and has not turned it on since.
    pub fn is_turned_off(config_dir: &Path) -> bool {
        let kept = store::load::<Option<Kept>>(config_dir, FILE);
        matches!(kept, Some(Kept::Off { turned_off: true }))
    }

    /// Whether the unit is gone, was written by something else since, or
    /// starts another envai than `binary`.
    pub fn tampered(&self, binary: &Path) -> bool {
        let now = Self::of(&self.binary, &self.unit);
        self.binary != binary || now.ok().as_ref() != Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watch_is_off_until_turned_on_and_a_unit_changed_elsewhere_is_told_of() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        assert_eq!(State::load(&config), None);
        let unit = dir.path().join("unit.plist");
        fs::write(&unit, "one").unwrap();
        let binary = Path::new("/bin/envai");
        let state = State::of(binary, &unit).unwrap();
        state.save(&config).unwrap();
        let state = State::load(&config).unwrap();
        assert!(!state.tampered(binary));
        assert!(state.tampered(Path::new("/other/envai")), "another envai");
        fs::write(&unit, "other text").unwrap();
        assert!(state.tampered(binary), "written by something else");
        fs::remove_file(&unit).unwrap();
        assert!(state.tampered(binary), "gone");
        State::turned_off(&config).unwrap();
        assert_eq!(State::load(&config), None);
    }

    #[test]
    fn a_watch_a_person_turned_off_is_remembered_until_turned_on() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        assert!(!State::is_turned_off(&config), "never set");
        State::turned_off(&config).unwrap();
        assert!(State::is_turned_off(&config));
        assert_eq!(State::load(&config), None, "off");
        let unit = dir.path().join("unit.plist");
        fs::write(&unit, "one").unwrap();
        let state = State::of(Path::new("/bin/envai"), &unit).unwrap();
        state.save(&config).unwrap();
        assert!(!State::is_turned_off(&config), "turned on again");
        assert_eq!(State::load(&config), Some(state));
        let old = r#"{"binary": "/bin/envai", "unit": "/u", "size": 1, "modified": 2, "modified_nanos": 3}"#;
        fs::write(store::file(&config, FILE), old).unwrap();
        assert!(State::load(&config).is_some(), "as an older envai kept it");
        fs::write(store::file(&config, FILE), r#"{"turned_off": false}"#).unwrap();
        assert!(!State::is_turned_off(&config) && State::load(&config).is_none());
    }
}
