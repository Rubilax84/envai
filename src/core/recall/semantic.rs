//! Semantic reranker for `envai recall` (Core ML on macOS; platform-independent
//! masking and vector caching).

#[cfg(any(target_os = "macos", test))]
use std::collections::HashMap;
#[cfg(any(target_os = "macos", test))]
use std::path::Path;

#[cfg(any(target_os = "macos", test))]
use anyhow::Result;

#[cfg(any(target_os = "macos", test))]
use super::mask;
#[cfg(target_os = "macos")]
use super::model;
#[cfg(any(target_os = "macos", test))]
use super::search::{Passage, Reranker, Texts};
#[cfg(any(target_os = "macos", test))]
use super::vectors::{TranscriptVectors, VectorCache};
#[cfg(any(target_os = "macos", test))]
use crate::core::paths::Paths;

#[cfg(any(target_os = "macos", test))]
trait Embed {
    fn query(&self, text: &str) -> Result<Vec<f32>>;
    fn passage(&self, text: &str) -> Result<Vec<f32>>;
}

#[cfg(any(target_os = "macos", test))]
struct Engine<E> {
    model: E,
    vectors: VectorCache,
}

#[cfg(any(target_os = "macos", test))]
impl<E: Embed> Reranker for Engine<E> {
    fn similarities(
        &self,
        query: &str,
        passages: &[Passage<'_>],
        texts: &mut dyn Texts,
    ) -> Result<Vec<f32>> {
        if passages.is_empty() {
            return Ok(Vec::new());
        }
        let masked_query = mask::mask(query);
        let query_vec = self.model.query(&masked_query)?;

        // Load each transcript's vector file at most once per search and write
        // back only those that gained new embeddings.
        let mut loaded: HashMap<(&Path, &Path), (TranscriptVectors, bool)> = HashMap::new();
        let mut scores: Vec<Option<f32>> = Vec::with_capacity(passages.len());
        let mut misses: Vec<usize> = Vec::new();

        for (idx, passage) in passages.iter().enumerate() {
            let (table, _) = loaded
                .entry((passage.profile, passage.transcript))
                .or_insert_with(|| {
                    (
                        self.vectors.load(passage.profile, passage.transcript),
                        false,
                    )
                });
            if let Some(cached) = table.get(passage.number, passage.length, passage.time) {
                scores.push(Some(dot(&query_vec, cached)));
            } else {
                scores.push(None);
                misses.push(idx);
            }
        }

        if !misses.is_empty() {
            let fetched = texts.texts(&misses);
            for (&idx, maybe_text) in misses.iter().zip(fetched) {
                let Some(raw_text) = maybe_text else {
                    continue;
                };
                let masked_text = mask::mask(&raw_text);
                let vec = self.model.passage(&masked_text)?;
                let score = dot(&query_vec, &vec);
                let passage = &passages[idx];
                if let Some((table, dirty)) = loaded.get_mut(&(passage.profile, passage.transcript))
                {
                    table.insert(passage.number, passage.length, passage.time, vec);
                    *dirty = true;
                }
                scores[idx] = Some(score);
            }
        }

        for ((profile, transcript), (table, dirty)) in loaded {
            if dirty {
                self.vectors.save(profile, transcript, &table);
            }
        }

        let fallback = scores
            .iter()
            .filter_map(|&s| s.filter(|v| v.is_finite()))
            .reduce(f32::min)
            .unwrap_or(0.0);
        Ok(scores.into_iter().map(|s| s.unwrap_or(fallback)).collect())
    }
}

/// Both vectors are L2-normalised by the model, so cosine similarity is their dot product.
#[cfg(any(target_os = "macos", test))]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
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
    /// Returns `None` when the model folder is missing; loads nothing yet.
    pub fn open(models_dir: &Path, paths: &Paths) -> Option<Self> {
        let model = envai_embed::Model::at(&model::model_dir(models_dir))?;
        let vectors = VectorCache::new(paths.clone(), envai_embed::ID, envai_embed::DIMS);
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;

    use super::*;

    #[derive(Default)]
    struct RecordingEmbed {
        queries: RefCell<Vec<String>>,
        passages: RefCell<Vec<String>>,
    }

    impl Embed for RecordingEmbed {
        fn query(&self, text: &str) -> Result<Vec<f32>> {
            self.queries.borrow_mut().push(text.to_owned());
            Ok(vec![1.0, 0.0])
        }

        fn passage(&self, text: &str) -> Result<Vec<f32>> {
            self.passages.borrow_mut().push(text.to_owned());
            Ok(vec![0.5, 0.5])
        }
    }

    struct RecordingTexts {
        values: Vec<Option<String>>,
        calls: Vec<Vec<usize>>,
    }

    impl RecordingTexts {
        fn some(texts: &[&str]) -> Self {
            Self {
                values: texts.iter().map(|&s| Some(s.to_owned())).collect(),
                calls: Vec::new(),
            }
        }

        fn from_options(values: Vec<Option<String>>) -> Self {
            Self {
                values,
                calls: Vec::new(),
            }
        }
    }

    impl Texts for RecordingTexts {
        fn texts(&mut self, wanted: &[usize]) -> Vec<Option<String>> {
            self.calls.push(wanted.to_vec());
            wanted
                .iter()
                .map(|&idx| self.values.get(idx).cloned().flatten())
                .collect()
        }
    }

    fn collect_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    collect_files(&path, out);
                } else {
                    out.push(path);
                }
            }
        }
    }

    #[test]
    fn masks_query_and_passages_before_embedding_and_cache_hit_reads_no_text() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        let profile = paths.profiles_dir().join("work/home");
        let transcript = profile.join("projects/-w-app/session.jsonl");
        let vectors = VectorCache::new(paths.clone(), "test-model", 2);
        let engine = Engine {
            model: RecordingEmbed::default(),
            vectors,
        };

        let ant_key = "sk-ant-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789";
        let bearer_val = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9abc123";
        let api_val = "supersecretapikeyvalue123456";
        let query_secret = "sk-ant-QuErYsEcReT0123456789AbCdEfGhIjKlMnOp";

        let p1 = format!("use key {ant_key} here");
        let p2 = format!("header Authorization: Bearer {bearer_val} sent");
        let p3 = format!("API_KEY={api_val}");
        let query = format!("find {query_secret} token");

        let passages = [
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 1,
                time: "2026-12-03 09:17",
                length: mask::mask(&p1).len() as u32,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 2,
                time: "2026-12-03 09:18",
                length: mask::mask(&p2).len() as u32,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 3,
                time: "2026-12-03 09:19",
                length: mask::mask(&p3).len() as u32,
            },
        ];

        let mut first_texts = RecordingTexts::some(&[&p1, &p2, &p3]);
        let scores = engine
            .similarities(&query, &passages, &mut first_texts)
            .unwrap();
        assert_eq!(scores, vec![0.5, 0.5, 0.5]);
        assert_eq!(first_texts.calls, vec![vec![0, 1, 2]]);

        let queries = engine.model.queries.borrow();
        assert_eq!(queries.len(), 1);
        assert!(queries[0].contains(mask::MASKED));
        assert!(!queries[0].contains(query_secret));
        drop(queries);

        let seen = engine.model.passages.borrow();
        assert_eq!(seen.len(), 3);
        for (text, secret) in seen.iter().zip([ant_key, bearer_val, api_val]) {
            assert!(text.contains(mask::MASKED), "missing mask in {text:?}");
            assert!(!text.contains(secret), "leaked secret in {text:?}");
        }
        drop(seen);

        // Vector files live under the profile's recall-vectors folder, never the recall cache dir,
        // and contain none of the raw secret values.
        assert!(!paths.recall_cache_dir().exists());
        let vectors_root = paths.profile_dir(&profile).join("recall-vectors");
        let mut files = Vec::new();
        collect_files(&vectors_root, &mut files);
        assert!(!files.is_empty());
        for file in &files {
            let bytes = fs::read(file).unwrap();
            for secret in [ant_key, bearer_val, api_val, query_secret] {
                let leaked = bytes.windows(secret.len()).any(|w| w == secret.as_bytes());
                assert!(!leaked, "secret leaked into {}", file.display());
            }
        }

        // A second call over the same passages hits the vector cache and never asks for texts.
        let mut second_texts = RecordingTexts::some(&[&p1, &p2, &p3]);
        let cached_scores = engine
            .similarities("find token", &passages, &mut second_texts)
            .unwrap();
        assert_eq!(cached_scores, vec![0.5, 0.5, 0.5]);
        assert!(second_texts.calls.is_empty());
        assert_eq!(engine.model.passages.borrow().len(), 3);
    }

    #[test]
    fn changed_length_or_time_is_a_miss_and_asks_only_for_misses() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        let profile = paths.profiles_dir().join("work/home");
        let transcript = profile.join("projects/-w-app/session.jsonl");
        let engine = Engine {
            model: RecordingEmbed::default(),
            vectors: VectorCache::new(paths, "test-model", 2),
        };

        let initial = [
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 1,
                time: "2026-12-03 09:17",
                length: 10,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 2,
                time: "2026-12-03 09:18",
                length: 20,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 3,
                time: "2026-12-03 09:19",
                length: 30,
            },
        ];
        let mut first_texts = RecordingTexts::some(&["one", "two", "three"]);
        engine
            .similarities("query", &initial, &mut first_texts)
            .unwrap();
        assert_eq!(first_texts.calls, vec![vec![0, 1, 2]]);

        let updated = [
            initial[0],
            Passage {
                length: 21,
                ..initial[1]
            },
            Passage {
                time: "2026-12-03 09:20",
                ..initial[2]
            },
        ];
        let mut second_texts = RecordingTexts::some(&["one", "two-updated", "three-updated"]);
        engine
            .similarities("query", &updated, &mut second_texts)
            .unwrap();
        assert_eq!(second_texts.calls, vec![vec![1, 2]]);

        let mut third_texts = RecordingTexts::some(&["one", "two-updated", "three-updated"]);
        engine
            .similarities("query", &updated, &mut third_texts)
            .unwrap();
        assert!(third_texts.calls.is_empty());
    }

    #[test]
    fn missing_text_gets_min_finite_similarity_and_zero_when_all_missing() {
        struct ScoredEmbed;
        impl Embed for ScoredEmbed {
            fn query(&self, _text: &str) -> Result<Vec<f32>> {
                Ok(vec![1.0, 0.0])
            }
            fn passage(&self, text: &str) -> Result<Vec<f32>> {
                let score = if text == "high" { 0.9 } else { 0.2 };
                Ok(vec![score, 0.0])
            }
        }

        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        let profile = paths.profiles_dir().join("work/home");
        let transcript = profile.join("projects/-w-app/session.jsonl");
        let engine = Engine {
            model: ScoredEmbed,
            vectors: VectorCache::new(paths, "test-model", 2),
        };

        let passages = [
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 1,
                time: "2026-12-03 09:17",
                length: 3,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 2,
                time: "2026-12-03 09:18",
                length: 7,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 3,
                time: "2026-12-03 09:19",
                length: 4,
            },
        ];
        let mut texts =
            RecordingTexts::from_options(vec![Some("low".into()), None, Some("high".into())]);
        let scores = engine.similarities("query", &passages, &mut texts).unwrap();
        assert_eq!(scores, vec![0.2, 0.2, 0.9]);
        // `fuse` must still rerank rather than falling back to BM25 order.
        let order =
            crate::core::recall::fuse::fuse(&scores, crate::core::recall::fuse::MEANING_WEIGHT);
        assert_eq!(order[0], 2);

        // When every passage text is missing, all fall back to 0.0.
        let missing_passages = [
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 10,
                time: "2026-12-03 09:20",
                length: 1,
            },
            Passage {
                profile: &profile,
                transcript: &transcript,
                number: 11,
                time: "2026-12-03 09:21",
                length: 1,
            },
        ];
        let mut none_texts = RecordingTexts::from_options(vec![None, None]);
        let zero_scores = engine
            .similarities("query", &missing_passages, &mut none_texts)
            .unwrap();
        assert_eq!(zero_scores, vec![0.0, 0.0]);
    }

    #[test]
    fn empty_passages_returns_empty_without_calling_embedder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        let engine = Engine {
            model: RecordingEmbed::default(),
            vectors: VectorCache::new(paths, "test-model", 2),
        };
        let mut texts = RecordingTexts::some(&[]);
        assert!(
            engine
                .similarities("anything", &[], &mut texts)
                .unwrap()
                .is_empty()
        );
        assert!(texts.calls.is_empty());
        assert!(engine.model.queries.borrow().is_empty());
        assert!(engine.model.passages.borrow().is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn open_returns_none_when_model_folder_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::new(&dir.path().join("home"), Some(&dir.path().join("envai")));
        assert!(Semantic::open(&dir.path().join("models"), &paths).is_none());
    }
}
