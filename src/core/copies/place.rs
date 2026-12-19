//! Reading and writing one path of a project without being led out of it: a
//! folder on the way that is a link leads elsewhere, whoever made it.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};

use super::base::Kind;
use crate::core::staged::Staged;

const FILE: u32 = 0o644;
const PROGRAM: u32 = 0o755;
const RUNS: u32 = 0o111;
const GIT: &str = ".git";

/// What a path holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Content {
    pub kind: Kind,
    pub bytes: Vec<u8>,
}

/// Whether `path` is one of the project's own: inside it, and no part of a
/// repository's `.git`, whose settings and hooks run by themselves.
pub fn is_inside(path: &Path) -> bool {
    let mut parts = path.components();
    parts.clone().next().is_some()
        && parts.all(|part| match part {
            Component::Normal(name) => !name.eq_ignore_ascii_case(GIT),
            _ => false,
        })
}

/// Whether a folder on the way to `path` in `root` is something else: a link
/// or a file.
pub fn is_led_out(root: &Path, path: &Path) -> bool {
    led_out_at(root, path).is_some()
}

/// The topmost of them: what would have to go for `path` to be reached.
pub fn led_out_at<'a>(root: &Path, path: &'a Path) -> Option<&'a Path> {
    let above = path.ancestors().skip(1);
    let others = above.filter(|dir| {
        let found = root.join(dir).symlink_metadata();
        *dir != Path::new("") && found.is_ok_and(|found| !found.is_dir())
    });
    others.last()
}

/// Whether `path` is a folder that is gone once every file `goes` names is.
pub fn is_folder_of(root: &Path, path: &Path, goes: &dyn Fn(&Path) -> bool) -> bool {
    let Ok(entries) = fs::read_dir(root.join(path)) else {
        return false;
    };
    let mut held = 0;
    let all_go = entries.into_iter().all(|entry| {
        held += 1;
        let Ok(entry) = entry else {
            return false;
        };
        let at = path.join(entry.file_name());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => is_folder_of(root, &at, goes),
            _ => goes(&at),
        }
    });
    all_go && held > 0
}

/// What `path` of `root` holds, or `None` where nothing is there. A folder
/// is an error: no file of a project is one.
pub fn read(root: &Path, path: &Path) -> Result<Option<Content>> {
    if !is_inside(path) {
        bail!("{} is not a file of the project", path.display())
    }
    if is_led_out(root, path) {
        return Ok(None);
    }
    let at = root.join(path);
    let found = match at.symlink_metadata() {
        Ok(found) => found,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("cannot read {}", at.display()));
        }
    };
    let cannot = || format!("cannot read {}", at.display());
    if found.is_symlink() {
        let to = fs::read_link(&at).with_context(cannot)?;
        return Ok(Some(Content {
            kind: Kind::Link,
            bytes: to.into_os_string().into_vec(),
        }));
    }
    if !found.is_file() {
        bail!("{} is neither a file nor a link", at.display())
    }
    Ok(Some(Content {
        kind: match found.permissions().mode() & 0o100 {
            0 => Kind::File,
            _ => Kind::Program,
        },
        bytes: fs::read(&at).with_context(cannot)?,
    }))
}

/// Puts `content` at `path` of `root`, or takes away what is there. A file
/// that is there keeps who may read and write it. `ready` is asked once the
/// new file is on the disk beside its place: a person may have saved theirs
/// in the time that took. Its error leaves theirs, and so does a save while
/// it looked; where there was none
/// the new one takes the place of nothing.
pub fn write(
    root: &Path,
    path: &Path,
    content: Option<&Content>,
    ready: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if !is_inside(path) || is_led_out(root, path) {
        bail!("{} would not stay in the project", path.display())
    }
    let at = root.join(path);
    let still = || {
        let before = mark(&at);
        ready()?;
        if is_led_out(root, path) {
            bail!("{} would not stay in the project", path.display())
        }
        // One saved while `ready` was still reading the one before it.
        if mark(&at) != before {
            bail!("{} changed in the project just now", path.display())
        }
        Ok(())
    };
    let Some(content) = content else {
        still()?;
        fs::remove_file(&at).with_context(|| format!("cannot take away {}", at.display()))?;
        leave_no_empty(root, path);
        return Ok(());
    };
    if let Some(dir) = at.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    }
    let there = at.symlink_metadata().ok();
    let cannot = || format!("cannot write {}", at.display());
    let placed = match content.kind {
        Kind::File | Kind::Program => {
            let file = there.as_ref().filter(|found| found.is_file());
            let mode = file.map(|found| found.permissions().mode() & 0o777);
            let mode = mode_for(content.kind, mode);
            let new = Staged::file(&at, &content.bytes, mode).with_context(cannot)?;
            still()?;
            settle(new, &at, there.is_some())
        }
        Kind::Link => {
            let to = Path::new(OsStr::from_bytes(&content.bytes));
            match there {
                Some(_) => {
                    let new = Staged::link(&at, to).with_context(cannot)?;
                    still()?;
                    new.replace(&at)
                }
                None => {
                    still()?;
                    symlink(to, &at)
                }
            }
        }
        Kind::Repository => bail!("{} is a repository of its own", path.display()),
    };
    placed.with_context(cannot)
}

/// Puts `new` at `at`. Where nothing `was_there`, what came in this very
/// instant stays.
fn settle(new: Staged, at: &Path, was_there: bool) -> io::Result<()> {
    match was_there {
        true => new.replace(at),
        false => new.place_new(at),
    }
}

/// What tells what is at a path from what is there once it was saved again,
/// in its place or over it.
fn mark(at: &Path) -> Option<[i64; 7]> {
    let found = at.symlink_metadata().ok()?;
    Some([
        found.dev() as i64,
        found.ino() as i64,
        found.size() as i64,
        found.mtime(),
        found.mtime_nsec(),
        found.ctime(),
        found.ctime_nsec(),
    ])
}

/// The mode of a file that had `there`, once it is of `kind`: whoever may
/// read it may then also run it, or nobody may.
fn mode_for(kind: Kind, there: Option<u32>) -> u32 {
    match (kind, there) {
        (Kind::Program, None) => PROGRAM,
        (Kind::Program, Some(mode)) => mode | ((mode & 0o444) >> 2),
        (_, None) => FILE,
        (_, Some(mode)) => mode & !RUNS,
    }
}

/// The folders that held only what was taken away, as git leaves none.
fn leave_no_empty(root: &Path, path: &Path) {
    for dir in path.ancestors().skip(1) {
        if dir == Path::new("") || fs::remove_dir(root.join(dir)).is_err() {
            return;
        }
    }
}

/// Whether a link at `path` to `to` could lead out of the project. One that
/// goes through another link leads where that one does, which is not known
/// from its text: `is_link` tells of each step whether it is one, and such a
/// link counts as leading out, as does one that steps back up from a name.
pub fn leads_out(path: &Path, to: &Path, is_link: impl Fn(&Path) -> bool) -> bool {
    if to.is_absolute() {
        return true;
    }
    let mut at = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let mut named = false;
    for part in to.components() {
        match part {
            Component::ParentDir if named || !at.pop() => return true,
            Component::Normal(name) => {
                named = true;
                at.push(name);
                if is_link(&at) {
                    return true;
                }
            }
            _ => {}
        }
    }
    at != Path::new("") && !is_inside(&at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(bytes: &str) -> Content {
        Content {
            kind: Kind::File,
            bytes: bytes.into(),
        }
    }

    fn link(to: &str) -> Content {
        Content {
            kind: Kind::Link,
            bytes: to.into(),
        }
    }

    #[test]
    fn what_a_person_saves_while_the_new_one_is_written_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let at = root.join("d/a");
        for new in [file("agent"), link("b")] {
            // There was one, and the person changed it: `ready` finds out.
            fs::create_dir_all(root.join("d")).unwrap();
            fs::write(&at, "old").unwrap();
            let save = || {
                fs::write(&at, "mine").unwrap();
                bail!("changed")
            };
            assert!(write(root, Path::new("d/a"), Some(&new), save).is_err());
            assert_eq!(fs::read_to_string(&at).unwrap(), "mine");
            // There was none, and theirs came after the last look.
            fs::remove_file(&at).unwrap();
            let save = || Ok(fs::write(&at, "mine")?);
            assert!(write(root, Path::new("d/a"), Some(&new), save).is_err());
            assert_eq!(fs::read_to_string(&at).unwrap(), "mine");
            assert_eq!(fs::read_dir(root.join("d")).unwrap().count(), 1);
        }
    }

    #[test]
    fn what_is_saved_while_it_is_looked_at_stays() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let at = root.join("a");
        let over = || Ok(fs::write(&at, "mine")?);
        let in_its_place = || {
            fs::write(root.join("b"), "mine")?;
            Ok(fs::rename(root.join("b"), &at)?)
        };
        for new in [Some(file("agent")), Some(link("b")), None] {
            let saves: [&dyn Fn() -> Result<()>; 2] = [&over, &in_its_place];
            for save in saves {
                fs::write(&at, "old").unwrap();
                let error = write(root, Path::new("a"), new.as_ref(), save).unwrap_err();
                assert!(error.to_string().contains("just now"), "{error}");
                assert_eq!(fs::read_to_string(&at).unwrap(), "mine");
            }
            fs::write(&at, "old").unwrap();
            let save = || bail!("changed");
            assert!(write(root, Path::new("a"), new.as_ref(), save).is_err());
            assert_eq!(fs::read_to_string(&at).unwrap(), "old");
        }
    }

    #[test]
    fn what_came_where_nothing_was_stays() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().join("a");
        let new = || Staged::file(&at, b"agent", FILE).unwrap();
        fs::write(&at, "mine").unwrap();
        assert!(settle(new(), &at, false).is_err());
        assert_eq!(fs::read_to_string(&at).unwrap(), "mine");
        settle(new(), &at, true).unwrap();
        assert_eq!(fs::read_to_string(&at).unwrap(), "agent");
    }

    #[test]
    fn a_folder_that_became_a_link_meanwhile_is_not_written_through() {
        let dir = tempfile::tempdir().unwrap();
        let (root, outside) = (dir.path().join("p"), dir.path().join("out"));
        for made in [root.join("d"), outside.clone()] {
            fs::create_dir_all(made).unwrap();
        }
        for new in [file("agent"), link("b")] {
            let swap = || {
                fs::rename(root.join("d"), root.join("was"))?;
                Ok(symlink(&outside, root.join("d"))?)
            };
            assert!(write(&root, Path::new("d/a"), Some(&new), swap).is_err());
            assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
            assert_eq!(fs::read_dir(root.join("was")).unwrap().count(), 0);
            fs::remove_file(root.join("d")).unwrap();
            fs::rename(root.join("was"), root.join("d")).unwrap();
        }
    }

    #[test]
    fn each_kind_is_put_where_nothing_and_where_something_was() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = Path::new("a");
        let ok = || Ok(());
        for new in [file("1"), link("x"), link("y"), file("2")] {
            write(root, a, Some(&new), ok).unwrap();
            assert_eq!(read(root, a).unwrap().unwrap(), new);
        }
        write(root, a, None, ok).unwrap();
        assert_eq!(read(root, a).unwrap(), None);
        write(root, a, Some(&link("x")), ok).unwrap();
        assert_eq!(read(root, a).unwrap().unwrap(), link("x"));
    }

    #[test]
    fn a_link_that_goes_through_another_leads_out() {
        let links = ["ext", "d/here"].map(Path::new);
        let out = |path: &str, to: &str| {
            leads_out(Path::new(path), Path::new(to), |at| links.contains(&at))
        };
        for (path, to) in [
            ("a", "/etc"),
            ("a", ".."),
            ("d/a", "../../x"),
            ("a", ".git/config"),
            ("a", "ext"),
            ("a", "ext/bin"),
            ("d/a", "../ext/bin"),
            ("a", "d/here/x"),
            ("a", "d/../x"),
            ("a", "d/x/.."),
        ] {
            assert!(out(path, to), "{path} -> {to}");
        }
        for (path, to) in [
            ("a", "d/x"),
            ("a", "./d/./x"),
            ("d/a", "../x"),
            ("d/a", "here2"),
            ("d/a", ".."),
            ("d/e/a", "../../x"),
            ("a", "."),
        ] {
            assert!(!out(path, to), "{path} -> {to}");
        }
    }
}
