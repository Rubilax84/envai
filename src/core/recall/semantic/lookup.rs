//! The cached vectors one search reads: each transcript's file is loaded at
//! most once, and written back only when it gained vectors.

use std::collections::HashMap;
use std::path::Path;

use crate::core::recall::search::Passage;
use crate::core::recall::vectors::{TranscriptVectors, VectorCache};

pub(super) struct Lookup<'v, 'p> {
    vectors: &'v VectorCache,
    tables: HashMap<(&'p Path, &'p Path), (TranscriptVectors, bool)>,
}

impl<'v, 'p> Lookup<'v, 'p> {
    pub(super) fn new(vectors: &'v VectorCache) -> Self {
        Self {
            vectors,
            tables: HashMap::new(),
        }
    }

    /// The passage's vector when the cache holds it for this length and time.
    pub(super) fn get(&mut self, passage: &Passage<'p>) -> Option<&[f32]> {
        let vectors = self.vectors;
        let (table, _) = self
            .tables
            .entry((passage.profile, passage.transcript))
            .or_insert_with(|| (vectors.load(passage.profile, passage.transcript), false));
        table.get(passage.number, passage.length, passage.time)
    }

    pub(super) fn insert(&mut self, passage: &Passage<'p>, vector: Vec<f32>) {
        if let Some((table, dirty)) = self.tables.get_mut(&(passage.profile, passage.transcript)) {
            table.insert(passage.number, passage.length, passage.time, vector);
            *dirty = true;
        }
    }

    pub(super) fn save(self) {
        for ((profile, transcript), (table, dirty)) in self.tables {
            if dirty {
                self.vectors.save(profile, transcript, &table);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::engine::Engine;
    use crate::core::paths::Paths;
    use crate::core::recall::search::{Passage, Reranker};
    use crate::core::recall::semantic::fixtures::{RecordingEmbed, RecordingTexts};
    use crate::core::recall::vectors::VectorCache;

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
}
