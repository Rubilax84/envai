//! The rerank: the query's similarity to each passage, from the vector cache
//! when it holds the passage, else from the model on the masked text.

use anyhow::Result;

use super::Embed;
use super::lookup::Lookup;
use crate::core::recall::mask;
use crate::core::recall::search::{Passage, Reranker, Texts};
use crate::core::recall::vectors::VectorCache;

pub(super) struct Engine<E> {
    pub(super) model: E,
    pub(super) vectors: VectorCache,
}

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

        let mut lookup = Lookup::new(&self.vectors);
        let mut scores: Vec<Option<f32>> = Vec::with_capacity(passages.len());
        let mut misses: Vec<usize> = Vec::new();
        for (idx, passage) in passages.iter().enumerate() {
            match lookup.get(passage) {
                Some(cached) => scores.push(Some(dot(&query_vec, cached))),
                None => {
                    scores.push(None);
                    misses.push(idx);
                }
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
                scores[idx] = Some(dot(&query_vec, &vec));
                lookup.insert(&passages[idx], vec);
            }
        }
        lookup.save();

        let fallback = scores
            .iter()
            .filter_map(|&s| s.filter(|v| v.is_finite()))
            .reduce(f32::min)
            .unwrap_or(0.0);
        Ok(scores.into_iter().map(|s| s.unwrap_or(fallback)).collect())
    }
}

/// Both vectors are L2-normalised by the model, so cosine similarity is their dot product.
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::core::paths::Paths;
    use crate::core::recall::semantic::fixtures::{RecordingEmbed, RecordingTexts, collect_files};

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

        let ant_key = concat!("sk-ant-", "AbCdEfGhIjKlMnOpQrStUvWxYz0123456789");
        let bearer_val = concat!("eyJ", "hbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9abc123");
        let api_val = "supersecretapikeyvalue123456";
        let query_secret = concat!("sk-ant-", "QuErYsEcReT0123456789AbCdEfGhIjKlMnOp");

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
}
