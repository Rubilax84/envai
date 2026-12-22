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
    assert_eq!(reranked.by_words, None);

    // Fake that errs: falls back to BM25 order.
    let erring =
        FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| Err(anyhow!("model failure")));
    let fallback_err = search(&transcripts, &cache, "deploy", opts, Some(&erring)).unwrap();
    assert_eq!(fallback_err.hits, bm25_top4.hits);
    let why = fallback_err.by_words.as_deref();
    assert_eq!(why, Some("semantic rerank failed (model failure)"));

    // Fake returning wrong length: falls back to BM25 order.
    let wrong_len = FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| Ok(vec![0.5]));
    let fallback_len = search(&transcripts, &cache, "deploy", opts, Some(&wrong_len)).unwrap();
    assert_eq!(fallback_len.hits, bm25_top4.hits);
    let why = fallback_len.by_words.as_deref();
    assert_eq!(why, Some("reranker returned 1 scores for 8 entries"));
}

#[test]
fn the_model_is_asked_only_where_there_is_an_order_to_choose() {
    let dir = tempfile::tempdir().unwrap();
    let texts = ["alone here", "deploy one", "deploy two"].map(str::to_owned);
    let transcripts = vec![make_transcript(dir.path(), &texts)];
    let cache = Cache::new(dir.path().join("cache"));
    let calls = Cell::new(0);
    let failing = FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| {
        calls.set(calls.get() + 1);
        Err(anyhow!("asked"))
    });
    for (query, matches, asked) in [("nothing", 0, 0), ("alone", 1, 0), ("deploy", 2, 1)] {
        calls.set(0);
        let opts = SearchOptions::default();
        let with = search(&transcripts, &cache, query, opts, Some(&failing)).unwrap();
        let without = search(&transcripts, &cache, query, opts, None).unwrap();
        assert_eq!(with.hits.len(), matches, "{query}");
        assert_eq!(with.hits, without.hits, "{query}");
        assert_eq!(calls.get(), asked, "{query}");
        assert_eq!(with.by_words.is_some(), asked > 0, "{query}");
        assert_eq!(without.by_words, None, "{query}");
    }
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
        &Narrow::default(),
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
        // Passage 0's transcript is deleted after load_sessions hit the term
        // cache, and passage 1's cannot be read any more.
        fs::remove_file(passages[0].transcript).unwrap();
        fs::remove_file(passages[1].transcript).unwrap();
        fs::create_dir(passages[1].transcript).unwrap();
        assert!(texts.texts(&[1])[0].is_none());
        // One search asks a file that failed once only.
        fs::remove_dir(passages[1].transcript).unwrap();
        fs::write(passages[1].transcript, "").unwrap();
        assert!(texts.texts(&[1])[0].is_none());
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
        &Narrow::default(),
        Some(&reranker),
    )
    .unwrap();
    assert_eq!(outcome.hits.len(), 1);
    // Told of though it is not among the chosen; the deleted one is not.
    assert_eq!(outcome.unread.failed, 1);
    let loaded_count = slots
        .iter()
        .filter(|slot| slot.as_ref().is_some_and(|l| l.entries.is_some()))
        .count();
    // Only the 1 readable wanted miss + the 1 final chosen hit were read.
    assert_eq!(loaded_count, 2);
}

/// A transcript of `session` (a subagent's when `agent` is some) whose
/// entries are `(time, text)`.
fn timed_transcript(
    dir: &Path,
    session: &str,
    agent: Option<&str>,
    entries: &[(&str, &str)],
) -> TranscriptRef {
    let path = dir.join(format!("{session}-{}.jsonl", agent.unwrap_or("main")));
    let body: Vec<String> = entries
        .iter()
        .map(|(time, text)| {
            serde_json::json!({ "type": "user", "timestamp": time,
                "message": { "content": text } })
            .to_string()
        })
        .collect();
    fs::write(&path, body.join("\n")).unwrap();
    TranscriptRef {
        path,
        profile: dir.to_path_buf(),
        modified: SystemTime::now(),
        address: Address {
            session: session.into(),
            agent: agent.map(str::to_owned),
        },
        format: Format::Claude,
    }
}

fn narrowed(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    limit: usize,
    narrow: &Narrow,
) -> Vec<(String, usize, usize)> {
    let opts = SearchOptions {
        limit,
        ..Default::default()
    };
    search_narrowed(transcripts, cache, "deploy", opts, narrow, None)
        .unwrap()
        .hits
        .into_iter()
        .map(|hit| (hit.address.to_string(), hit.number, hit.more))
        .collect()
}

fn since(raw: &str) -> Option<Since> {
    Some(Since::parse(raw, SystemTime::now()).unwrap())
}

#[test]
fn since_keeps_entries_from_its_minute_and_skips_transcripts_written_before() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let mixed = timed_transcript(
        dir.path(),
        "mixed001",
        None,
        &[
            ("2026-12-01T09:00:00Z", "deploy old"),
            ("2026-12-08T00:00:00Z", "deploy at the minute"),
            ("2026-12-08T09:00:00Z", "deploy new"),
        ],
    );
    let mut stale = timed_transcript(
        dir.path(),
        "stale001",
        None,
        &[("2026-12-08T09:00:00Z", "deploy stale")],
    );
    stale.modified = SystemTime::UNIX_EPOCH;
    let transcripts = [mixed, stale];

    let all = narrowed(&transcripts, &cache, 10, &Narrow::default());
    assert_eq!(all.len(), 4, "{all:?}");
    let narrow = Narrow {
        since: since("2026-12-08"),
        ..Default::default()
    };
    let mut kept = narrowed(&transcripts, &cache, 10, &narrow);
    kept.sort();
    assert_eq!(
        kept,
        [("mixed001".into(), 2, 0), ("mixed001".into(), 3, 0)],
        "the old entry and the transcript last written in 1970 are left out"
    );
}

#[test]
fn an_agent_admits_only_its_own_transcripts() {
    let dir = tempfile::tempdir().unwrap();
    let claude = timed_transcript(
        dir.path(),
        "claude01",
        None,
        &[("2026-12-08T09:00:00Z", "deploy")],
    );
    let only = |agent| Narrow {
        agent: Some(agent),
        ..Default::default()
    };
    assert!(only(Format::Claude).admits(&claude));
    assert!(!only(Format::Codex).admits(&claude));
    assert!(!only(Format::Antigravity).admits(&claude));
    assert!(Narrow::default().admits(&claude));
    let cache = Cache::new(dir.path().join("cache"));
    assert!(
        narrowed(
            std::slice::from_ref(&claude),
            &cache,
            10,
            &only(Format::Codex)
        )
        .is_empty()
    );
    assert_eq!(
        narrowed(&[claude], &cache, 10, &only(Format::Claude)).len(),
        1
    );
}

#[test]
fn a_session_gives_at_most_its_share_together_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let chatty: Vec<(&str, &str)> = (0..5)
        .map(|_| ("2026-12-08T09:00:00Z", "deploy deploy deploy"))
        .collect();
    let chatty = timed_transcript(dir.path(), "chatty01", None, &chatty);
    let helper = timed_transcript(
        dir.path(),
        "chatty01",
        Some("helper"),
        &[("2026-12-08T09:00:00Z", "deploy deploy deploy")],
    );
    let quiet = timed_transcript(
        dir.path(),
        "quiet001",
        None,
        &[
            (
                "2026-12-08T09:00:00Z",
                "deploy once among many other words here",
            ),
            (
                "2026-12-08T09:00:00Z",
                "deploy twice among many other words here",
            ),
        ],
    );
    let transcripts = [chatty, helper, quiet];

    let uncapped = narrowed(&transcripts, &cache, 4, &Narrow::default());
    assert!(
        uncapped
            .iter()
            .all(|(address, _, more)| address.starts_with("chatty01") && *more == 0),
        "{uncapped:?}"
    );

    let capped = Narrow {
        per_session: Some(2),
        ..Default::default()
    };
    let hits = narrowed(&transcripts, &cache, 4, &capped);
    let sessions: Vec<&str> = hits.iter().map(|(address, _, _)| &address[..8]).collect();
    assert_eq!(
        sessions,
        ["chatty01", "chatty01", "quiet001", "quiet001"],
        "{hits:?}"
    );
    let more: Vec<usize> = hits.iter().map(|(_, _, more)| *more).collect();
    assert_eq!(
        more,
        [0, 4, 0, 0],
        "a subagent's matches count as its session's"
    );
}

#[test]
fn the_pool_a_reranker_sees_is_capped_per_session_first() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let chatty: Vec<(&str, &str)> = (0..6)
        .map(|_| ("2026-12-08T09:00:00Z", "deploy deploy"))
        .collect();
    let transcripts = [
        timed_transcript(dir.path(), "chatty02", None, &chatty),
        timed_transcript(
            dir.path(),
            "quiet002",
            None,
            &[("2026-12-08T09:00:00Z", "deploy and more words")],
        ),
    ];
    let seen = Cell::new(0);
    let reranker = FnReranker(|_: &str, passages: &[Passage<'_>], _: &mut dyn Texts| {
        seen.set(passages.len());
        Ok((0..passages.len()).map(|i| i as f32).collect())
    });
    let narrow = Narrow {
        per_session: Some(1),
        ..Default::default()
    };
    let opts = SearchOptions {
        limit: 5,
        ..Default::default()
    };
    let outcome = search_narrowed(
        &transcripts,
        &cache,
        "deploy",
        opts,
        &narrow,
        Some(&reranker),
    )
    .unwrap();
    assert_eq!(seen.get(), 2, "one passage of each session");
    assert_eq!(outcome.hits.len(), 2);
    let chatty_hit = outcome
        .hits
        .iter()
        .find(|hit| hit.address.session == "chatty02")
        .unwrap();
    assert_eq!(chatty_hit.more, 5);
}
