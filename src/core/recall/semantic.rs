//! Semantic reranker for `envai recall`: the model `active_model` picks,
//! run on Core ML (macOS), through the platform-independent rerank (`engine`)
//! and its vector cache reads (`lookup`).

#[cfg(any(target_os = "macos", test))]
mod engine;
#[cfg(test)]
mod fixtures;
#[cfg(any(target_os = "macos", test))]
mod lookup;

#[cfg(target_os = "macos")]
use std::path::Path;

#[cfg(target_os = "macos")]
use anyhow::Result;

#[cfg(target_os = "macos")]
use super::active_model;
#[cfg(target_os = "macos")]
use super::search::{Passage, Reranker, Texts};
#[cfg(target_os = "macos")]
use super::vectors::VectorCache;
#[cfg(target_os = "macos")]
use crate::core::paths::Paths;
#[cfg(target_os = "macos")]
use engine::Engine;

/// Text in, an L2-normalised vector out: the model, or a test's stand-in.
#[cfg(any(target_os = "macos", test))]
pub(crate) trait Embed {
    fn query(&self, text: &str) -> anyhow::Result<Vec<f32>>;
    fn passage(&self, text: &str) -> anyhow::Result<Vec<f32>>;
}

#[cfg(target_os = "macos")]
impl Embed for envai_embed::Model {
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        envai_embed::Model::query(self, text)
    }

    fn passage(&self, text: &str) -> Result<Vec<f32>> {
        envai_embed::Model::passage(self, text)
    }
}

#[cfg(target_os = "macos")]
pub struct Semantic {
    inner: Engine<envai_embed::Model>,
}

#[cfg(target_os = "macos")]
impl Semantic {
    /// The model `active_model` picks, its vectors kept under its own id;
    /// `None` when there is none. Loads nothing yet.
    pub fn open(models_dir: &Path, paths: &Paths) -> Option<Self> {
        let active = active_model::active(models_dir)?;
        let model = envai_embed::Model::at(&active.dir)?;
        let vectors = VectorCache::new(paths.clone(), &active.id, envai_embed::DIMS);
        Some(Self {
            inner: Engine { model, vectors },
        })
    }
}

#[cfg(target_os = "macos")]
impl Reranker for Semantic {
    fn similarities(
        &self,
        query: &str,
        passages: &[Passage<'_>],
        texts: &mut dyn Texts,
    ) -> Result<Vec<f32>> {
        self.inner.similarities(query, passages, texts)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn open_returns_none_when_model_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        assert!(Semantic::open(&dir.path().join("models"), &paths).is_none());
    }

    #[test]
    fn open_keys_the_vector_cache_by_the_chosen_model() {
        use crate::core::recall::{active_model, mask, model::MODEL_ID};
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        let models = dir.path().join("models");
        for id in [MODEL_ID, "tuned-0f"] {
            std::fs::create_dir_all(models.join(id).join("model.mlpackage")).unwrap();
            std::fs::write(models.join(id).join("tokenizer.json"), "{}").unwrap();
        }
        let profile = dir.path().join("home/.claude");
        let cache_dir = |semantic: Semantic| semantic.inner.vectors.dir_for(&profile);
        let base = cache_dir(Semantic::open(&models, &paths).unwrap());
        assert!(
            base.ends_with(format!("{MODEL_ID}-m{}", mask::MASK_VERSION)),
            "{}",
            base.display()
        );
        active_model::switch_to(&models, "tuned-0f").unwrap();
        let tuned = cache_dir(Semantic::open(&models, &paths).unwrap());
        assert!(
            tuned.ends_with(format!("tuned-0f-m{}", mask::MASK_VERSION)),
            "{}",
            tuned.display()
        );
    }
}
