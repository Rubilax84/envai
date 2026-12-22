//! Core ML embeddings (`multilingual-e5-small`) for `envai recall` on macOS.
//!
//! On non-macOS targets this crate builds empty so workspace checks and tests
//! succeed everywhere without Objective-C or Core ML dependencies.

#![cfg(target_os = "macos")]

mod ffi;
mod unigram;
mod vocab;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, anyhow, bail};
use tokenizers::{
    DecoderWrapper, NormalizerWrapper, PostProcessorWrapper, PreTokenizerWrapper, TokenizerImpl,
    TruncationParams,
};

use unigram::Unigram;

pub const DIMS: usize = 384;
/// Folder name under the models directory and key for the on-disk vector cache.
pub const ID: &str = "multilingual-e5-small-614241f-int8";

const MODEL_PACKAGE: &str = "model.mlpackage";
const TOKENIZER_FILE: &str = "tokenizer.json";
const MAX_CHARS: usize = 2000;
const SEQ_LEN: usize = 128;
/// XLM-R `<pad>` token id is 1 (not 0).
const PAD_TOKEN_ID: i32 = 1;
const QUERY_PREFIX: &str = "query: ";
const PASSAGE_PREFIX: &str = "passage: ";

/// The `tokenizers` crate's, but for the model, which envai keeps smaller.
type Tokenizer = TokenizerImpl<
    Unigram,
    NormalizerWrapper,
    PreTokenizerWrapper,
    PostProcessorWrapper,
    DecoderWrapper,
>;

pub struct Model {
    dir: PathBuf,
    /// Keeps Core ML to one prediction at a time and caches the lazy load.
    loaded: Mutex<Option<Loaded>>,
}

struct Loaded {
    tokenizer: Tokenizer,
    model: ffi::CoreMlModel,
}

impl Model {
    /// `dir` holds `model.mlpackage` and `tokenizer.json`; `None` if either is
    /// missing. Loads nothing.
    pub fn at(dir: &Path) -> Option<Model> {
        let has_model = dir.join(MODEL_PACKAGE).is_dir();
        let has_tokenizer = dir.join(TOKENIZER_FILE).is_file();
        (has_model && has_tokenizer).then(|| Model {
            dir: dir.to_path_buf(),
            loaded: Mutex::new(None),
        })
    }

    pub fn query(&self, text: &str) -> Result<Vec<f32>> {
        let cut = truncate_chars(text, MAX_CHARS);
        self.embed_raw(&format!("{QUERY_PREFIX}{cut}"))
    }

    pub fn passage(&self, text: &str) -> Result<Vec<f32>> {
        let cut = truncate_chars(text, MAX_CHARS);
        self.embed_raw(&format!("{PASSAGE_PREFIX}{cut}"))
    }

    /// A failed load is tried again on the next call, never cached.
    fn embed_raw(&self, text: &str) -> Result<Vec<f32>> {
        let mut guard = self
            .loaded
            .lock()
            .map_err(|_| anyhow!("an earlier embedding panicked"))?;
        let loaded = match guard.as_ref() {
            Some(loaded) => loaded,
            None => guard.insert(Loaded::open(&self.dir)?),
        };
        loaded.embed(text)
    }
}

impl Loaded {
    fn open(dir: &Path) -> Result<Loaded> {
        let tokenizer = open_tokenizer(&dir.join(TOKENIZER_FILE))?;
        let compiled = ffi::compiled(&dir.join(MODEL_PACKAGE))?;
        let model = ffi::CoreMlModel::load(&compiled)?;
        Ok(Loaded { tokenizer, model })
    }

    fn embed(&self, text: &str) -> Result<Vec<f32>> {
        let cut = truncate_chars(text, MAX_CHARS);
        let encoding = self
            .tokenizer
            .encode(cut, true)
            .map_err(|error| anyhow!("tokenizing: {error}"))?;
        let (input_ids, attention_mask) = pad_tokens(encoding.get_ids())?;
        let vector = self.model.predict(&input_ids, &attention_mask, DIMS)?;
        reject_non_finite(vector)
    }
}

fn open_tokenizer(path: &Path) -> Result<Tokenizer> {
    let loading = || format!("loading `{}`", path.display());
    let written = fs::read(path).with_context(loading)?;
    let mut tokenizer: Tokenizer = serde_json::from_slice(&written).with_context(loading)?;
    tokenizer
        .with_truncation(Some(TruncationParams {
            max_length: SEQ_LEN,
            ..TruncationParams::default()
        }))
        .map_err(|error| anyhow!("tokenizer truncation: {error}"))?;
    tokenizer.with_padding(None);
    Ok(tokenizer)
}

fn truncate_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

fn pad_tokens(ids: &[u32]) -> Result<([i32; SEQ_LEN], [i32; SEQ_LEN])> {
    let mut input_ids = [PAD_TOKEN_ID; SEQ_LEN];
    let mut attention_mask = [0i32; SEQ_LEN];
    for (i, &id) in ids.iter().take(SEQ_LEN).enumerate() {
        input_ids[i] = i32::try_from(id).map_err(|_| anyhow!("token id {id} overflows i32"))?;
        attention_mask[i] = 1;
    }
    Ok((input_ids, attention_mask))
}

fn reject_non_finite(vector: Vec<f32>) -> Result<Vec<f32>> {
    if vector.iter().any(|v| !v.is_finite()) {
        bail!("the model returned a non-finite embedding value");
    }
    Ok(vector)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[test]
    fn truncate_chars_respects_utf8_boundaries() {
        assert_eq!(truncate_chars("", 5), "");
        assert_eq!(truncate_chars("abc", 0), "");
        assert_eq!(truncate_chars("abc", 3), "abc");
        assert_eq!(truncate_chars("abc", 5), "abc");
        assert_eq!(truncate_chars("abcdef", 3), "abc");
        assert_eq!(truncate_chars("Порог автосжатия", 5), "Порог");
        assert_eq!(truncate_chars("a🦀b🦀c", 2), "a🦀");
    }

    #[test]
    fn pad_tokens_pads_with_xlmr_pad_id_and_builds_attention_mask() {
        let (ids, mask) = pad_tokens(&[]).unwrap();
        assert_eq!(ids, [PAD_TOKEN_ID; SEQ_LEN]);
        assert_eq!(mask, [0; SEQ_LEN]);

        let (ids, mask) = pad_tokens(&[0, 41, 1294, 2]).unwrap();
        assert_eq!(&ids[..4], &[0, 41, 1294, 2]);
        assert!(ids[4..].iter().all(|&id| id == PAD_TOKEN_ID));
        assert_eq!(&mask[..4], &[1, 1, 1, 1]);
        assert!(mask[4..].iter().all(|&m| m == 0));

        let full: Vec<u32> = (0..SEQ_LEN as u32).collect();
        let (ids, mask) = pad_tokens(&full).unwrap();
        assert_eq!(ids[SEQ_LEN - 1], (SEQ_LEN - 1) as i32);
        assert!(mask.iter().all(|&m| m == 1));

        let over: Vec<u32> = (10..(SEQ_LEN as u32 + 20)).collect();
        let (ids, mask) = pad_tokens(&over).unwrap();
        assert_eq!(ids[0], 10);
        assert_eq!(ids[SEQ_LEN - 1], 10 + (SEQ_LEN as i32) - 1);
        assert!(mask.iter().all(|&m| m == 1));

        assert!(pad_tokens(&[u32::MAX]).is_err());
    }

    #[test]
    fn reject_non_finite_accepts_finite_and_refuses_nan_or_inf() {
        assert_eq!(reject_non_finite(vec![0.1, -0.2]).unwrap(), vec![0.1, -0.2]);
        assert!(reject_non_finite(vec![0.1, f32::NAN]).is_err());
        assert!(reject_non_finite(vec![f32::INFINITY]).is_err());
    }

    #[test]
    fn model_at_requires_package_dir_and_tokenizer_file() {
        let dir = tempfile::tempdir().unwrap();
        assert!(Model::at(dir.path()).is_none());

        fs::create_dir(dir.path().join(MODEL_PACKAGE)).unwrap();
        assert!(Model::at(dir.path()).is_none());

        fs::write(dir.path().join(TOKENIZER_FILE), "{}").unwrap();
        assert!(Model::at(dir.path()).is_some());

        // Package as a file instead of a directory must not match.
        let bad = tempfile::tempdir().unwrap();
        fs::write(bad.path().join(MODEL_PACKAGE), "not a dir").unwrap();
        fs::write(bad.path().join(TOKENIZER_FILE), "{}").unwrap();
        assert!(Model::at(bad.path()).is_none());
    }

    #[derive(Deserialize)]
    struct Golden {
        text: String,
        ids: Vec<u32>,
        vector: Vec<f32>,
    }

    fn cosine(a: &[f32], b: &[f32]) -> f32 {
        let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let na: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
        let nb: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
        dot / (na * nb)
    }

    #[test]
    fn matches_golden_pytorch_tokens_and_vectors_when_model_is_present() {
        let Some(model_dir) = std::env::var_os("ENVAI_EMBED_TEST_MODEL") else {
            eprintln!("skipping golden test: ENVAI_EMBED_TEST_MODEL is unset");
            return;
        };
        let model_dir = PathBuf::from(model_dir);
        let golden_path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/recall-model/golden.json");
        let golden: Vec<Golden> =
            serde_json::from_str(&fs::read_to_string(&golden_path).unwrap()).unwrap();
        assert_eq!(golden.len(), 3);

        let tokenizer = open_tokenizer(&model_dir.join(TOKENIZER_FILE)).unwrap();
        let model = Model::at(&model_dir).expect("ENVAI_EMBED_TEST_MODEL must hold model files");

        for entry in &golden {
            let enc = tokenizer.encode(entry.text.as_str(), true).unwrap();
            assert_eq!(
                enc.get_ids(),
                entry.ids.as_slice(),
                "ids for {}",
                entry.text
            );

            let raw = model.embed_raw(&entry.text).unwrap();
            assert_eq!(raw.len(), DIMS);
            let cos = cosine(&raw, &entry.vector);
            assert!(cos >= 0.999, "raw cosine {cos} < 0.999 for {}", entry.text);

            let prefixed = if let Some(q) = entry.text.strip_prefix(QUERY_PREFIX) {
                model.query(q).unwrap()
            } else if let Some(p) = entry.text.strip_prefix(PASSAGE_PREFIX) {
                model.passage(p).unwrap()
            } else {
                panic!("unexpected golden prefix: {}", entry.text);
            };
            let cos_prefixed = cosine(&prefixed, &entry.vector);
            assert!(
                cos_prefixed >= 0.999,
                "prefixed cosine {cos_prefixed} < 0.999 for {}",
                entry.text
            );
        }
    }
}
