//! What the scan keeps between runs (the files trusted, the judges' verdicts,
//! the judges that passed their test, the settings), each a JSON file in
//! envai's own folder that only its owner can read. One that is not there,
//! or cannot be read, is empty: nothing is trusted or remembered from it.
//! Where empty would allow more than what was written, it is `read` instead.

use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::core::fsutil::{is_dangling, lock_file, private_dir, write_atomic};

/// The scan's folder in envai's.
const DIR: &str = "scan";
/// How often a wait for a lock tries again.
const STEP: Duration = Duration::from_millis(5);

/// Where the store `name` is kept.
pub fn file(config_dir: &Path, name: &str) -> PathBuf {
    config_dir.join(DIR).join(name)
}

pub fn load<T: DeserializeOwned + Default>(config_dir: &Path, name: &str) -> T {
    let text = fs::read(file(config_dir, name)).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// What the store holds, `None` where there is none. One that cannot be read,
/// or is a link to a file that is not there, is an error, and stays as it is for a person to look at.
pub fn read<T: DeserializeOwned>(config_dir: &Path, name: &str) -> Result<Option<T>> {
    let cannot = || unreadable(config_dir, name);
    let file = file(config_dir, name);
    match fs::read(&file) {
        Ok(text) => serde_json::from_slice(&text).map(Some).with_context(cannot),
        Err(error) if error.kind() == ErrorKind::NotFound && !is_dangling(&file) => Ok(None),
        Err(error) => Err(error).with_context(cannot),
    }
}

/// What a person is told of a store that cannot be read.
pub fn unreadable(config_dir: &Path, name: &str) -> String {
    let file = file(config_dir, name);
    let file = file.display();
    format!("cannot read {file}: correct it, or delete it to start without")
}

/// Written whole, through a temporary file, in a folder of mode 0700 as a
/// file of mode 0600.
pub fn save<T: Serialize>(config_dir: &Path, name: &str, value: &T) -> Result<()> {
    private_dir(&config_dir.join(DIR))?;
    write_atomic(&file(config_dir, name), &serde_json::to_vec_pretty(value)?)
}

/// The lock `name` in the scan's folder, waited for up to `most`; none where
/// another run holds it longer. It is let go when the file is dropped,
/// however the run that holds it ends.
pub fn lock(config_dir: &Path, name: &str, most: Duration) -> Result<Option<File>> {
    private_dir(&config_dir.join(DIR))?;
    let file = lock_file(&file(config_dir, name))?;
    let until = Instant::now() + most;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(error)) => return Err(error.into()),
            Err(TryLockError::WouldBlock) if Instant::now() >= until => return Ok(None),
            Err(TryLockError::WouldBlock) => thread::sleep(STEP),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::symlink;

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
            let error = read::<Map>(dir.path(), "x.json").unwrap_err();
            assert!(error.to_string().contains("x.json"), "{error}");
        }
    }

    #[test]
    fn what_is_read_is_nothing_only_where_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read::<Map>(dir.path(), "x.json").unwrap(), None);
        let map = Map::from([("a".into(), "b".into())]);
        save(dir.path(), "x.json", &map).unwrap();
        assert_eq!(read(dir.path(), "x.json").unwrap(), Some(map));
        fs::create_dir(file(dir.path(), "y.json")).unwrap();
        assert!(read::<Map>(dir.path(), "y.json").is_err());
        symlink("/nowhere/at/all", file(dir.path(), "z.json")).unwrap();
        assert!(read::<Map>(dir.path(), "z.json").is_err());
    }
}
