//! What a danger was found in (its unit, see `unit`), moved where no agent
//! reads it: renamed into envai's own folder with a note of where it was,
//! its files' SHA-256 and what was found, and put back on a person's word.
//! Nothing is copied: what cannot be renamed stays where it is.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::sweep::is_judges;
use super::{lock, untold};
use crate::core::fsutil::{private_dir, write_atomic};
use crate::core::plain_file;
use crate::core::scan::{
    self, Finding, Gave, Trusted, hash_now, path_key, path_of, sha256_of_file, store,
};
use crate::core::staged::move_exclusive;
use crate::core::{local_time, utc};

mod earlier;

pub use earlier::Earlier;

/// The quarantine, in the scan's folder.
const DIR: &str = "quarantine";
/// What was moved, in its own folder there.
const ITEM: &str = "item";
const MANIFEST: &str = "manifest.json";
/// The most characters of a name kept in an id.
const SLUG: usize = 24;
/// The largest file read again as it is put back: no larger one is a file of
/// servers or an archive that is looked into.
const READ_AGAIN: u64 = 8 * 1024 * 1024;
/// How long a person's restore or forget waits for a run to end.
pub const LOCK_WAIT: Duration = Duration::from_secs(15);

/// A finding, as kept with what was moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Noted {
    pub file: PathBuf,
    pub line: usize,
    pub rule: String,
    pub excerpt: String,
}

impl From<&Finding> for Noted {
    fn from(found: &Finding) -> Self {
        Self {
            file: found.file.clone(),
            line: found.line,
            rule: found.rule.id.into(),
            excerpt: found.excerpt.clone(),
        }
    }
}

/// The note kept with what was moved: where it was, when, its files,
/// what was found in it (each with its rule), and whose profile it was
/// found in by which envai, and how often it was moved before. A note an
/// older envai wrote has none of the last three.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub original: PathBuf,
    pub time: String,
    /// Each file's SHA-256, by its path in what was moved ("" for a file).
    pub files: BTreeMap<String, String>,
    pub findings: Vec<Noted>,
    /// The profile the watch read it in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<PathBuf>,
    /// The version of the envai that moved it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub envai: Option<String>,
    /// How many times the same files were moved from the same place before.
    #[serde(default, skip_serializing_if = "is_none")]
    pub repeats: usize,
}

fn is_none(repeats: &usize) -> bool {
    *repeats == 0
}

impl Manifest {
    /// The danger a person is told of first: one a rule found, which moved
    /// it, before one of the judge.
    pub fn first(&self) -> Option<&Noted> {
        let mut found = self.findings.iter();
        let ruled = found.clone().find(|noted| !is_judges(noted));
        ruled.or_else(|| found.next())
    }

    /// The file of `noted` by its path in what was moved, or the name it had
    /// where that is one file; none of one outside it, as a link leads to.
    /// Told by the note alone: what was moved is no longer there to ask.
    pub fn inside(&self, noted: &Noted) -> Option<PathBuf> {
        let named = noted.file.strip_prefix(&self.original).ok();
        let within = named.map(Path::to_path_buf).or_else(|| {
            // Found by its real path, which the place's name can differ from.
            let mut below = noted.file.components();
            std::iter::from_fn(|| {
                below.next()?;
                Some(below.as_path())
            })
            .find(|below| self.files.contains_key(path_key(below).as_ref()))
            .map(Path::to_path_buf)
        })?;
        match within.as_os_str().is_empty() {
            true => self.original.file_name().map(PathBuf::from),
            false => Some(within),
        }
    }

    /// Each file it was moved with, by its path inside.
    pub fn file_names(&self) -> impl Iterator<Item = String> {
        self.files.keys().map(|name| self.named(name))
    }

    /// What `files` calls `name`, as a person reads it: the name it had where
    /// it is one file.
    fn named(&self, name: &str) -> String {
        let read = match name.is_empty() {
            true => self.original.file_name().map(PathBuf::from),
            false => path_of(name),
        };
        let read = read.unwrap_or_else(|| PathBuf::from(name));
        read.to_string_lossy().into()
    }

    /// Tells this note from any other, one of the same thing too.
    pub fn digest(&self) -> String {
        // It was read from JSON or is written as it: it can be.
        scan::sha256(&serde_json::to_vec(self).unwrap_or_default())
    }

    /// When it was moved, on the person's clock; as written where that
    /// cannot be read.
    pub fn moved_at(&self) -> String {
        let at = utc::parse(&format!("{}Z", self.time));
        at.map_or_else(|| self.time.clone(), local_time::shown)
    }
}

fn root(config_dir: &Path) -> PathBuf {
    store::file(config_dir, DIR)
}

/// `unit`, found in `profile`, moved into the quarantine for `findings`;
/// its id and its note, which says how often the same was moved before by
/// what was there `earlier`. The note is written first, so nothing is ever
/// there without one; nothing is moved, and no note is left, where it cannot
/// be renamed there.
pub fn put(
    config_dir: &Path,
    unit: &Path,
    findings: &[Noted],
    profile: &Path,
    earlier: &Earlier,
    now: SystemTime,
) -> Result<(String, Manifest)> {
    let id = new_id(config_dir, unit, now);
    let dir = root(config_dir).join(&id);
    private_dir(&dir)?;
    let Inside { files, unread } = look_into(unit);
    let repeats = match unread.is_empty() {
        true => earlier.times(unit, &files),
        // What cannot be read may be what differs.
        false => 0,
    };
    let manifest = Manifest {
        original: unit.into(),
        time: utc::written(now),
        files,
        findings: findings.to_vec(),
        profile: Some(profile.into()),
        envai: Some(env!("CARGO_PKG_VERSION").into()),
        repeats,
    };
    let written = serde_json::to_vec_pretty(&manifest).map_err(anyhow::Error::from);
    let moved = written
        .and_then(|bytes| write_atomic(&dir.join(MANIFEST), &bytes))
        .and_then(|()| {
            let renamed = move_exclusive(unit, &dir.join(ITEM));
            renamed.with_context(|| format!("cannot move {}", unit.display()))
        });
    if let Err(error) = moved {
        let _ = fs::remove_file(dir.join(MANIFEST));
        let _ = fs::remove_dir(&dir);
        return Err(error);
    }
    Ok((id, manifest))
}

/// What is in the quarantine, by id, oldest first.
pub fn list(config_dir: &Path) -> Vec<(String, Manifest)> {
    let Ok(entries) = fs::read_dir(root(config_dir)) else {
        return Vec::new();
    };
    let ids = entries
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok());
    let mut found: Vec<_> = ids
        .filter_map(|id| Some((id.clone(), load(config_dir, &id).ok()?)))
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

pub fn load(config_dir: &Path, id: &str) -> Result<Manifest> {
    let plain = !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if !plain {
        bail!(
            "no such id in the quarantine: {}",
            crate::core::scan::escaped(id)
        )
    }
    let text = fs::read(root(config_dir).join(id).join(MANIFEST))
        .with_context(|| format!("no such id in the quarantine: {id}"))?;
    Ok(serde_json::from_slice(&text)?)
}

/// What was moved under `id`, where it is now.
pub fn item(config_dir: &Path, id: &str) -> Result<PathBuf> {
    load(config_dir, id)?;
    Ok(root(config_dir).join(id).join(ITEM))
}

/// What was moved under `id` deleted for good, with its note. A link in it
/// is deleted as a link: what it points to stays.
pub fn forget(config_dir: &Path, id: &str) -> Result<()> {
    let _held = lock::wait(config_dir, LOCK_WAIT)?;
    load(config_dir, id)?;
    let dir = root(config_dir).join(id);
    fs::remove_dir_all(&dir).with_context(|| format!("cannot delete {}", dir.display()))?;
    // Where that cannot be written, a start tells of it once more.
    let _ = untold::left(config_dir, id);
    Ok(())
}

/// The files whose bytes are not those noted when moved: changed, gone or
/// new, and whatever cannot be read, which may be any of these. By their
/// path in what was moved, or the name it had where it is one file.
pub fn changed(config_dir: &Path, id: &str, manifest: &Manifest) -> Vec<String> {
    differing(&root(config_dir).join(id).join(ITEM), manifest)
}

fn differing(item: &Path, manifest: &Manifest) -> Vec<String> {
    let now = look_into(item);
    let differ = |name: &&String| now.files.get(*name) != manifest.files.get(*name);
    let known = now.files.keys().chain(manifest.files.keys());
    let names: BTreeSet<&String> = known.filter(differ).chain(&now.unread).collect();
    names.into_iter().map(|name| manifest.named(name)).collect()
}

/// What of it is no file of its own, a link above all: where it leads is not
/// looked into, noted or trusted. By the names `changed` gives.
pub fn links(config_dir: &Path, id: &str, manifest: &Manifest) -> Vec<String> {
    let item = root(config_dir).join(id).join(ITEM);
    let mut found = BTreeSet::new();
    let mut ahead = vec![item.clone()];
    while let Some(path) = ahead.pop() {
        let Ok(kind) = fs::symlink_metadata(&path) else {
            continue;
        };
        if kind.is_dir() {
            let entries = fs::read_dir(&path).into_iter().flatten().flatten();
            ahead.extend(entries.map(|entry| entry.path()));
        } else if !kind.is_file() {
            let name = path_key(path.strip_prefix(&item).unwrap_or(&path)).into_owned();
            found.insert(manifest.named(&name));
        }
    }
    found.into_iter().collect()
}

/// What was put back, and what was found in it that is not trusted all the
/// same: a file changed since it was moved, one through a link, or one whose
/// bytes cannot be read. The next run moves it again for a danger there.
#[derive(Debug, PartialEq, Eq)]
pub struct Back {
    pub original: PathBuf,
    pub untrusted: Vec<PathBuf>,
}

/// Whether something is where `original` was, a link that leads nowhere too:
/// nothing is put back over it.
pub fn is_taken(original: &Path) -> bool {
    fs::symlink_metadata(original).is_ok()
}

/// Put back where it was, refused where something is there now, or where the
/// note is not the one `shown` to the person who said yes; each of
/// its files trusted as it was when moved, which is what the person was
/// shown and said yes to: a file changed since is not trusted, and nothing
/// through a link, in it or out of it, is. The trust is kept before it is
/// moved back, so the check before a start never sees it untrusted, and
/// taken back where it cannot be moved. A run holds the lock from its first
/// look to its last move, so none is under way meanwhile.
pub fn restore(config_dir: &Path, id: &str, shown: &Manifest) -> Result<Back> {
    put_back(config_dir, id, shown, |_| Ok(()))
}

/// The same, and refused where a file is not as it was moved or cannot be
/// read: for a yes given where nobody could be asked of that once more.
pub fn restore_unchanged(config_dir: &Path, id: &str, shown: &Manifest) -> Result<Back> {
    put_back(config_dir, id, shown, |item| {
        match differing(item, shown).as_slice() {
            [] => Ok(()),
            [first, more @ ..] => bail!(
                "nothing was moved back, as its files are not as they were moved: {}{}",
                scan::escaped(first),
                match more.len() {
                    0 => String::new(),
                    more => format!(" and {more} more"),
                }
            ),
        }
    })
}

/// `allows` is asked of what is there once no run can change it.
fn put_back(
    config_dir: &Path,
    id: &str,
    shown: &Manifest,
    allows: impl FnOnce(&Path) -> Result<()>,
) -> Result<Back> {
    let _held = lock::wait(config_dir, LOCK_WAIT)?;
    let manifest = load(config_dir, id)?;
    if manifest != *shown {
        bail!("its note is not as it was shown: nothing was moved back. Look at it again")
    }
    let original = &manifest.original;
    if is_taken(original) {
        bail!(
            "{} is there again: nothing was moved back",
            original.display()
        )
    }
    let (Some(parent), Some(name)) = (original.parent(), original.file_name()) else {
        bail!("{} cannot be moved back to", original.display())
    };
    let item = root(config_dir).join(id).join(ITEM);
    allows(&item)?;
    fs::create_dir_all(parent)?;
    let back = parent.canonicalize()?.join(name);
    let files = approved(&item, &back, &manifest.files);
    // Asked of once they are back, by the names their plugin is known by
    // there: what its marketplace gives as a person puts it back is known.
    let gave = || Gave::now(files.iter().map(|(file, _)| file.as_path()));
    Trusted::trust_for(config_dir, &files, gave, || {
        move_exclusive(&item, original)
            .with_context(|| format!("cannot move back to {}", original.display()))
    })?;
    let dir = root(config_dir).join(id);
    fs::remove_file(dir.join(MANIFEST))
        .and_then(|()| fs::remove_dir(&dir))
        .with_context(|| format!("it is back, but {} is still there", dir.display()))?;
    // Where that cannot be written, a start tells of it once more.
    let _ = untold::left(config_dir, id);
    Ok(Back {
        untrusted: untrusted(config_dir, &manifest.findings),
        original: manifest.original,
    })
}

/// The files something was `found` in that are not trusted as they are now.
fn untrusted(config_dir: &Path, found: &[Noted]) -> Vec<PathBuf> {
    let trusted = Trusted::load(config_dir);
    let files: BTreeSet<&PathBuf> = found.iter().map(|noted| &noted.file).collect();
    let is_not = |file: &&PathBuf| !trusted.trusts(file, hash_now(file).as_deref());
    files.into_iter().filter(is_not).cloned().collect()
}

/// Each file noted in `item` by its path once it is back at `back`, with
/// the SHA-256 noted: only a plain file reached from `item` by no link and
/// no step outside it. One a start hashes in another way, a file of servers
/// by what it starts and what is packed in an archive by a name of its own,
/// is kept as a start hashes it.
fn approved(item: &Path, back: &Path, noted: &BTreeMap<String, String>) -> Vec<(PathBuf, String)> {
    let mut kept = Vec::new();
    for (name, sha) in noted {
        let Some(inside) = path_of(name) else {
            continue;
        };
        let file = match name.is_empty() {
            true => back.to_path_buf(),
            false => back.join(&inside),
        };
        if !reached_plainly(item, &inside) {
            continue;
        }
        let held = match name.is_empty() {
            true => item.to_path_buf(),
            false => item.join(&inside),
        };
        kept.extend(as_a_start_does(&held, &file, sha));
    }
    kept
}

/// `held`, back at `back`, by each name and hash a start asks for it with.
/// It is read once, so what is trusted is what was noted as `sha256`: one
/// changed since is kept by that hash alone, which it does not have.
fn as_a_start_does(held: &Path, back: &Path, sha256: &str) -> Vec<(PathBuf, String)> {
    let bytes = plain_file::bytes_up_to(held, READ_AGAIN).ok();
    match bytes.filter(|bytes| scan::sha256(bytes) == sha256) {
        Some(bytes) => scan::asked_as(back, &bytes),
        None => vec![(back.to_path_buf(), sha256.to_owned())],
    }
}

/// Whether `name` in `item` is a plain file, each folder on the way a
/// folder and none a link.
fn reached_plainly(item: &Path, name: &Path) -> bool {
    let mut at = item.to_path_buf();
    let mut found = fs::symlink_metadata(&at);
    for step in name.components() {
        let Component::Normal(step) = step else {
            return false;
        };
        if !found.is_ok_and(|kind| kind.is_dir()) {
            return false;
        }
        at.push(step);
        found = fs::symlink_metadata(&at);
    }
    found.is_ok_and(|kind| kind.is_file())
}

/// What is in a folder, or the one file it is, each by its path inside as
/// `path_key` writes it: two names never read as one.
#[derive(Default)]
struct Inside {
    /// The SHA-256 of each plain file.
    files: BTreeMap<String, String>,
    /// What is there and cannot be read, a folder or a file.
    unread: BTreeSet<String>,
}

/// However deep, never through a link: a link is no file of its own, so
/// nothing is gone through twice.
fn look_into(root: &Path) -> Inside {
    let mut inside = Inside::default();
    let mut ahead = vec![root.to_path_buf()];
    while let Some(path) = ahead.pop() {
        let name = path_key(path.strip_prefix(root).unwrap_or(&path)).into_owned();
        match look_at(&path) {
            Ok(Found::Folder(entries)) => ahead.extend(entries),
            Ok(Found::File(sha)) => drop(inside.files.insert(name, sha)),
            Ok(Found::Other) => {}
            Err(_) => drop(inside.unread.insert(name)),
        }
    }
    inside
}

enum Found {
    Folder(Vec<PathBuf>),
    File(String),
    /// A link, a socket and the like.
    Other,
}

fn look_at(path: &Path) -> Result<Found> {
    let kind = fs::symlink_metadata(path)?;
    if kind.is_dir() {
        let entries = fs::read_dir(path)?.map(|entry| Ok(entry?.path()));
        return Ok(Found::Folder(entries.collect::<Result<_>>()?));
    }
    match kind.is_file() {
        true => Ok(Found::File(sha256_of_file(path)?)),
        false => Ok(Found::Other),
    }
}

/// When, and what: `20261217-114233-name`, made unique.
fn new_id(config_dir: &Path, unit: &Path, now: SystemTime) -> String {
    let digits: String = utc::written(now)
        .chars()
        .filter(char::is_ascii_digit)
        .collect();
    let name = unit
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let slug: String = slug
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let slug: String = slug.chars().take(SLUG).collect();
    let id = format!(
        "{}-{}-{}",
        &digits[..8],
        &digits[8..],
        slug.trim_end_matches('-')
    );
    let id = id.trim_end_matches('-').to_owned();
    let mut unique = id.clone();
    let mut n = 2;
    while root(config_dir).join(&unique).exists() {
        unique = format!("{id}-{n}");
        n += 1;
    }
    unique
}

#[cfg(test)]
mod tests;
