//! Searches scoped transcripts with caching, a time budget for older unread
//! files, parallel reading via `std::thread::scope`, weighted BM25 ranking,
//! and lazy re-reading of only the shown hits.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::bm25::{self, Bag};
use super::cache::{Cache, CachedEntry, Stamp};
use super::fuse;
use super::render;
use super::scope::{Address, TranscriptRef, parse_show_address};
use super::transcript::{self, Entry, EntryKind};

pub const DEFAULT_LIMIT: usize = 10;
pub const RECENT_ALWAYS: usize = 10;
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy)]
pub struct SearchOptions {
    pub limit: usize,
    pub recent: usize,
    pub budget: Duration,
}

impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            limit: DEFAULT_LIMIT,
            recent: RECENT_ALWAYS,
            budget: DEFAULT_BUDGET,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub address: Address,
    pub number: usize,
    pub time: String,
    pub kind: EntryKind,
    pub snippet: String,
    pub asked: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOutcome {
    pub hits: Vec<Hit>,
    pub unread: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownEntry {
    pub address: Address,
    pub entry: Entry,
}

#[derive(Debug, Clone, Copy)]
pub struct Passage<'a> {
    pub profile: &'a Path,
    pub transcript: &'a Path,
    pub number: usize,
    pub time: &'a str,
    pub length: u32,
}

pub trait Texts {
    fn texts(&mut self, wanted: &[usize]) -> Vec<Option<String>>;
}

pub trait Reranker {
    fn similarities(
        &self,
        query: &str,
        passages: &[Passage<'_>],
        texts: &mut dyn Texts,
    ) -> Result<Vec<f32>>;
}

struct Loaded {
    cached: Vec<CachedEntry>,
    entries: Option<Vec<Entry>>,
}

pub fn search(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    reranker: Option<&dyn Reranker>,
) -> Result<SearchOutcome> {
    run_search(transcripts, cache, query, opts, reranker).map(|(outcome, _)| outcome)
}

fn run_search(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    reranker: Option<&dyn Reranker>,
) -> Result<(SearchOutcome, Vec<Option<Loaded>>)> {
    let query = query.trim();
    if query.is_empty() {
        bail!("say what you are looking for: a command, a path, a number, a decision");
    }
    let q_terms = bm25::query_terms(query);
    let (mut slots, unread) = load_sessions(transcripts, cache, opts);

    let mut bags: Vec<&Bag> = Vec::new();
    let mut locations: Vec<(usize, usize)> = Vec::new();
    for (slot_idx, slot) in slots.iter().enumerate() {
        if let Some(loaded) = slot {
            for (entry_idx, entry) in loaded.cached.iter().enumerate() {
                bags.push(&entry.bag);
                locations.push((slot_idx, entry_idx));
            }
        }
    }

    let pool = match reranker {
        Some(_) if opts.limit > 0 => opts.limit.max(fuse::RERANK_POOL),
        _ => opts.limit,
    };
    let order = bm25::top_k(&q_terms, &bags, pool);
    let picks: Vec<(usize, usize)> = order.into_iter().map(|i| locations[i]).collect();

    let chosen = match reranker {
        Some(reranker) if !picks.is_empty() => {
            let mut reordered = rerank(reranker, query, picks, &mut slots, transcripts);
            reordered.truncate(opts.limit);
            reordered
        }
        _ => picks,
    };

    ensure_entries(&mut slots, transcripts, &chosen);

    let hits = chosen
        .into_iter()
        .filter_map(|(slot_idx, entry_idx)| {
            build_hit(
                &slots[slot_idx],
                &transcripts[slot_idx],
                entry_idx,
                &q_terms,
            )
        })
        .collect();

    Ok((SearchOutcome { hits, unread }, slots))
}

struct PickMeta {
    number: usize,
    time: String,
    length: u32,
}

struct LazyTexts<'a> {
    slots: &'a mut [Option<Loaded>],
    transcripts: &'a [TranscriptRef],
    picks: &'a [(usize, usize)],
}

impl Texts for LazyTexts<'_> {
    fn texts(&mut self, wanted: &[usize]) -> Vec<Option<String>> {
        let needed: Vec<(usize, usize)> = wanted
            .iter()
            .filter_map(|&idx| self.picks.get(idx).copied())
            .collect();
        ensure_entries(self.slots, self.transcripts, &needed);
        wanted
            .iter()
            .map(|&idx| {
                let &(slot_idx, entry_idx) = self.picks.get(idx)?;
                let loaded = self.slots[slot_idx].as_ref()?;
                let number = loaded.cached.get(entry_idx)?.number;
                let entries = loaded.entries.as_ref()?;
                find_entry(entries, entry_idx, number).map(|entry| entry.text.clone())
            })
            .collect()
    }
}

fn find_entry(entries: &[Entry], entry_idx: usize, number: usize) -> Option<&Entry> {
    entries
        .get(entry_idx)
        .filter(|entry| entry.number == number)
        .or_else(|| entries.iter().find(|entry| entry.number == number))
}

fn rerank(
    reranker: &dyn Reranker,
    query: &str,
    picks: Vec<(usize, usize)>,
    slots: &mut [Option<Loaded>],
    transcripts: &[TranscriptRef],
) -> Vec<(usize, usize)> {
    let mut valid_picks = Vec::with_capacity(picks.len());
    let mut meta = Vec::with_capacity(picks.len());
    for (slot_idx, entry_idx) in picks {
        if let Some(cached) = slots[slot_idx]
            .as_ref()
            .and_then(|s| s.cached.get(entry_idx))
        {
            valid_picks.push((slot_idx, entry_idx));
            meta.push(PickMeta {
                number: cached.number,
                time: cached.time.clone(),
                length: cached.length,
            });
        }
    }
    let passages: Vec<Passage<'_>> = valid_picks
        .iter()
        .zip(&meta)
        .map(|(&(slot_idx, _), m)| Passage {
            profile: &transcripts[slot_idx].profile,
            transcript: &transcripts[slot_idx].path,
            number: m.number,
            time: &m.time,
            length: m.length,
        })
        .collect();
    let mut lazy = LazyTexts {
        slots,
        transcripts,
        picks: &valid_picks,
    };
    let result = reranker.similarities(query, &passages, &mut lazy);
    match result {
        Ok(sims) if sims.len() == valid_picks.len() => {
            let order = fuse::fuse(&sims, fuse::MEANING_WEIGHT);
            order.into_iter().map(|i| valid_picks[i]).collect()
        }
        Ok(sims) => {
            eprintln!(
                "recall: reranker returned {} scores for {} entries; using keyword order",
                sims.len(),
                valid_picks.len()
            );
            valid_picks
        }
        Err(err) => {
            eprintln!("recall: semantic rerank failed ({err}); using keyword order");
            valid_picks
        }
    }
}

fn build_hit(
    slot: &Option<Loaded>,
    item: &TranscriptRef,
    entry_idx: usize,
    q_terms: &[bm25::Term],
) -> Option<Hit> {
    let entries = slot.as_ref()?.entries.as_ref()?;
    let entry = entries.get(entry_idx)?;
    let asked = match entry.kind {
        EntryKind::User => None,
        EntryKind::Assistant | EntryKind::Tool(_) => entries[..entry_idx]
            .iter()
            .rev()
            .find(|prev| prev.kind == EntryKind::User)
            .map(|prev| render::asked(&prev.text)),
    };
    Some(Hit {
        address: item.address.clone(),
        number: entry.number,
        time: entry.time.clone(),
        kind: entry.kind.clone(),
        snippet: render::snippet(&entry.text, q_terms),
        asked,
    })
}

pub fn show(transcripts: &[TranscriptRef], raw_addresses: &[String]) -> Result<Vec<ShownEntry>> {
    let mut out = Vec::with_capacity(raw_addresses.len());
    for raw in raw_addresses {
        let (address, number) = parse_show_address(raw)?;
        let Some(target) = transcripts.iter().find(|t| t.address == address) else {
            bail!("unknown address '{raw}'");
        };
        let entries = transcript::read(&target.path)?;
        let Some(entry) = entries.get(number - 1).cloned() else {
            bail!(
                "no entry #{number} in {address}: the transcript has {}",
                entries.len()
            );
        };
        out.push(ShownEntry { address, entry });
    }
    Ok(out)
}

fn load_sessions(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    opts: SearchOptions,
) -> (Vec<Option<Loaded>>, usize) {
    let mut slots: Vec<Option<Loaded>> = (0..transcripts.len()).map(|_| None).collect();
    let mut recent_miss: Vec<(usize, Stamp)> = Vec::new();
    let mut older_miss: Vec<(usize, Stamp)> = Vec::new();

    for (idx, item) in transcripts.iter().enumerate() {
        let Some(stamp) = Stamp::of(&item.path) else {
            continue;
        };
        if let Some(cached) = cache.load(&item.path, stamp) {
            slots[idx] = Some(Loaded {
                cached,
                entries: None,
            });
        } else if idx < opts.recent {
            recent_miss.push((idx, stamp));
        } else {
            older_miss.push((idx, stamp));
        }
    }

    read_parallel(transcripts, cache, &recent_miss, None, &mut slots);

    let deadline = Instant::now() + opts.budget;
    let read_older = read_parallel(transcripts, cache, &older_miss, Some(deadline), &mut slots);
    let unread = older_miss.len().saturating_sub(read_older);
    (slots, unread)
}

fn read_parallel(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    work: &[(usize, Stamp)],
    deadline: Option<Instant>,
    slots: &mut [Option<Loaded>],
) -> usize {
    if work.is_empty() {
        return 0;
    }
    let workers = workers(work.len());
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Loaded)>> = Mutex::new(Vec::new());
    let attempted = AtomicUsize::new(0);

    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    if deadline.is_some_and(|d| Instant::now() >= d) {
                        break;
                    }
                    let pos = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&(idx, stamp)) = work.get(pos) else {
                        break;
                    };
                    attempted.fetch_add(1, Ordering::Relaxed);
                    if let Ok(entries) = transcript::read(&transcripts[idx].path) {
                        let cached: Vec<CachedEntry> =
                            entries.iter().map(CachedEntry::from_entry).collect();
                        cache.save(&transcripts[idx].path, stamp, &cached);
                        let loaded = Loaded {
                            cached,
                            entries: Some(entries),
                        };
                        if let Ok(mut guard) = results.lock() {
                            guard.push((idx, loaded));
                        }
                    }
                }
            });
        }
    });

    if let Ok(done) = results.into_inner() {
        for (idx, loaded) in done {
            slots[idx] = Some(loaded);
        }
    }
    attempted.load(Ordering::Relaxed)
}

/// Reads the full entries of every picked transcript that only came from the
/// cache, in parallel: a pool of a hundred picks can span dozens of files.
fn ensure_entries(
    slots: &mut [Option<Loaded>],
    transcripts: &[TranscriptRef],
    picks: &[(usize, usize)],
) {
    let mut need: Vec<usize> = picks
        .iter()
        .map(|&(slot_idx, _)| slot_idx)
        .filter(|&slot_idx| {
            slots[slot_idx]
                .as_ref()
                .is_some_and(|l| l.entries.is_none())
        })
        .collect();
    need.sort_unstable();
    need.dedup();
    if need.is_empty() {
        return;
    }
    let chunk = need.len().div_ceil(workers(need.len()));
    let read: Vec<(usize, Option<Vec<Entry>>)> = thread::scope(|scope| {
        let handles: Vec<_> = need
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&slot_idx| {
                            (slot_idx, transcript::read(&transcripts[slot_idx].path).ok())
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().unwrap_or_default())
            .collect()
    });
    for (slot_idx, entries) in read {
        if let Some(loaded) = &mut slots[slot_idx] {
            loaded.entries = entries;
        }
    }
}

fn workers(jobs: usize) -> usize {
    thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8)
        .min(jobs)
        .max(1)
}

#[cfg(test)]
mod tests {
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
        let erring = FnReranker(|_: &str, _: &[Passage<'_>], _: &mut dyn Texts| {
            Err(anyhow!("model failure"))
        });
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
        let no_text_reranker =
            FnReranker(|_: &str, passages: &[Passage<'_>], _: &mut dyn Texts| {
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
}
