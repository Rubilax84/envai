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

use super::lock;
use crate::core::fsutil::{private_dir, write_atomic};
use crate::core::scan::{Finding, Trusted, path_key, path_of, sha256_of_file, store};
use crate::core::staged::move_exclusive;
use crate::core::{local_time, utc};

/// The quarantine, in the scan's folder.
const DIR: &str = "quarantine";
/// What was moved, in its own folder there.
const ITEM: &str = "item";
const MANIFEST: &str = "manifest.json";
/// The most characters of a name kept in an id.
const SLUG: usize = 24;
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
/// found in by which envai. A note an older envai wrote has neither.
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
}

impl Manifest {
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
/// its id. Its note is written first, so nothing is ever there without
/// one; nothing is moved, and no note is left, where it cannot be renamed
/// there.
pub fn put(
    config_dir: &Path,
    unit: &Path,
    findings: &[Noted],
    profile: &Path,
    now: SystemTime,
) -> Result<String> {
    let id = new_id(config_dir, unit, now);
    let dir = root(config_dir).join(&id);
    private_dir(&dir)?;
    let manifest = Manifest {
        original: unit.into(),
        time: utc::written(now),
        files: look_into(unit).files,
        findings: findings.to_vec(),
        profile: Some(profile.into()),
        envai: Some(env!("CARGO_PKG_VERSION").into()),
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
    Ok(id)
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
    fs::remove_dir_all(&dir).with_context(|| format!("cannot delete {}", dir.display()))
}

/// The files whose bytes are not those noted when moved: changed, gone or
/// new, and whatever cannot be read, which may be any of these. By their
/// path in what was moved, or the name it had where it is one file.
pub fn changed(config_dir: &Path, id: &str, manifest: &Manifest) -> Vec<String> {
    let now = look_into(&root(config_dir).join(id).join(ITEM));
    let differ = |name: &&String| now.files.get(*name) != manifest.files.get(*name);
    let known = now.files.keys().chain(manifest.files.keys());
    let names: BTreeSet<&String> = known.filter(differ).chain(&now.unread).collect();
    let shown = |name: &String| match name.is_empty() {
        true => manifest.original.file_name().map(PathBuf::from),
        false => path_of(name),
    };
    let shown = |name| shown(name).unwrap_or_else(|| PathBuf::from(name));
    let names = names.into_iter().map(shown);
    names.map(|name| name.to_string_lossy().into()).collect()
}

/// Put back where it was, refused where something is there now; each of
/// its files trusted as it was when moved, which is what the person was
/// shown and said yes to: a file changed since is not trusted, and nothing
/// through a link, in it or out of it, is. The trust is kept before it is
/// moved back, so the check before a start never sees it untrusted, and
/// taken back where it cannot be moved. Where it was.
pub fn restore(config_dir: &Path, id: &str) -> Result<PathBuf> {
    let _held = lock::wait(config_dir, LOCK_WAIT)?;
    let manifest = load(config_dir, id)?;
    let original = &manifest.original;
    if fs::symlink_metadata(original).is_ok() {
        bail!(
            "{} is there again: nothing was moved back",
            original.display()
        )
    }
    let (Some(parent), Some(name)) = (original.parent(), original.file_name()) else {
        bail!("{} cannot be moved back to", original.display())
    };
    fs::create_dir_all(parent)?;
    let item = root(config_dir).join(id).join(ITEM);
    let back = parent.canonicalize()?.join(name);
    let files = approved(&item, &back, &manifest.files);
    Trusted::trust_for(config_dir, &files, || {
        move_exclusive(&item, original)
            .with_context(|| format!("cannot move back to {}", original.display()))
    })?;
    let dir = root(config_dir).join(id);
    fs::remove_file(dir.join(MANIFEST))?;
    fs::remove_dir(&dir)?;
    Ok(original.clone())
}

/// Each file noted in `item` by its path once it is back at `back`, with
/// the SHA-256 noted: only a plain file reached from `item` by no link and
/// no step outside it.
fn approved(item: &Path, back: &Path, noted: &BTreeMap<String, String>) -> Vec<(PathBuf, String)> {
    let kept = noted.iter().filter_map(|(name, sha)| {
        let inside = path_of(name)?;
        let file = match name.is_empty() {
            true => back.to_path_buf(),
            false => back.join(&inside),
        };
        reached_plainly(item, &inside).then(|| (file, sha.clone()))
    });
    kept.collect()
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
