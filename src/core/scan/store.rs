//! What the scan keeps between runs (the files trusted, the judges' verdicts,
//! the judges that passed their test, the settings), each a JSON file in
//! envai's own folder that only its owner can read. One that is not there,
//! or cannot be read, is empty: nothing is trusted or remembered from it.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::core::fsutil::{private_dir, write_atomic};

/// The scan's folder in envai's.
const DIR: &str = "scan";

/// Where the store `name` is kept.
pub fn file(config_dir: &Path, name: &str) -> PathBuf {
    config_dir.join(DIR).join(name)
}

pub fn load<T: DeserializeOwned + Default>(config_dir: &Path, name: &str) -> T {
    let text = fs::read(file(config_dir, name)).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// Written whole, through a temporary file, in a folder of mode 0700 as a
/// file of mode 0600.
pub fn save<T: Serialize>(config_dir: &Path, name: &str, value: &T) -> Result<()> {
    private_dir(&config_dir.join(DIR))?;
    write_atomic(&file(config_dir, name), &serde_json::to_vec_pretty(value)?)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    type Map = BTreeMap<String, String>;

    #[test]
    fn what_is_saved_is_loaded_and_only_its_owner_can_read_it() {
        let dir = tempfile::tempdir().unwrap();
        let map = Map::from([("a".into(), "b".into())]);
        save(dir.path(), "x.json", &map).unwrap();
        assert_eq!(load::<Map>(dir.path(), "x.json"), map);
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.path().join("scan")), 0o700);
        assert_eq!(mode(&file(dir.path(), "x.json")), 0o600);
    }

    #[test]
    fn a_store_not_there_or_spoilt_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(load::<Map>(dir.path(), "x.json").is_empty());
        fs::create_dir_all(dir.path().join("scan")).unwrap();
        for spoilt in ["{\"a\": ", "[1]", "true", ""] {
            fs::write(file(dir.path(), "x.json"), spoilt).unwrap();
            assert!(load::<Map>(dir.path(), "x.json").is_empty(), "{spoilt}");
        }
    }
}
