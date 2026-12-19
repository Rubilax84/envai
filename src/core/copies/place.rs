//! Reading and writing one path of a project without being led out of it: a
//! folder on the way that is a link leads elsewhere, whoever made it.

use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::base::Kind;
use crate::core::fsutil::{temp_sibling, write_with_mode};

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
/// that is there keeps who may read and write it.
pub fn write(root: &Path, path: &Path, content: Option<&Content>) -> Result<()> {
    if !is_inside(path) || is_led_out(root, path) {
        bail!("{} would not stay in the project", path.display())
    }
    let at = root.join(path);
    let Some(content) = content else {
        fs::remove_file(&at).with_context(|| format!("cannot take away {}", at.display()))?;
        leave_no_empty(root, path);
        return Ok(());
    };
    if let Some(dir) = at.parent() {
        fs::create_dir_all(dir).with_context(|| format!("cannot make {}", dir.display()))?;
    }
    match content.kind {
        Kind::File | Kind::Program => {
            let there = at.symlink_metadata().ok().filter(|found| found.is_file());
            let mode = there.map(|found| found.permissions().mode() & 0o777);
            write_with_mode(&at, &content.bytes, mode_for(content.kind, mode))
        }
        Kind::Link => {
            let new = temp_sibling(&at);
            let to = std::ffi::OsStr::from_bytes(&content.bytes);
            let cannot = || format!("cannot make the link {}", at.display());
            symlink(to, &new).with_context(cannot)?;
            fs::rename(&new, &at)
                .inspect_err(|_| {
                    let _ = fs::remove_file(&new);
                })
                .with_context(cannot)
        }
        Kind::Repository => bail!("{} is a repository of its own", path.display()),
    }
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

/// Where a link at `path` leads, where that is out of the project.
pub fn leads_out(path: &Path, to: &Path) -> bool {
    if to.is_absolute() {
        return true;
    }
    let mut at: Vec<_> = path
        .parent()
        .unwrap_or(Path::new(""))
        .components()
        .collect();
    for part in to.components() {
        match part {
            Component::ParentDir if at.pop().is_none() => return true,
            Component::Normal(_) => at.push(part),
            _ => {}
        }
    }
    !at.is_empty() && !is_inside(&at.iter().collect::<PathBuf>())
}
