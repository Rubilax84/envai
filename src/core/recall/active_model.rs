//! Which model reorders recall's hits: the downloaded base model, or one
//! `--tune` made from this computer's sessions and kept because it found
//! more. The choice is `choice.json` in the models folder; a tuned model's
//! folder is named after its digest, and that name keys the vector cache, so
//! vectors one model made are never read for another.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::model::{self, MODEL_ID};
use crate::core::fsutil::write_atomic;

pub const CHOICE_FILE: &str = "choice.json";
pub const TUNED_PREFIX: &str = "tuned-";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Choice {
    current: String,
    previous: Option<String>,
}

/// The model recall loads: `id` is its folder's name under the models folder
/// and its vector cache's key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Active {
    pub id: String,
    pub dir: PathBuf,
}

/// The chosen model when its folder still holds one (the system may empty a
/// cache folder), else the base model when it is installed.
pub fn active(models_dir: &Path) -> Option<Active> {
    let chosen = read(models_dir)
        .map(|choice| choice.current)
        .filter(|id| model::holds_model(&models_dir.join(id)));
    let id = chosen.or_else(|| model::is_installed(models_dir).then(|| MODEL_ID.to_owned()))?;
    Some(Active {
        dir: models_dir.join(&id),
        id,
    })
}

/// Makes `id` the model recall loads; the one used until now is kept to
/// switch back to, and older tuned models are deleted.
pub fn switch_to(models_dir: &Path, id: &str) -> Result<()> {
    if !valid_id(id) || !model::holds_model(&models_dir.join(id)) {
        bail!("{id} is no model in {}", models_dir.display());
    }
    let previous = active(models_dir)
        .map(|found| found.id)
        .filter(|found| found != id);
    let choice = Choice {
        current: id.to_owned(),
        previous,
    };
    write(models_dir, &choice)?;
    prune(models_dir, &choice)
}

/// Switches back to the model used before the last switch, and keeps the one
/// switched from, so a second call undoes the first. The id now used.
pub fn revert(models_dir: &Path) -> Result<String> {
    let Some(choice) = read(models_dir) else {
        bail!("recall uses the model it downloaded; there is nothing to switch back to");
    };
    let Some(previous) = choice
        .previous
        .filter(|id| model::holds_model(&models_dir.join(id)))
    else {
        bail!("the model used before {} is gone", choice.current);
    };
    write(
        models_dir,
        &Choice {
            current: previous.clone(),
            previous: Some(choice.current),
        },
    )?;
    Ok(previous)
}

/// The base model's id or `tuned-<hex digest>`: nothing that could name a
/// folder outside the models folder, whatever `choice.json` says.
pub fn valid_id(id: &str) -> bool {
    id == MODEL_ID
        || id.strip_prefix(TUNED_PREFIX).is_some_and(|digest| {
            !digest.is_empty() && digest.bytes().all(|b| b.is_ascii_hexdigit())
        })
}

fn read(models_dir: &Path) -> Option<Choice> {
    let text = fs::read_to_string(models_dir.join(CHOICE_FILE)).ok()?;
    let choice: Choice = serde_json::from_str(&text).ok()?;
    let previous_ok = choice.previous.as_deref().is_none_or(valid_id);
    (valid_id(&choice.current) && previous_ok).then_some(choice)
}

fn write(models_dir: &Path, choice: &Choice) -> Result<()> {
    let text = serde_json::to_string_pretty(choice)?;
    write_atomic(&models_dir.join(CHOICE_FILE), text.as_bytes())
}

/// Each tuned model takes about 250 MB with its compiled copy: only the two
/// the choice names stay.
fn prune(models_dir: &Path, choice: &Choice) -> Result<()> {
    let entries = fs::read_dir(models_dir)
        .with_context(|| format!("cannot list {}", models_dir.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let named = name == choice.current || choice.previous.as_deref() == Some(name);
        if name.starts_with(TUNED_PREFIX) && valid_id(name) && !named {
            fs::remove_dir_all(entry.path())
                .with_context(|| format!("cannot delete {}", entry.path().display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::paths::Paths;
    use crate::core::recall::vectors::VectorCache;

    fn fake_model(models_dir: &Path, id: &str) {
        let dir = models_dir.join(id);
        fs::create_dir_all(dir.join("model.mlpackage")).unwrap();
        fs::write(dir.join("tokenizer.json"), "{}").unwrap();
    }

    #[test]
    fn nothing_installed_is_no_model_and_the_base_model_is_the_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(active(dir.path()), None);
        fake_model(dir.path(), MODEL_ID);
        let found = active(dir.path()).unwrap();
        assert_eq!(found.id, MODEL_ID);
        assert_eq!(found.dir, dir.path().join(MODEL_ID));
    }

    #[test]
    fn a_switch_changes_the_vector_cache_key_and_keeps_the_base_to_revert_to() {
        let dir = tempfile::tempdir().unwrap();
        fake_model(dir.path(), MODEL_ID);
        fake_model(dir.path(), "tuned-abc123");
        switch_to(dir.path(), "tuned-abc123").unwrap();
        let found = active(dir.path()).unwrap();
        assert_eq!(found.id, "tuned-abc123");

        let paths = Paths::new(dir.path(), Some(&dir.path().join("envai")));
        let profile = dir.path().join(".claude");
        let base = VectorCache::new(paths.clone(), MODEL_ID, 384).dir_for(&profile);
        let tuned = VectorCache::new(paths, &found.id, 384).dir_for(&profile);
        assert_ne!(
            base, tuned,
            "a new model must not read the old one's vectors"
        );

        assert_eq!(revert(dir.path()).unwrap(), MODEL_ID);
        assert_eq!(active(dir.path()).unwrap().id, MODEL_ID);
        assert_eq!(
            revert(dir.path()).unwrap(),
            "tuned-abc123",
            "a second revert undoes the first"
        );
    }

    #[test]
    fn revert_without_a_switch_or_with_the_previous_gone_refuses() {
        let dir = tempfile::tempdir().unwrap();
        fake_model(dir.path(), MODEL_ID);
        let err = revert(dir.path()).unwrap_err().to_string();
        assert!(err.contains("nothing to switch back to"), "{err}");

        fake_model(dir.path(), "tuned-01");
        switch_to(dir.path(), "tuned-01").unwrap();
        fs::remove_dir_all(dir.path().join(MODEL_ID)).unwrap();
        let err = revert(dir.path()).unwrap_err().to_string();
        assert!(err.contains("is gone"), "{err}");
        assert_eq!(
            active(dir.path()).unwrap().id,
            "tuned-01",
            "nothing changed"
        );
    }

    #[test]
    fn a_chosen_model_whose_folder_was_emptied_falls_back_to_the_base() {
        let dir = tempfile::tempdir().unwrap();
        fake_model(dir.path(), MODEL_ID);
        fake_model(dir.path(), "tuned-02");
        switch_to(dir.path(), "tuned-02").unwrap();
        fs::remove_dir_all(dir.path().join("tuned-02")).unwrap();
        assert_eq!(active(dir.path()).unwrap().id, MODEL_ID);
    }

    #[test]
    fn a_second_switch_deletes_tuned_models_the_choice_no_longer_names() {
        let dir = tempfile::tempdir().unwrap();
        fake_model(dir.path(), MODEL_ID);
        for id in ["tuned-0a", "tuned-0b"] {
            fake_model(dir.path(), id);
        }
        switch_to(dir.path(), "tuned-0a").unwrap();
        assert!(!dir.path().join("tuned-0b").exists());
        fake_model(dir.path(), "tuned-0c");
        switch_to(dir.path(), "tuned-0c").unwrap();
        assert!(
            dir.path().join("tuned-0a").exists(),
            "the previous one stays"
        );
        assert!(
            dir.path().join(MODEL_ID).exists(),
            "the base is never deleted"
        );
        assert_eq!(revert(dir.path()).unwrap(), "tuned-0a");
    }

    #[test]
    fn a_choice_naming_a_path_outside_the_models_folder_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let models = dir.path().join("models");
        fake_model(&models, MODEL_ID);
        fake_model(&dir.path().join("x"), "tuned-0d");
        let forged = r#"{"current": "../x/tuned-0d", "previous": null}"#;
        fs::write(models.join(CHOICE_FILE), forged).unwrap();
        assert_eq!(active(&models).unwrap().id, MODEL_ID);
        assert!(!valid_id("tuned-"), "a digest is not empty");
        assert!(!valid_id("tuned-0d/../.."));
        assert!(switch_to(&models, "../x/tuned-0d").is_err());
    }
}
