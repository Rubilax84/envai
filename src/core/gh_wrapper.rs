//! `gh` for the agents envai does not start (Codex, Antigravity, a
//! terminal): a small sh script ahead of the real gh on `PATH` that picks the
//! folder of the GitHub login by the folder it is run in, then runs the real
//! gh. envai writes it, rewrites it and takes it away. A `gh` in its place
//! that is not envai's own is never touched. No token passes through it: it
//! only names the folder gh reads.

use std::env;
use std::ffi::OsStr;
use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::fsutil::write_program;
use super::github::CONFIG_DIR_VAR;
use super::profile::Profiles;
use super::text::single_quoted;

/// The line that tells envai's own wrapper from any other `gh`.
pub const MARKER: &str = "# envai: gh with the GitHub login of the folder's profile";
const NAME: &str = "gh";
/// How much of a program is read to tell whether it is the wrapper.
const PEEK: u64 = 512;

/// gh in `folder` and every folder inside it uses the login kept in `dir`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Route {
    pub folder: PathBuf,
    pub dir: PathBuf,
}

/// Every folder of every profile that names a folder for gh's login, in
/// whatever way the folder came to use it.
pub fn routes(profiles: &Profiles) -> Vec<Route> {
    let mut routes = Vec::new();
    for profile in &profiles.list {
        let config = profile.record.as_ref().map(|record| &record.config);
        let Some(dir) = config.and_then(|config| config.gh_config.as_ref()) else {
            continue;
        };
        for folder in profile.folders.keys() {
            routes.push(Route {
                folder: folder.clone(),
                dir: dir.clone(),
            });
        }
    }
    routes
}

/// The wrapper's text. A folder inside another goes first, so the nearer one
/// wins; the match is on a whole folder name, `"$PWD/"` against `folder/`,
/// so `~/work/app` does not take in `~/work/apple`. Every path is quoted.
pub fn script(routes: &[Route], real: &Path) -> String {
    let mut routes: Vec<&Route> = routes.iter().collect();
    routes.sort_by(|a, b| {
        let depth = |route: &Route| route.folder.components().count();
        depth(b).cmp(&depth(a)).then(a.folder.cmp(&b.folder))
    });
    let quoted = |path: &Path| single_quoted(&path.to_string_lossy());
    let mut text = format!(
        "#!/bin/sh\n{MARKER}\n# envai writes and removes this file; see envai config gh-config.\n"
    );
    if !routes.is_empty() {
        text.push_str("case \"$PWD/\" in\n");
        for route in routes {
            let folder = single_quoted(&format!("{}/", route.folder.to_string_lossy()));
            text.push_str(&format!(
                "  {folder}*) {CONFIG_DIR_VAR}={}; export {CONFIG_DIR_VAR} ;;\n",
                quoted(&route.dir)
            ));
        }
        text.push_str("esac\n");
    }
    text.push_str(&format!("exec {} \"$@\"\n", quoted(real)));
    text
}

/// Whether `text` is a wrapper envai wrote.
pub fn is_ours(text: &[u8]) -> bool {
    let text = String::from_utf8_lossy(text);
    text.lines().nth(1) == Some(MARKER)
}

/// What became of the wrapper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Written,
    Unchanged,
    Removed,
    /// No profile names a folder and there is no wrapper of envai's.
    NotNeeded,
    /// A `gh` that is not envai's own is in its place.
    Foreign,
    /// No gh on `PATH` but the wrapper.
    NoGh,
    /// Its folder is not on `PATH` ahead of the real gh, so nothing would
    /// run it.
    NotFirst {
        real: PathBuf,
    },
}

/// The wrapper's place, a folder of the person's on `PATH`.
pub struct Wrapper {
    pub file: PathBuf,
}

impl Wrapper {
    /// `~/.local/bin/gh`, where the installers of Claude and others put
    /// their programs and which a Mac set up for them has first on `PATH`.
    pub fn in_home(home: &Path) -> Self {
        Self {
            file: home.join(".local/bin").join(NAME),
        }
    }

    /// The wrapper as `routes` want it, with `path` the `PATH` it is run on.
    pub fn sync(&self, routes: &[Route], path: Option<&OsStr>) -> Result<Outcome> {
        let found = self.found()?;
        let ours = found.as_deref().is_some_and(is_ours);
        if found.is_some() && !ours {
            return Ok(match routes.is_empty() {
                true => Outcome::NotNeeded,
                false => Outcome::Foreign,
            });
        }
        if routes.is_empty() {
            if !ours {
                return Ok(Outcome::NotNeeded);
            }
            fs::remove_file(&self.file)
                .with_context(|| format!("cannot remove {}", self.file.display()))?;
            return Ok(Outcome::Removed);
        }
        let Some(real) = self.real_gh(path) else {
            return Ok(Outcome::NoGh);
        };
        if !self.comes_first(path, &real) {
            return Ok(Outcome::NotFirst { real });
        }
        let text = script(routes, &real);
        if found.as_deref() == Some(text.as_bytes()) {
            return Ok(Outcome::Unchanged);
        }
        if let Some(dir) = self.file.parent() {
            fs::create_dir_all(dir)?;
        }
        write_program(&self.file, text.as_bytes())?;
        Ok(Outcome::Written)
    }

    /// What is in the wrapper's place: a link counts as somebody else's and
    /// is not followed.
    fn found(&self) -> Result<Option<Vec<u8>>> {
        match fs::symlink_metadata(&self.file) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error).context(format!("cannot read {}", self.file.display())),
            Ok(meta) if !meta.is_file() => Ok(Some(Vec::new())),
            Ok(_) => fs::read(&self.file)
                .map(Some)
                .with_context(|| format!("cannot read {}", self.file.display())),
        }
    }

    /// The gh the wrapper runs: the first on `path` that is neither in the
    /// wrapper's folder, nor the wrapper by another name, nor another copy
    /// of it, so the wrapper never runs itself.
    pub fn real_gh(&self, path: Option<&OsStr>) -> Option<PathBuf> {
        let own_dir = self.file.parent().and_then(|dir| dir.canonicalize().ok());
        let own_file = self.file.canonicalize().ok();
        env::split_paths(path?).find_map(|dir| {
            if dir.as_os_str().is_empty() || !dir.is_absolute() {
                return None;
            }
            let found = dir.join(NAME);
            let real = found.canonicalize().ok()?;
            let in_own_dir = own_dir.is_some() && dir.canonicalize().ok() == own_dir;
            let skipped = in_own_dir || Some(&real) == own_file.as_ref() || carries_marker(&real);
            (!skipped && is_program(&real)).then_some(found)
        })
    }

    /// Whether the wrapper's folder is on `path` ahead of `real`'s.
    fn comes_first(&self, path: Option<&OsStr>, real: &Path) -> bool {
        let canonical = |dir: &Path| dir.canonicalize().ok();
        let (Some(own), Some(theirs)) = (
            self.file.parent().and_then(canonical),
            real.parent().and_then(canonical),
        ) else {
            return false;
        };
        let place = |wanted: &PathBuf| {
            path.map(env::split_paths)
                .into_iter()
                .flatten()
                .position(|dir| canonical(&dir).as_ref() == Some(wanted))
        };
        matches!((place(&own), place(&theirs)), (Some(own), Some(theirs)) if own < theirs)
    }
}

fn is_program(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn carries_marker(path: &Path) -> bool {
    let mut head = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(PEEK).read_to_end(&mut head))
        .is_ok_and(|_| is_ours(&head))
}
