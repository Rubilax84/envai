//! Caches recall no longer reads and must not keep. Term bags, passage
//! vectors, waiting compaction summaries, the copies for walled sessions and
//! the pools kept after a compaction, made under an older `MASK_VERSION`, may
//! hold what that mask let through, so the first run under a newer one
//! deletes them; a tuned model's vectors go when the model itself is pruned. Nothing here follows a link:
//! one found where a cache folder should be is removed, never entered.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};

use super::active_model::TUNED_PREFIX;
use super::after_compaction::store::DIR_NAME as AFTER_COMPACTION_DIR;
use super::cache::is_outdated_file;
use super::cwd_book::RETIRED_BOOKS;
use super::earlier::DIR_NAME as EARLIER_DIR;
use super::handoff::DIR_NAME as HANDOFF_DIR;
use super::mask::MASK_VERSION;
use super::model;
use super::vectors::VECTORS_DIR;
use crate::core::fsutil::{private_dir, write_atomic};
use crate::core::paths::Paths;

/// In the recall cache folder: the mask version its caches were last swept for.
const SWEPT: &str = "mask-version";

/// Once per mask version: deletes what was made under an older one and the
/// retired folder books. Later calls read one small file. The mark is
/// written only once everything is gone, so a failed sweep is tried again.
/// Only older is ever deleted, and a mark is never lowered: an older envai
/// run after a newer one (a release beside a build of the next) sweeps
/// nothing, so the two do not delete each other's caches at every switch.
pub fn forget_older_masks(paths: &Paths) -> Result<()> {
    let cache_dir = paths.recall_cache_dir();
    let mark = cache_dir.join(SWEPT);
    if swept_version(&mark).is_some_and(|swept| swept >= MASK_VERSION) {
        return Ok(());
    }
    for item in children(&cache_dir)? {
        let name = item.file_name();
        if name.to_str().is_some_and(is_outdated_file) {
            remove(&item.path())?;
        }
    }
    remove(&cache_dir.join(HANDOFF_DIR))?;
    remove(&cache_dir.join(AFTER_COMPACTION_DIR))?;
    remove(&cache_dir.join(EARLIER_DIR))?;
    for book in RETIRED_BOOKS {
        remove(&cache_dir.join(book))?;
    }
    forget_vectors(paths, |_, mask| mask >= MASK_VERSION)?;
    private_dir(&cache_dir)?;
    write_atomic(&mark, MASK_VERSION.to_string().as_bytes())
}

/// The mask version `mark` says was swept for; none when it is missing or
/// holds no number.
fn swept_version(mark: &Path) -> Option<u32> {
    fs::read_to_string(mark).ok()?.trim().parse().ok()
}

/// Deletes, in every profile's folder, the passage vectors of tuned models
/// the models folder no longer holds.
pub fn forget_pruned_models(paths: &Paths, models_dir: &Path) -> Result<()> {
    forget_vectors(paths, |model_id, _| {
        !model_id.starts_with(TUNED_PREFIX) || model::holds_model(&models_dir.join(model_id))
    })
}

/// Each `<profile folder>/recall-vectors/<model id>-m<mask version>` that
/// `keep` refuses, and anything there not named so, is deleted.
fn forget_vectors(paths: &Paths, keep: impl Fn(&str, u32) -> bool) -> Result<()> {
    for profile in children(&paths.profiles_dir())? {
        if !profile.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let vectors = profile.path().join(VECTORS_DIR);
        for item in children(&vectors)? {
            let name = item.file_name();
            let named = name.to_str().and_then(|name| name.rsplit_once("-m"));
            let kept = named.is_some_and(|(model_id, mask)| {
                mask.parse().is_ok_and(|mask| keep(model_id, mask))
            });
            if !kept {
                remove(&item.path())?;
            }
        }
    }
    Ok(())
}

/// The entries of `dir`; none when it is missing or is a link.
fn children(dir: &Path) -> Result<Vec<fs::DirEntry>> {
    match fs::symlink_metadata(dir) {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Ok(found) if !found.is_dir() => return Ok(Vec::new()),
        found => found.with_context(|| format!("cannot read {}", dir.display()))?,
    };
    let entries = fs::read_dir(dir).with_context(|| format!("cannot list {}", dir.display()))?;
    Ok(entries.flatten().collect())
}

fn remove(path: &Path) -> Result<()> {
    let link_or_file = fs::symlink_metadata(path).is_ok_and(|found| !found.is_dir());
    let removed = match link_or_file {
        true => fs::remove_file(path),
        false => fs::remove_dir_all(path),
    };
    match removed {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        removed => removed.with_context(|| format!("cannot delete {}", path.display())),
    }
}

#[cfg(test)]
mod tests;
