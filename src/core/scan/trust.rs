//! The files a person looked at and trusts as they are: each by its real
//! path and the SHA-256 of its bytes then. A file changed since is not
//! trusted any more. A store that is not there, or cannot be read, trusts
//! nothing. When each was trusted is kept beside it (`times`), for the
//! person's list.

mod contents;
mod entries;
mod plugins;
mod times;
mod versions;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};

use super::rules::{RUNS_UNREAD, Rule, SECRET_FILE, SECRET_IMPORT, SECRET_NEAR};
use super::ties::{Ties, Uses};
use super::{Finding, marketplace, scan_one, sha256_of_file, store};
use crate::core::fsutil::Locked;
use entries::Entries;
pub use entries::Gave;
use plugins::Plugins;
pub use plugins::{Held, Update};
use times::{Times, seconds};
pub use versions::plugin_of;

const FILE: &str = "trusted.json";

const LOCK: &str = "trusted.lock";
/// How long a change waits for another to end: each is two small files read
/// and written.
const WAIT: Duration = Duration::from_secs(5);

/// The store held for one change: it is read and written by nobody else
/// meanwhile, so no change is lost to another.
fn held(config_dir: &Path) -> Result<Locked> {
    store::lock(config_dir, LOCK, WAIT)?
        .context("another envai is changing what is trusted: try again in a moment")
}

/// Whether a rule tells of what a file leads to, which can be another thing
/// after an update though the file is the same.
pub fn is_of_what_it_leads_to(rule: &Rule) -> bool {
    let leads = [&SECRET_IMPORT, &SECRET_FILE, &SECRET_NEAR, &RUNS_UNREAD];
    leads.iter().any(|it| it.id == rule.id)
}

/// The file on the disk `file` is, or is packed in: what was found in an
/// archive is told of by the archive's path and its own, a `!` between.
pub fn on_disk(file: &Path) -> PathBuf {
    if let Some(path) = file.to_str().filter(|_| !file.exists()) {
        let archives = path
            .match_indices('!')
            .map(|(at, _)| Path::new(&path[..at]));
        if let Some(archive) = archives.into_iter().find(|it| it.is_file()) {
            return archive.to_path_buf();
        }
    }
    file.to_path_buf()
}

/// The entry of a marketplace a person names as `file`, `<list>!<plugin>`:
/// the name it is told of by and what it is trusted by now, or the file that
/// has no such single one. None where `file` is there itself, or no part of
/// its name is a file.
pub fn entry_named(file: &Path) -> Option<Result<(PathBuf, String), PathBuf>> {
    let list = on_disk(file);
    let plugin = file.to_str()?.strip_prefix(list.to_str()?)?;
    let plugin = plugin.strip_prefix('!')?;
    Some(marketplace::entry_in(&list, plugin).ok_or(list))
}

/// What `file` is trusted by now: hashed as a start hashes it, of a file of
/// servers what it starts, of a marketplace's entry it alone; none where it
/// is not there or cannot be read.
pub fn hash_now(file: &Path) -> Option<String> {
    let on_disk = on_disk(file);
    if let Some(entry) = marketplace::hash_now(&on_disk, file) {
        return entry;
    }
    let file = on_disk;
    let hashed = scan_one(&file).1;
    // An archive too large to look into has none there.
    hashed.or_else(|| sha256_of_file(&file).ok())
}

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
    /// Whether it is still as it was trusted; read, never changed.
    pub fn now(&self) -> AsTrusted {
        match hash_now(&self.file) {
            Some(sha256) if sha256 == self.sha256 => AsTrusted::Same,
            Some(_) => AsTrusted::Changed,
            None => AsTrusted::Gone,
        }
    }
}

/// The SHA-256 each file is trusted as, by its key.
type Files = BTreeMap<String, String>;

#[derive(Debug, Default)]
pub struct Trusted {
    files: Files,
    plugins: Plugins,
    entries: Entries,
}

// Preserve ordinary JSON keys. Legacy keys containing U+FFFD could be
// lossy, so require fresh trust for those too. NUL cannot start a path.
pub fn path_key(file: &Path) -> std::borrow::Cow<'_, str> {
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
pub fn path_of(key: &str) -> Option<PathBuf> {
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
        Self {
            files: store::load(config_dir, FILE),
            plugins: Plugins::load(config_dir),
            entries: Entries::load(config_dir),
        }
    }

    /// Whether `file`, which hashes to `sha256` now, is trusted. One whose
    /// bytes could not be read is not.
    pub fn trusts(&self, file: &Path, sha256: Option<&str>) -> bool {
        let kept = self.files.get(path_key(file).as_ref());
        sha256.is_some_and(|now| kept.is_some_and(|kept| kept == now))
    }

    /// Whether the marketplace has the trusted `file` used as it did not when
    /// a person trusted it.
    pub fn is_used_anew(&self, file: &Path, ties: &Ties) -> bool {
        let Some(then) = self.entries.then(file) else {
            return false;
        };
        let mut using = ties.entries_using(file).into_iter();
        using.any(|(entry, now)| !then.contains(now) && !self.plugins.is_known_use(file, entry))
    }

    /// What each plugin did, of which something is `found`, since another
    /// version of it was trusted.
    pub fn updates(&self, found: &[Finding], ties: &Ties) -> BTreeMap<PathBuf, Update> {
        self.plugins.updates(found, ties)
    }

    /// The same as `trust_for`, and how the files were used in a plugin, by
    /// which an update of it is compared.
    pub fn trust_used(
        config_dir: &Path,
        files: &[(PathBuf, String)],
        uses: &BTreeMap<PathBuf, Uses>,
        held: &Held,
    ) -> Result<()> {
        let gave = Gave::shown(files, uses);
        Self::trust_for(
            config_dir,
            files,
            || gave,
            || {
                // Only a note: without it an update is asked of in whole.
                let _ = Plugins::keep(config_dir, files, uses, held);
                Ok(())
            },
        )
    }

    /// Trusts `file` as it hashed to `sha256`, beside what was trusted.
    pub fn trust(config_dir: &Path, file: &Path, sha256: &str) -> Result<()> {
        let files = [(file.to_path_buf(), sha256.to_owned())];
        Self::trust_for(config_dir, &files, || Gave::now([file]), || Ok(()))
    }

    /// Each file trusted as it hashed, from before `act` on; where `act`
    /// fails, what was trusted is as it was. The store is held through it
    /// all, so `act` is short, and nobody else's decision is taken back with
    /// this one. A store that cannot be read is left for a person to look
    /// at, not written over. What marketplaces `gave` as a person was asked is
    /// kept beside it, asked for once `act` is done.
    pub fn trust_for<T>(
        config_dir: &Path,
        files: &[(PathBuf, String)],
        gave: impl FnOnce() -> Gave,
        act: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let _held = held(config_dir)?;
        let before = store::read::<Files>(config_dir, FILE)?.unwrap_or_default();
        let times_before = Times::load(config_dir);
        let (mut trusted, mut times) = (before.clone(), times_before.clone());
        let now = seconds(SystemTime::now());
        for (file, sha256) in files {
            let key = path_key(file).into_owned();
            times.set(&key, now);
            trusted.insert(key, sha256.clone());
        }
        store::save(config_dir, FILE, &trusted)?;
        // Only a note: a file trusted without it is listed with no date.
        let _ = times.save(config_dir);
        let done = act().or_else(|error| {
            store::save(config_dir, FILE, &before)
                .with_context(|| format!("{error:#}; and the trust given for it stays"))?;
            let _ = times_before.save(config_dir);
            Err(error)
        })?;
        // Only a note too: without it no new use of the file is told of.
        let _ = Entries::keep(config_dir, gave());
        Ok(done)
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
            let error = Trusted::trust(dir.path(), file, "aa").unwrap_err();
            assert!(error.to_string().contains("trusted.json"), "{error}");
            let kept = fs::read_to_string(Trusted::file(dir.path())).unwrap();
            assert_eq!(kept, broken, "left for a person to look at");
        }
        fs::remove_file(Trusted::file(dir.path())).unwrap();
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
        Trusted::trust_for(&config, &files, Gave::default, || Ok(())).unwrap();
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
    fn a_trust_for_what_failed_is_taken_back_with_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let file = PathBuf::from("/p/a.md");
        let never = PathBuf::from("/p/b.md");
        let mut times = Times::default();
        times.set(&path_key(&file), 5);
        times.save(dir.path()).unwrap();
        store::save(dir.path(), FILE, &BTreeMap::from([("/p/a.md", "aa")])).unwrap();
        let files = [
            (file.clone(), "bb".into()),
            (file.clone(), "dd".into()),
            (never.clone(), "cc".into()),
        ];
        let failed = Trusted::trust_for(dir.path(), &files, Gave::default, || -> Result<()> {
            let meanwhile = Trusted::load(dir.path());
            assert!(meanwhile.trusts(&file, Some("dd")) && meanwhile.trusts(&never, Some("cc")));
            anyhow::bail!("not moved")
        });
        assert_eq!(failed.unwrap_err().to_string(), "not moved");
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
    fn a_trust_that_cannot_be_taken_back_is_told_with_what_failed() {
        let dir = tempfile::tempdir().unwrap();
        let files = [(PathBuf::from("/p/a.md"), "aa".to_owned())];
        let failed = Trusted::trust_for(dir.path(), &files, Gave::default, || -> Result<()> {
            let store = Trusted::file(dir.path());
            fs::remove_file(&store).unwrap();
            fs::create_dir_all(store.join("in-the-way")).unwrap();
            anyhow::bail!("not moved")
        });
        let told = failed.unwrap_err().to_string();
        assert!(
            told.contains("not moved") && told.contains("stays"),
            "{told}"
        );
    }

    #[test]
    fn of_files_trusted_at_once_none_is_lost() {
        let dir = tempfile::tempdir().unwrap();
        let at_once = std::sync::Barrier::new(8);
        std::thread::scope(|scope| {
            for thread in 0..8 {
                let (dir, at_once) = (dir.path(), &at_once);
                scope.spawn(move || {
                    at_once.wait();
                    for n in 0..5 {
                        let file = PathBuf::from(format!("/p/{thread}-{n}.md"));
                        Trusted::trust(dir, &file, "aa").unwrap();
                    }
                });
            }
        });
        let listed = Trusted::listed(dir.path());
        assert_eq!(listed.len(), 40);
        assert!(listed.iter().all(|it| it.since.is_some()));
    }

    #[test]
    fn what_another_trusts_meanwhile_waits_and_is_not_taken_back() {
        let dir = tempfile::tempdir().unwrap();
        let file = PathBuf::from("/p/a.md");
        let files = [(file.clone(), "aa".to_owned())];
        std::thread::scope(|scope| {
            let mut other = None;
            let failed = Trusted::trust_for(dir.path(), &files, Gave::default, || -> Result<()> {
                // The same file as the same bytes, by a person elsewhere.
                other = Some(scope.spawn(|| Trusted::trust(dir.path(), &file, "aa")));
                std::thread::sleep(Duration::from_millis(200));
                assert!(!other.as_ref().unwrap().is_finished());
                anyhow::bail!("not moved")
            });
            assert!(failed.is_err());
            other.unwrap().join().unwrap().unwrap();
        });
        assert!(Trusted::load(dir.path()).trusts(&file, Some("aa")));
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
