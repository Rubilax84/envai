//! The files a person looked at and trusts as they are: each by its real
//! path and the SHA-256 of its bytes then. A file changed since is not
//! trusted any more. A store that is not there, or cannot be read, trusts
//! nothing. When each was trusted is kept beside it (`times`), for the
//! person's list.

mod times;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Result;

use super::{sha256_of_file, store};
use times::{Times, seconds};

const FILE: &str = "trusted.json";

/// What files were trusted as before they were trusted anew, and since
/// when: none where they were not.
#[derive(Debug)]
pub struct Before(Vec<(String, Option<String>, Option<u64>)>);

/// A trusted file, as a person is shown it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub file: PathBuf,
    pub sha256: String,
    /// None where it was trusted before envai kept the time.
    pub since: Option<SystemTime>,
}

/// How a trusted file is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsTrusted {
    /// Its bytes are those trusted: it is trusted.
    Same,
    /// Changed since, so no longer trusted.
    Changed,
    /// Not there, or cannot be read.
    Gone,
}

impl Listed {
    /// Whether its bytes are still those trusted; read, never changed.
    pub fn now(&self) -> AsTrusted {
        match sha256_of_file(&self.file) {
            Ok(sha256) if sha256 == self.sha256 => AsTrusted::Same,
            Ok(_) => AsTrusted::Changed,
            Err(_) => AsTrusted::Gone,
        }
    }
}

#[derive(Debug, Default)]
pub struct Trusted {
    files: BTreeMap<String, String>,
}

// Preserve ordinary JSON keys. Legacy keys containing U+FFFD could be
// lossy, so require fresh trust for those too. NUL cannot start a path.
pub(super) fn path_key(file: &Path) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    match file.to_str() {
        Some(path) if !path.contains('\u{fffd}') => Cow::Borrowed(path),
        _ => Cow::Owned(format!(
            "\0{}",
            hex::encode(file.as_os_str().as_encoded_bytes())
        )),
    }
}

/// The path `path_key` made `key`; none where it is no key of one.
pub(super) fn path_of(key: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    match key.strip_prefix('\0') {
        None => Some(PathBuf::from(key)),
        Some(encoded) => {
            let bytes = hex::decode(encoded).ok()?;
            Some(std::ffi::OsString::from_vec(bytes).into())
        }
    }
}

impl Trusted {
    /// Where envai keeps it, under its own folder.
    pub fn file(config_dir: &Path) -> PathBuf {
        store::file(config_dir, FILE)
    }

    pub fn load(config_dir: &Path) -> Self {
        let files = store::load(config_dir, FILE);
        Self { files }
    }

    /// Whether `file`, which hashes to `sha256` now, is trusted. One whose
    /// bytes could not be read is not.
    pub fn trusts(&self, file: &Path, sha256: Option<&str>) -> bool {
        let kept = self.files.get(path_key(file).as_ref());
        sha256.is_some_and(|now| kept.is_some_and(|kept| kept == now))
    }

    /// Trusts `file` as it hashed to `sha256`, beside what was trusted.
    pub fn trust(config_dir: &Path, file: &Path, sha256: &str) -> Result<()> {
        Self::trust_all(config_dir, &[(file.to_path_buf(), sha256.to_owned())]).map(drop)
    }

    /// Each file as it hashed, saved once, trusted from now; what each was
    /// trusted as before, for `put_back`.
    pub fn trust_all(config_dir: &Path, files: &[(PathBuf, String)]) -> Result<Before> {
        let mut trusted = Self::load(config_dir);
        let mut times = Times::load(config_dir);
        let now = seconds(SystemTime::now());
        let mut before = Vec::new();
        for (file, sha256) in files {
            let file = path_key(file).into_owned();
            let was = trusted.files.insert(file.clone(), sha256.clone());
            let since = times.set(&file, Some(now));
            before.push((file, was, since));
        }
        store::save(config_dir, FILE, &trusted.files)?;
        // Only a note: a file trusted without it is listed with no date.
        let _ = times.save(config_dir);
        Ok(Before(before))
    }

    /// The files trusted as they were before `trust_all`.
    pub fn put_back(config_dir: &Path, before: &Before) -> Result<()> {
        let mut trusted = Self::load(config_dir);
        let mut times = Times::load(config_dir);
        for (file, was, since) in before.0.iter().rev() {
            match was {
                Some(sha256) => trusted.files.insert(file.clone(), sha256.clone()),
                None => trusted.files.remove(file),
            };
            times.set(file, *since);
        }
        store::save(config_dir, FILE, &trusted.files)?;
        let _ = times.save(config_dir);
        Ok(())
    }

    /// Every trusted file, by its path, with when it was trusted where
    /// that is known. Reads the stores only.
    pub fn listed(config_dir: &Path) -> Vec<Listed> {
        let trusted = Self::load(config_dir);
        let times = Times::load(config_dir);
        let each = trusted.files.into_iter().filter_map(|(key, sha256)| {
            Some(Listed {
                file: path_of(&key)?,
                since: times.at(&key),
                sha256,
            })
        });
        each.collect()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn paths_whose_bytes_differ_are_trusted_apart() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = |bytes| Path::new(std::ffi::OsStr::from_bytes(bytes));
        let first = path(b"/p/\xff.md");
        let second = path(b"/p/\xfe.md");
        Trusted::trust(dir.path(), first, "aa").unwrap();
        let saved = Trusted::load(dir.path());
        assert!(saved.trusts(first, Some("aa")));
        assert!(!saved.trusts(second, Some("aa")));
        assert!(!saved.trusts(Path::new("/p/�.md"), Some("aa")));
    }

    #[test]
    fn a_file_is_trusted_with_the_bytes_it_was_trusted_with_and_no_others() {
        let dir = tempfile::tempdir().unwrap();
        let file = Path::new("/p/CLAUDE.md");
        assert!(!Trusted::load(dir.path()).trusts(file, Some("aa")));
        Trusted::trust(dir.path(), file, "aa").unwrap();
        Trusted::trust(dir.path(), Path::new("/p/other.md"), "bb").unwrap();
        let trusted = Trusted::load(dir.path());
        assert!(trusted.trusts(file, Some("aa")));
        assert!(!trusted.trusts(file, Some("ab")), "changed bytes");
        assert!(!trusted.trusts(file, None), "bytes that cannot be read");
        assert!(!trusted.trusts(Path::new("/p/x.md"), Some("aa")));
        assert!(trusted.trusts(Path::new("/p/other.md"), Some("bb")));
    }

    #[test]
    fn a_key_whose_hex_is_damaged_is_left_out_of_the_list_and_trusts_nothing() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let odd = Path::new(std::ffi::OsStr::from_bytes(b"/p/\xff.md"));
        let kept = BTreeMap::from([
            ("/p/a.md".to_owned(), "aa".to_owned()),
            (path_key(odd).into_owned(), "bb".to_owned()),
            ("\0zz".to_owned(), "cc".to_owned()),
            ("\x00414".to_owned(), "dd".to_owned()),
        ]);
        store::save(dir.path(), FILE, &kept).unwrap();
        let listed: Vec<_> = Trusted::listed(dir.path())
            .into_iter()
            .map(|it| it.file)
            .collect();
        assert_eq!(listed, [odd.to_path_buf(), PathBuf::from("/p/a.md")]);
        let trusted = Trusted::load(dir.path());
        for (file, sha256) in [("/p/zz", "cc"), ("/p/A", "dd"), ("zz", "cc")] {
            assert!(!trusted.trusts(Path::new(file), Some(sha256)), "{file}");
        }
        assert!(trusted.trusts(odd, Some("bb")));
    }

    #[test]
    fn a_store_that_cannot_be_read_trusts_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let file = Path::new("/p/CLAUDE.md");
        Trusted::trust(dir.path(), file, "aa").unwrap();
        for broken in ["{\"/p/CLAUDE.md\": ", "[\"/p/CLAUDE.md\"]", "true", ""] {
            fs::write(Trusted::file(dir.path()), broken).unwrap();
            assert!(
                !Trusted::load(dir.path()).trusts(file, Some("aa")),
                "{broken}"
            );
        }
        Trusted::trust(dir.path(), file, "aa").unwrap();
        assert!(Trusted::load(dir.path()).trusts(file, Some("aa")));
    }

    #[test]
    fn trusted_files_are_listed_with_when_and_whether_they_still_match() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        assert!(Trusted::listed(&config).is_empty());
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            fs::write(&path, text).unwrap();
            path
        };
        let same = file("same.md", "one");
        let changed = file("changed.md", "two");
        // Not a name the disk takes, as the bytes of a path read back.
        let odd = dir.path().join(std::ffi::OsStr::from_bytes(b"\xff.md"));
        let gone = dir.path().join("gone.md");
        let old = format!(
            r#"{{"{}": "{}"}}"#,
            gone.display(),
            super::super::sha256(b"four")
        );
        fs::create_dir_all(config.join("scan")).unwrap();
        fs::write(Trusted::file(&config), old).unwrap();
        let before = seconds(SystemTime::now());
        let sha = |text: &str| super::super::sha256(text.as_bytes());
        let files = [
            (same.clone(), sha("one")),
            (changed.clone(), sha("two")),
            (odd.clone(), sha("three")),
        ];
        Trusted::trust_all(&config, &files).unwrap();
        fs::write(&changed, "two, edited").unwrap();
        let listed = Trusted::listed(&config);
        let shown: Vec<_> = listed
            .iter()
            .map(|it| (it.file.clone(), it.now(), it.since.is_some()))
            .collect();
        let mut wanted = vec![
            (changed, AsTrusted::Changed, true),
            (gone, AsTrusted::Gone, false),
            (same, AsTrusted::Same, true),
            (odd, AsTrusted::Gone, true),
        ];
        wanted.sort_by_key(|(file, ..)| path_key(file).into_owned());
        assert_eq!(shown, wanted, "an entry of an older envai has no date");
        let since = listed[0].since.map(seconds).unwrap();
        assert!(since >= before && since <= seconds(SystemTime::now()));
        let kept: BTreeMap<String, String> = store::load(&config, FILE);
        assert_eq!(kept.len(), 4, "the store keeps its old shape");
    }

    #[test]
    fn a_trust_put_back_takes_its_time_back_too() {
        let dir = tempfile::tempdir().unwrap();
        let file = PathBuf::from("/p/a.md");
        let never = PathBuf::from("/p/b.md");
        let mut times = Times::default();
        times.set(&path_key(&file), Some(5));
        times.save(dir.path()).unwrap();
        store::save(dir.path(), FILE, &BTreeMap::from([("/p/a.md", "aa")])).unwrap();
        let before = Trusted::trust_all(
            dir.path(),
            &[(file.clone(), "bb".into()), (never.clone(), "cc".into())],
        )
        .unwrap();
        Trusted::put_back(dir.path(), &before).unwrap();
        let listed = Trusted::listed(dir.path());
        let five = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(5);
        assert_eq!(
            listed,
            [Listed {
                file,
                sha256: "aa".into(),
                since: Some(five)
            }]
        );
        assert_eq!(Times::load(dir.path()).at(&path_key(&never)), None);
    }

    #[test]
    fn the_store_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Trusted::trust(dir.path(), Path::new("/p/a.md"), "aa").unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.path().join("scan")), 0o700);
        assert_eq!(mode(&Trusted::file(dir.path())), 0o600);
    }
}
