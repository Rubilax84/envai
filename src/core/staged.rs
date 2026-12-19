//! A file or a link made whole beside the place it is for, and then put
//! there in one step. One that is not put there is taken away again, and
//! only where it was made here.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rustix::fs::{AtFlags, unlinkat};

use super::fsutil::{PRIVATE_FILE, temp_sibling};

/// Renames `from` to `to` only where nothing is at `to`, a link that leads
/// nowhere included. Where the disk cannot promise that, it is an error.
pub fn move_exclusive(from: &Path, to: &Path) -> io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    Ok(renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE)?)
}

pub struct Staged {
    tmp: PathBuf,
    /// The folder it was made in, wherever that is by now; none where the
    /// folder may be written to and not read.
    dir: Option<File>,
}

impl Staged {
    /// `bytes` with `mode`, on the disk beside `path`.
    pub fn file(path: &Path, bytes: &[u8], mode: u32) -> io::Result<Self> {
        Self::file_at(temp_sibling(path), bytes, mode)
    }

    fn file_at(tmp: PathBuf, bytes: &[u8], mode: u32) -> io::Result<Self> {
        let dir = folder_of(&tmp);
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&tmp)?;
        // From here on it is this one's own to take away.
        let staged = Self { tmp, dir };
        // Set, not asked for: the umask would take bits off.
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(staged)
    }

    /// A link to `to`, beside `path`.
    pub fn link(path: &Path, to: &Path) -> io::Result<Self> {
        let tmp = temp_sibling(path);
        let dir = folder_of(&tmp);
        symlink(to, &tmp)?;
        Ok(Self { tmp, dir })
    }

    /// In the place of what is at `path`.
    pub fn replace(self, path: &Path) -> io::Result<()> {
        fs::rename(&self.tmp, path)
    }

    /// At `path`, where nothing is; `AlreadyExists` where something is.
    pub fn place_new(self, path: &Path) -> io::Result<()> {
        self.place_new_by(path, move_exclusive)
    }

    /// A disk that has no exclusive rename may still have hard links, which
    /// never take the place of anything either.
    fn place_new_by(
        self,
        path: &Path,
        rename: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> io::Result<()> {
        match rename(&self.tmp, path) {
            Err(error) if is_unsupported(&error) => fs::hard_link(&self.tmp, path),
            placed => placed,
        }
    }
}

impl Drop for Staged {
    /// Once renamed it is not there any more. Where its folder was moved, it
    /// is taken from there, and nothing from what has the folder's name now.
    fn drop(&mut self) {
        let _ = match (&self.dir, self.tmp.file_name()) {
            (Some(dir), Some(name)) => unlinkat(dir, name, AtFlags::empty()).map_err(Into::into),
            _ => fs::remove_file(&self.tmp),
        };
    }
}

fn folder_of(tmp: &Path) -> Option<File> {
    File::open(tmp.parent()?).ok()
}

/// Linux says `EINVAL` of a disk that does not know the flag.
fn is_unsupported(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        ErrorKind::Unsupported | ErrorKind::InvalidInput
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsupported(_: &Path, _: &Path) -> io::Result<()> {
        Err(rustix::io::Errno::INVAL.into())
    }

    fn held(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap();
        let name = |entry: io::Result<fs::DirEntry>| entry.unwrap().file_name();
        let names = entries.map(|entry| name(entry).into_string().unwrap());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_file_takes_the_place_of_nothing_whatever_the_disk_can() {
        for rename in [move_exclusive, unsupported] {
            let dir = tempfile::tempdir().unwrap();
            let at = dir.path().join("a");
            let staged = || Staged::file(&at, b"new", 0o640).unwrap();
            staged().place_new_by(&at, rename).unwrap();
            assert_eq!(fs::read(&at).unwrap(), b"new");
            let mode = fs::metadata(&at).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);

            fs::write(&at, "a person's").unwrap();
            let error = staged().place_new_by(&at, rename).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::AlreadyExists);
            assert_eq!(fs::read(&at).unwrap(), b"a person's");

            fs::remove_file(&at).unwrap();
            symlink("/nowhere/at/all", &at).unwrap();
            assert!(staged().place_new_by(&at, rename).is_err());
            assert!(at.is_symlink());
            assert_eq!(held(dir.path()), ["a"], "nothing of it is left beside");
        }
    }

    #[test]
    fn another_failure_is_not_tried_another_way() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("a");
        let staged = Staged::file(&at, b"new", 0o600).unwrap();
        let denied = |_: &Path, _: &Path| Err(ErrorKind::PermissionDenied.into());
        let error = staged.place_new_by(&at, denied).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::PermissionDenied);
        assert!(held(dir.path()).is_empty());
    }

    #[test]
    fn a_name_somebody_else_is_writing_under_is_left_to_them() {
        let dir = tempfile::tempdir().unwrap();
        let theirs = dir.path().join(".a.1-1.tmp");
        fs::write(&theirs, "theirs").unwrap();
        assert!(Staged::file_at(theirs.clone(), b"new", 0o600).is_err());
        assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
    }

    #[test]
    fn one_whose_folder_was_moved_is_taken_away_from_there() {
        let dir = tempfile::tempdir().unwrap();
        let (d, was) = (dir.path().join("d"), dir.path().join("was"));
        type Make = fn(&Path) -> io::Result<Staged>;
        let makes: [Make; 2] = [
            |at| Staged::file(at, b"new", 0o600),
            |at| Staged::link(at, Path::new("b")),
        ];
        for make in makes {
            fs::create_dir(&d).unwrap();
            let staged = make(&d.join("a")).unwrap();
            fs::rename(&d, &was).unwrap();
            fs::create_dir(&d).unwrap();
            let theirs = d.join(staged.tmp.file_name().unwrap());
            fs::write(&theirs, "theirs").unwrap();
            drop(staged);
            assert!(held(&was).is_empty());
            assert_eq!(fs::read(&theirs).unwrap(), b"theirs");
            fs::remove_dir_all(&d).unwrap();
            fs::remove_dir(&was).unwrap();
        }
    }

    #[test]
    fn a_folder_that_may_be_written_to_and_not_read_is_left_clean_too() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path().join("d");
        fs::create_dir(&d).unwrap();
        let mode = |mode| fs::set_permissions(&d, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o300);
        let staged = Staged::file(&d.join("a"), b"new", 0o600);
        let made = staged.map(drop);
        mode(0o700);
        made.unwrap();
        assert!(held(&d).is_empty());
    }

    #[test]
    fn a_link_takes_the_place_of_what_is_there_and_one_not_used_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("a");
        fs::write(&at, "old").unwrap();
        drop(Staged::link(&at, Path::new("b")).unwrap());
        assert_eq!(held(dir.path()), ["a"]);
        assert!(!at.is_symlink());
        let staged = Staged::link(&at, Path::new("b")).unwrap();
        staged.replace(&at).unwrap();
        assert_eq!(fs::read_link(&at).unwrap(), Path::new("b"));
        assert_eq!(held(dir.path()), ["a"]);
    }
}
