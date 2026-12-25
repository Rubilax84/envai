//! What a working copy held when it was made, and what changed in it since.
//!
//! The copy's own `.git` is its agent's to change, settings and hooks
//! included, so nothing here is asked of it. envai keeps a git store of its
//! own, out of the agent's reach, and has git look at the copy's files
//! through that: no setting, filter or hook the agent wrote takes part, and
//! a file is always the bytes it holds.

use std::collections::{HashMap, HashSet};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::core::bounded;
use crate::core::fsutil::{PRIVATE_DIR, temp_sibling};
use crate::core::programs;

const WAIT: Duration = Duration::from_secs(600);
const MOST: usize = 1024 * 1024 * 1024;

/// Over what a copy's `.gitattributes` says: no conversion, no program, and
/// no file passed off as binary to keep its change from being shown.
const ATTRIBUTES: &str = "* -text -filter -ident -working-tree-encoding !diff !eol\n";

/// What git names a file that is not there by.
const NO_MODE: &str = "000000";

/// What a change does to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Program,
    Link,
    /// A repository inside the copy, of which only a commit's name is known.
    Repository,
}

impl Kind {
    fn of(mode: &str) -> Result<Option<Self>> {
        Ok(Some(match mode {
            NO_MODE => return Ok(None),
            "100644" => Self::File,
            "100755" => Self::Program,
            "120000" => Self::Link,
            "160000" => Self::Repository,
            _ => bail!("git says a mode envai does not know: {mode}"),
        }))
    }

    fn mode(self) -> &'static str {
        match self {
            Self::File => "100644",
            Self::Program => "100755",
            Self::Link => "120000",
            Self::Repository => "160000",
        }
    }
}

/// One side of a change: what the path held.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub kind: Kind,
    /// git's name of the bytes.
    pub object: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Where, in the project.
    pub path: PathBuf,
    pub before: Option<Held>,
    pub after: Option<Held>,
}

/// The bytes of files, by git's names of them.
pub struct Blobs(HashMap<String, Vec<u8>>);

impl Blobs {
    pub fn of(&self, held: &Held) -> Result<&[u8]> {
        let found = self.0.get(&held.object);
        let found = found.with_context(|| format!("envai has no copy of {}", held.object))?;
        Ok(found)
    }

    /// `cat-file --batch` writes `<name> blob <size>`, a line end, the bytes
    /// and another line end.
    fn read(mut said: &[u8]) -> Result<Self> {
        let mut blobs = HashMap::new();
        while let Some(end) = said.iter().position(|&b| b == b'\n') {
            let head = String::from_utf8_lossy(&said[..end]).into_owned();
            let parts: Vec<&str> = head.split(' ').collect();
            let size = match parts[..] {
                [_, "blob", size] => size.parse::<usize>().ok(),
                _ => None,
            };
            let rest = &said[end + 1..];
            let Some((bytes, rest)) = size.and_then(|size| rest.split_at_checked(size)) else {
                bail!("git says what envai cannot read: {head}")
            };
            blobs.insert(parts[0].to_owned(), bytes.to_vec());
            said = rest.strip_prefix(b"\n").unwrap_or(rest);
        }
        Ok(Self(blobs))
    }
}

/// envai's git store for one copy.
pub struct Base {
    store: PathBuf,
    env: Vec<(OsString, OsString)>,
    /// The program, looked for once.
    git: PathBuf,
}

impl Base {
    pub fn at(store: PathBuf, env: impl IntoIterator<Item = (OsString, OsString)>) -> Self {
        let gits = |name: &OsString| name.as_bytes().starts_with(b"GIT_");
        let env: Vec<_> = env.into_iter().filter(|(name, _)| !gits(name)).collect();
        let path = env.iter().find(|(name, _)| name == "PATH");
        let git = programs::to_start("git", path.map(|(_, path)| path.clone()), &[]);
        Self { store, env, git }
    }

    /// A new store, which leaves out what `ignored` (in `.gitignore`'s
    /// words) names besides what the project's own files do.
    pub fn make(&self, ignored: &str) -> Result<()> {
        let mut init = self.git();
        init.args(["init", "--quiet", "--bare", "--template="]);
        self.said(&mut init, Stdio::null())?;
        let info = self.store.join("info");
        fs::create_dir_all(&info)?;
        fs::write(info.join("attributes"), ATTRIBUTES)?;
        fs::write(info.join("exclude"), ignored)?;
        Ok(())
    }

    /// The name of exactly `files` as they are in `work`, ignored or not.
    pub fn first(&self, work: &Path, files: &[PathBuf]) -> Result<String> {
        let mut listed = Vec::new();
        for file in files {
            listed.extend(file.as_os_str().as_bytes());
            listed.push(0);
        }
        let index = self.index()?;
        let mut add = self.looking_at(work, &index);
        add.env("GIT_LITERAL_PATHSPECS", "1").args([
            "add",
            "--force",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ]);
        if !files.is_empty() {
            self.said(&mut add, index.holding(&listed)?)?;
        }
        self.tree(work, &index)
    }

    /// The name of what `work` holds now: each file of `before`, ignored or
    /// not, and each new one that is not ignored. New repositories inside are
    /// left out and named beside it: git knows a repository by its commit
    /// alone, and one with none yet would stop it.
    pub fn now(&self, work: &Path, before: &str) -> Result<(String, Vec<PathBuf>)> {
        let index = self.index()?;
        let mut read = self.looking_at(work, &index);
        read.args(["read-tree", before]);
        self.said(&mut read, Stdio::null())?;
        let mut others = self.looking_at(work, &index);
        others.args(["ls-files", "-z", "--others", "--exclude-standard"]);
        let others = self.said(&mut others, Stdio::null())?;
        let repositories: Vec<&[u8]> = split(&others).filter(|at| at.ends_with(b"/")).collect();
        let mut asked = b".\0".to_vec();
        for repository in &repositories {
            asked.extend(b":(top,exclude,literal)");
            asked.extend(*repository);
            asked.push(0);
        }
        let mut add = self.looking_at(work, &index);
        add.args([
            "add",
            "--all",
            "--pathspec-from-file=-",
            "--pathspec-file-nul",
        ]);
        self.said(&mut add, index.holding(&asked)?)?;
        let repositories = repositories.into_iter().map(path).collect();
        Ok((self.tree(work, &index)?, repositories))
    }

    /// New files and folders of `work` that are ignored, and so are in no
    /// answer of `now`.
    pub fn ignored(&self, work: &Path, before: &str) -> Result<Vec<PathBuf>> {
        let index = self.index()?;
        let mut read = self.looking_at(work, &index);
        read.args(["read-tree", before]);
        self.said(&mut read, Stdio::null())?;
        let mut list = self.looking_at(work, &index);
        list.args([
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ]);
        let said = self.said(&mut list, Stdio::null())?;
        Ok(split(&said).map(path).collect())
    }

    /// Every file that differs between two states.
    pub fn changes(&self, before: &str, after: &str) -> Result<Vec<Change>> {
        let mut diff = self.git();
        diff.args(["diff-tree", "-r", "-z", "--no-renames", "--raw"]);
        diff.args(["--no-abbrev", before, after]);
        let said = self.said(&mut diff, Stdio::null())?;
        let mut parts = split(&said);
        let mut changes = Vec::new();
        while let Some(what) = parts.next() {
            let what = std::str::from_utf8(what).context("git says what envai cannot read")?;
            let said: Vec<&str> = what.trim_start_matches(':').split(' ').collect();
            let (&[old_mode, new_mode, old, new, _], Some(at)) = (&said[..], parts.next()) else {
                bail!("git says a change envai cannot read: {what}")
            };
            let held = |mode, object: &str| -> Result<Option<Held>> {
                let object = object.to_owned();
                Ok(Kind::of(mode)?.map(|kind| Held { kind, object }))
            };
            changes.push(Change {
                path: path(at),
                before: held(old_mode, old)?,
                after: held(new_mode, new)?,
            });
        }
        Ok(changes)
    }

    /// The same as a person reads it, of `paths` or of all.
    pub fn diff(&self, before: &str, after: &str, paths: &[PathBuf]) -> Result<String> {
        let mut diff = self.git();
        diff.env("GIT_LITERAL_PATHSPECS", "1");
        diff.args(["diff", "--no-ext-diff", "--no-textconv", "--no-color"]);
        diff.args(["--no-renames", before, after, "--"]);
        diff.args(paths);
        let said = self.said(&mut diff, Stdio::null())?;
        Ok(String::from_utf8_lossy(&said).into_owned())
    }

    /// What both sides of `changes` held, read in one go.
    pub fn blobs<'a>(&self, changes: impl IntoIterator<Item = &'a Change>) -> Result<Blobs> {
        let sides = changes
            .into_iter()
            .flat_map(|one| [&one.before, &one.after]);
        let held = sides.flatten().filter(|held| held.kind != Kind::Repository);
        let names: HashSet<&str> = held.map(|held| held.object.as_str()).collect();
        let asked: String = names.iter().map(|name| format!("{name}\n")).collect();
        let scratch = self.index()?;
        let mut cat = self.git();
        cat.args(["cat-file", "--batch"]);
        let said = self.said(&mut cat, scratch.holding(asked.as_bytes())?)?;
        Blobs::read(&said)
    }

    /// The name of `before` once `taken` are in it.
    pub fn with(&self, before: &str, taken: &[Change]) -> Result<String> {
        let index = self.index()?;
        let mut read = self.looking_at(&self.store, &index);
        read.args(["read-tree", before]);
        self.said(&mut read, Stdio::null())?;
        let mut listed = Vec::new();
        // What goes first: a folder may stand where a file was.
        let (gone, put): (Vec<_>, Vec<_>) = taken.iter().partition(|one| one.after.is_none());
        for change in gone.into_iter().chain(put) {
            let (mode, object) = match (&change.after, &change.before) {
                (Some(after), _) => (after.kind.mode(), &after.object),
                (None, Some(before)) => (NO_MODE, &before.object),
                (None, None) => continue,
            };
            listed.extend(format!("{mode} {object}\t").into_bytes());
            listed.extend(change.path.as_os_str().as_bytes());
            listed.push(0);
        }
        let mut update = self.looking_at(&self.store, &index);
        update.args(["update-index", "-z", "--index-info"]);
        self.said(&mut update, index.holding(&listed)?)?;
        self.tree(&self.store, &index)
    }

    /// A place for an index no other run uses. A kept one would spare reading
    /// files again, and would believe the times an agent can set.
    fn index(&self) -> Result<Scratch> {
        Scratch::in_dir(&self.store)
    }

    fn tree(&self, work: &Path, index: &Scratch) -> Result<String> {
        let mut write = self.looking_at(work, index);
        write.arg("write-tree");
        let said = self.said(&mut write, Stdio::null())?;
        Ok(String::from_utf8(said)?.trim().to_owned())
    }

    fn looking_at(&self, work: &Path, index: &Scratch) -> Command {
        let mut git = self.git();
        git.current_dir(work)
            .env("GIT_WORK_TREE", work)
            .env("GIT_INDEX_FILE", index.0.join("index"));
        git
    }

    /// git on envai's store, by no settings but these.
    fn git(&self) -> Command {
        let mut git = Command::new(&self.git);
        git.args(["--no-pager", "-c", "core.hooksPath=/dev/null"])
            .args(["-c", "core.fsmonitor=false", "-c", "core.autocrlf=false"])
            .args(["-c", "core.protectHFS=true", "-c", "core.protectNTFS=true"])
            .args(["-c", "core.symlinks=true", "-c", "core.fileMode=true"])
            .args([
                "-c",
                "core.quotePath=false",
                "-c",
                "advice.addEmbeddedRepo=false",
            ])
            .current_dir(&self.store)
            .env_clear()
            .envs(self.env.iter().cloned())
            .env("LC_ALL", "C")
            .env("GIT_DIR", &self.store)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_ATTR_NOSYSTEM", "1");
        git
    }

    fn said(&self, git: &mut Command, input: Stdio) -> Result<Vec<u8>> {
        let said = bounded::output_from(git, input, WAIT, MOST)
            .context("git cannot be asked about the copy")?;
        if !said.status.success() {
            let why = String::from_utf8_lossy(&said.stderr);
            bail!("git cannot tell what is in the copy: {}", why.trim())
        }
        if said.stdout.len() >= MOST {
            bail!("the copy holds more than envai can go through")
        }
        Ok(said.stdout)
    }
}

/// A folder for one question to git, gone with it.
struct Scratch(PathBuf);

impl Scratch {
    fn in_dir(dir: &Path) -> Result<Self> {
        let own = temp_sibling(&dir.join("asked"));
        // Only in a store that is there: of a copy dropped meanwhile nothing
        // is made again.
        fs::DirBuilder::new()
            .mode(PRIVATE_DIR)
            .create(&own)
            .with_context(|| format!("cannot look at the copy in {}", dir.display()))?;
        Ok(Self(own))
    }

    /// `bytes` as what a program reads.
    fn holding(&self, bytes: &[u8]) -> Result<Stdio> {
        let file = self.0.join("listed");
        fs::write(&file, bytes)?;
        Ok(fs::File::open(&file)?.into())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn split(said: &[u8]) -> impl Iterator<Item = &[u8]> {
    said.split(|&b| b == 0).filter(|part| !part.is_empty())
}

fn path(said: &[u8]) -> PathBuf {
    PathBuf::from(OsStr::from_bytes(said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blobs_are_read_by_their_size_whatever_they_hold() {
        let blobs = Blobs::read(b"aa blob 5\nx\ny\n\n\nbb blob 0\n\ncc blob 1\nz\n").unwrap();
        let of = |name: &str| {
            let held = Held {
                kind: Kind::File,
                object: name.into(),
            };
            blobs.of(&held).map(<[u8]>::to_vec).ok()
        };
        assert_eq!(of("aa").unwrap(), b"x\ny\n\n");
        assert_eq!(of("bb").unwrap(), b"");
        assert_eq!(of("cc").unwrap(), b"z");
        assert_eq!(of("dd"), None);
        for odd in [&b"aa missing\n"[..], b"aa blob 9\nx\n", b"aa tree 1\nx\n"] {
            assert!(Blobs::read(odd).is_err());
        }
    }
}
