use std::cell::Cell;
use std::fs;
use std::time::SystemTime;

use anyhow::anyhow;

use super::*;

fn make_named_transcript(dir: &Path, name: &str, texts: &[String]) -> TranscriptRef {
    let path = dir.join(format!("{name}aaaa.jsonl"));
    let body: String = texts
        .iter()
        .map(|text| {
            serde_json::json!({
                "type": "user",
                "timestamp": "2026-12-03T13:00:00Z",
                "message": { "content": text }
            })
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&path, body).unwrap();
    TranscriptRef {
        path,
        profile: dir.to_path_buf(),
        modified: SystemTime::now(),
        address: Address {
            session: name.into(),
            agent: None,
        },
        format: Format::Claude,
    }
}

fn make_transcript(dir: &Path, texts: &[String]) -> TranscriptRef {
    make_named_transcript(dir, "sess0001", texts)
}

struct FnReranker<F>(F);

impl<F> Reranker for FnReranker<F>
where
    F: Fn(&str, &[Passage<'_>], &mut dyn Texts) -> Result<Vec<f32>>,
{
    fn similarities(
        &self,
        query: &str,
        passages: &[Passage<'_>],
        texts: &mut dyn Texts,
    ) -> Result<Vec<f32>> {
        (self.0)(query, passages, texts)
    }
}

#[test]
fn reranker_promotes_rank_five_and_falls_back_on_error_or_wrong_len() {
    let dir = tempfile::tempdir().unwrap();
    let texts: Vec<String> = (0..8)
        .map(|i| format!("deploy item_{i} {}", "extra ".repeat(i)))
        .collect();
    let transcripts = vec![make_transcript(dir.path(), &texts)];
    let cache = Cache::new(dir.path().join("cache"));

    let bm25_all = search(
        &transcripts,
        &cache,
        "deploy",
        SearchOptions {
            limit: 8,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(bm25_all.hits.len(), 8);
    let rank_five = bm25_all.hits[5].number;

    let opts = SearchOptions {
        limit: 4,
        ..Default::default()
    };
    let bm25_top4 = search(&transcripts, &cache, "deploy", opts, None).unwrap();
    assert_eq!(bm25_top4.hits.len(), 4);

    // Fake reranker prefers the BM25 rank-5 entry: it must come first.
    let prefer_five = FnReranker(|_: &str, passages: &[Passage<'_>], _: &mut dyn Texts| {
        let mut sims = vec![0.1; passages.len()];
        sims[5] = 0.99;
        Ok(sims)
    });
    let reranked = search(&transcripts, &cache, "deploy", opts, Some(&prefer_five)).unwrap();
    assert_eq!(reranked.hits.len(), 4);
    assert_eq!(reranked.hits[0].number, rank_five);

    // Fake that errs: falls back to BM25 order.
    let erring =
        FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| Err(anyhow!("model failure")));
    let fallback_err = search(&transcripts, &cache, "deploy", opts, Some(&erring)).unwrap();
    assert_eq!(fallback_err.hits, bm25_top4.hits);

    // Fake returning wrong length: falls back to BM25 order.
    let wrong_len = FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| Ok(vec![0.5]));
    let fallback_len = search(&transcripts, &cache, "deploy", opts, Some(&wrong_len)).unwrap();
    assert_eq!(fallback_len.hits, bm25_top4.hits);
}

#[test]
fn reranker_pool_is_max_of_limit_and_rerank_pool() {
    let dir = tempfile::tempdir().unwrap();
    let texts: Vec<String> = (0..120).map(|i| format!("migration step_{i}")).collect();
    let transcripts = vec![make_transcript(dir.path(), &texts)];
    let cache = Cache::new(dir.path().join("cache"));

    let seen = Cell::new(0usize);
    let spy = FnReranker(|_: &str, passages: &[Passage<'_>], _: &mut dyn Texts| {
        seen.set(passages.len());
        Ok(vec![0.5; passages.len()])
    });

    let small = search(
        &transcripts,
        &cache,
        "migration",
        SearchOptions {
            limit: 5,
            ..Default::default()
        },
        Some(&spy),
    )
    .unwrap();
    assert_eq!(seen.get(), fuse::RERANK_POOL);
    assert_eq!(small.hits.len(), 5);

    let large = search(
        &transcripts,
        &cache,
        "migration",
        SearchOptions {
            limit: 110,
            ..Default::default()
        },
        Some(&spy),
    )
    .unwrap();
    assert_eq!(seen.get(), 110);
    assert_eq!(large.hits.len(), 110);

    let no_reranker = search(
        &transcripts,
        &cache,
        "migration",
        SearchOptions {
            limit: 5,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(no_reranker.hits.len(), 5);
}

#[test]
fn reranker_without_misses_reads_only_final_limit_transcripts() {
    let dir = tempfile::tempdir().unwrap();
    let transcripts: Vec<TranscriptRef> = (0..6)
        .map(|i| {
            make_named_transcript(
                dir.path(),
                &format!("sess000{i}"),
                &[format!("deploy service_{i} {}", "extra ".repeat(i))],
            )
        })
        .collect();
    let cache = Cache::new(dir.path().join("cache"));

    // Warm the term cache for all 6 transcripts.
    let warm = search(
        &transcripts,
        &cache,
        "deploy",
        SearchOptions {
            limit: 6,
            ..Default::default()
        },
        None,
    )
    .unwrap();
    assert_eq!(warm.hits.len(), 6);

    // Reranker asks for no texts and lifts the last two passages to the top.
    let no_text_reranker = FnReranker(|_: &str, passages: &[Passage<'_>], _: &mut dyn Texts| {
        let mut sims = vec![0.1; passages.len()];
        sims[4] = 0.99;
        sims[5] = 0.98;
        Ok(sims)
    });
    let (outcome, slots) = run_search(
        &transcripts,
        &cache,
        "deploy",
        SearchOptions {
            limit: 2,
            ..Default::default()
        },
        Some(&no_text_reranker),
    )
    .unwrap();
    assert_eq!(outcome.hits.len(), 2);

    let loaded_sessions: Vec<&str> = slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.as_ref().is_some_and(|l| l.entries.is_some()))
        .map(|(i, _)| transcripts[i].address.session.as_str())
        .collect();
    let hit_sessions: Vec<&str> = outcome
        .hits
        .iter()
        .map(|h| h.address.session.as_str())
        .collect();
    assert_eq!(loaded_sessions.len(), 2);
    for session in &loaded_sessions {
        assert!(hit_sessions.contains(session));
    }
}

#[test]
fn lazy_texts_reads_only_wanted_slots_and_handles_unreadable_transcript() {
    let dir = tempfile::tempdir().unwrap();
    let transcripts: Vec<TranscriptRef> = (0..4)
        .map(|i| {
            make_named_transcript(
                dir.path(),
                &format!("sess000{i}"),
                &[format!("deploy node_{i} {}", "pad ".repeat(i))],
            )
        })
        .collect();
    let cache = Cache::new(dir.path().join("cache"));

    // Warm the term cache for all 4 transcripts.
    search(
        &transcripts,
        &cache,
        "deploy",
        SearchOptions {
            limit: 4,
            ..Default::default()
        },
        None,
    )
    .unwrap();

    let reranker = FnReranker(|_: &str, passages: &[Passage<'_>], texts: &mut dyn Texts| {
        // Remove passage 0's transcript after load_sessions hit the term cache.
        fs::remove_file(passages[0].transcript).unwrap();
        let got = texts.texts(&[0, 2]);
        assert_eq!(got.len(), 2);
        assert!(got[0].is_none());
        assert!(
            got[1]
                .as_deref()
                .is_some_and(|t| t.contains("deploy node_"))
        );

        let mut sims = vec![0.1; passages.len()];
        sims[3] = 0.99;
        Ok(sims)
    });
    let (outcome, slots) = run_search(
        &transcripts,
        &cache,
        "deploy",
        SearchOptions {
            limit: 1,
            ..Default::default()
        },
        Some(&reranker),
    )
    .unwrap();
    assert_eq!(outcome.hits.len(), 1);
    let loaded_count = slots
        .iter()
        .filter(|slot| slot.as_ref().is_some_and(|l| l.entries.is_some()))
        .count();
    // Only the 1 readable wanted miss + the 1 final chosen hit were read.
    assert_eq!(loaded_count, 2);
}
