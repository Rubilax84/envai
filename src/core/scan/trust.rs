//! The files a person looked at and trusts as they are: each by its real
//! path and the SHA-256 of its bytes then. A file changed since is not
//! trusted any more. A store that is not there, or cannot be read, trusts
//! nothing.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::store;

const FILE: &str = "trusted.json";

/// What files were trusted as before they were trusted anew: none where
/// they were not.
#[derive(Debug)]
pub struct Before(Vec<(String, Option<String>)>);

#[derive(Debug, Default)]
pub struct Trusted {
    files: BTreeMap<String, String>,
}

// Preserve ordinary JSON keys. Legacy keys containing U+FFFD could be
// lossy, so require fresh trust for those too. NUL cannot start a path.
fn path_key(file: &Path) -> std::borrow::Cow<'_, str> {
    use std::borrow::Cow;
    match file.to_str() {
        Some(path) if !path.contains('\u{fffd}') => Cow::Borrowed(path),
        _ => Cow::Owned(format!(
            "\0{}",
            hex::encode(file.as_os_str().as_encoded_bytes())
        )),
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

    /// Each file as it hashed, saved once; what each was trusted as before,
    /// for `put_back`.
    pub fn trust_all(config_dir: &Path, files: &[(PathBuf, String)]) -> Result<Before> {
        let mut trusted = Self::load(config_dir);
        let mut before = Vec::new();
        for (file, sha256) in files {
            let file = path_key(file).into_owned();
            let was = trusted.files.insert(file.clone(), sha256.clone());
            before.push((file, was));
        }
        store::save(config_dir, FILE, &trusted.files)?;
        Ok(Before(before))
    }

    /// The files trusted as they were before `trust_all`.
    pub fn put_back(config_dir: &Path, before: &Before) -> Result<()> {
        let mut trusted = Self::load(config_dir);
        for (file, was) in before.0.iter().rev() {
            match was {
                Some(sha256) => trusted.files.insert(file.clone(), sha256.clone()),
                None => trusted.files.remove(file),
            };
        }
        store::save(config_dir, FILE, &trusted.files)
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
    fn the_store_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        Trusted::trust(dir.path(), Path::new("/p/a.md"), "aa").unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir.path().join("scan")), 0o700);
        assert_eq!(mode(&Trusted::file(dir.path())), 0o600);
    }
}
