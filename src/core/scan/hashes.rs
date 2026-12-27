//! The SHA-256 of the files too large or too opaque to read as text, kept
//! between runs, so one that has not changed is not read through again on
//! every start. Each is kept by its real path with what the system says of
//! it: its device, inode, size, and when its bytes and its details last
//! changed. A file changed in any of those is hashed again (its details'
//! time cannot be set back by its owner); one gone is dropped. In the
//! scan's private folder.

use std::collections::BTreeMap;
use std::fs::{self, File, Metadata};
use std::io::{self, Read, Seek};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::Mutex;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::store;
use crate::core::plain_file;

const FILE: &str = "hashes.json";

/// What the system says of a file, which changes with its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    dev: u64,
    ino: u64,
    size: u64,
    mtime: i64,
    mtime_ns: i64,
    ctime: i64,
    ctime_ns: i64,
}

impl Stamp {
    fn of(found: &Metadata) -> Self {
        Self {
            dev: found.dev(),
            ino: found.ino(),
            size: found.size(),
            mtime: found.mtime(),
            mtime_ns: found.mtime_nsec(),
            ctime: found.ctime(),
            ctime_ns: found.ctime_nsec(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    stamp: Stamp,
    sha256: String,
}

/// What was kept, and what was hashed in this run, on any thread.
#[derive(Debug, Default)]
pub struct Hashes {
    kept: BTreeMap<String, Kept>,
    fresh: Mutex<BTreeMap<String, Kept>>,
}

impl Hashes {
    pub fn load(config_dir: &Path) -> Self {
        Self {
            kept: store::load(config_dir, FILE),
            fresh: Mutex::default(),
        }
    }

    /// The SHA-256 of `file`, open at `path` as `found` says: kept, where
    /// nothing of it changed, else read through.
    pub fn of(&self, path: &Path, found: &Metadata, file: &mut File) -> io::Result<String> {
        let key = path.to_string_lossy();
        let stamp = Stamp::of(found);
        if let Some(kept) = self.kept.get(&*key).filter(|kept| kept.stamp == stamp) {
            return Ok(kept.sha256.clone());
        }
        let sha256 = of_reader(file)?;
        let kept = Kept {
            stamp,
            sha256: sha256.clone(),
        };
        let mut fresh = self.fresh.lock().unwrap_or_else(|it| it.into_inner());
        fresh.insert(key.into_owned(), kept);
        Ok(sha256)
    }

    /// The same of the regular file at `path`.
    pub fn of_path(&self, path: &Path) -> io::Result<String> {
        let mut file = plain_file::regular(path)?;
        let found = file.metadata()?;
        self.of(path, &found, &mut file)
    }

    /// What was kept and what was hashed, without the files that are gone;
    /// written only where that changes it.
    pub fn save(self, config_dir: &Path) -> Result<()> {
        let fresh = self.fresh.into_inner().unwrap_or_else(|it| it.into_inner());
        let mut all = self.kept.clone();
        all.extend(fresh);
        all.retain(|path, _| fs::symlink_metadata(path).is_ok());
        match all == self.kept {
            true => Ok(()),
            false => store::save(config_dir, FILE, &all),
        }
    }
}

/// The SHA-256 of all of `file`, from its start, read in pieces.
pub fn of_reader(file: &mut File) -> io::Result<String> {
    file.rewind()?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(hex::encode(hash.finalize())),
            read => hash.update(&piece[..read]),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn hashed(hashes: &Hashes, path: &Path) -> String {
        let mut file = File::open(path).unwrap();
        let found = file.metadata().unwrap();
        hashes.of(path, &found, &mut file).unwrap()
    }

    fn sha(bytes: &[u8]) -> String {
        hex::encode(Sha256::digest(bytes))
    }

    #[test]
    fn a_file_unchanged_is_not_read_again_and_a_changed_one_is() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let big = dir.path().join("big.bin");
        fs::write(&big, b"one").unwrap();
        let first = Hashes::load(&config);
        assert_eq!(hashed(&first, &big), sha(b"one"));
        first.save(&config).unwrap();
        let mode = fs::metadata(store::file(&config, FILE)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        // Kept for its stamp: a kept hash that is not the file's own shows
        // the file was not read again.
        let mut kept: BTreeMap<String, Kept> = store::load(&config, FILE);
        kept.values_mut().next().unwrap().sha256 = "kept".into();
        store::save(&config, FILE, &kept).unwrap();
        assert_eq!(hashed(&Hashes::load(&config), &big), "kept");
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::write(&big, b"two").unwrap();
        assert_eq!(hashed(&Hashes::load(&config), &big), sha(b"two"));
    }

    #[test]
    fn a_change_whose_time_was_set_back_is_still_seen() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let big = dir.path().join("big.bin");
        fs::write(&big, b"one").unwrap();
        let first = Hashes::load(&config);
        hashed(&first, &big);
        first.save(&config).unwrap();
        let modified = fs::metadata(&big).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        fs::write(&big, b"two").unwrap();
        File::options()
            .write(true)
            .open(&big)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(
            hashed(&Hashes::load(&config), &big),
            sha(b"two"),
            "same size and time"
        );
    }

    #[test]
    fn a_file_gone_is_dropped_and_nothing_new_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::write(&a, b"a").unwrap();
        fs::write(&b, b"b").unwrap();
        let hashes = Hashes::load(&config);
        hashed(&hashes, &a);
        hashed(&hashes, &b);
        hashes.save(&config).unwrap();
        let kept = store::file(&config, FILE);
        fs::write(&kept, fs::read_to_string(&kept).unwrap() + " ").unwrap();
        let unchanged = Hashes::load(&config);
        hashed(&unchanged, &a);
        unchanged.save(&config).unwrap();
        assert!(
            fs::read_to_string(&kept).unwrap().ends_with(' '),
            "not written again"
        );
        fs::remove_file(&b).unwrap();
        Hashes::load(&config).save(&config).unwrap();
        let left: BTreeMap<String, Kept> = store::load(&config, FILE);
        let left: Vec<_> = left.keys().cloned().collect();
        assert_eq!(left, [a.to_string_lossy().into_owned()]);
    }
}
