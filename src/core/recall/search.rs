//! Searches scoped transcripts with caching, a time budget for older unread
//! files, parallel reading via `std::thread::scope`, weighted BM25 ranking,
//! and lazy re-reading of only the shown hits.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

use super::bm25::{self, Bag};
use super::cache::{Cache, CachedEntry, Stamp};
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

struct Loaded {
    cached: Vec<CachedEntry>,
    entries: Option<Vec<Entry>>,
}

pub fn search(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
) -> Result<SearchOutcome> {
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

    let scores = bm25::scores(&q_terms, &bags);
    let mut order: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] > 0.0).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    order.truncate(opts.limit);

    let picks: Vec<(usize, usize)> = order.into_iter().map(|i| locations[i]).collect();
    for &(slot_idx, _) in &picks {
        ensure_entries(&mut slots[slot_idx], &transcripts[slot_idx]);
    }

    let mut hits = Vec::with_capacity(picks.len());
    for (slot_idx, entry_idx) in picks {
        let Some(entries) = slots[slot_idx].as_ref().and_then(|s| s.entries.as_ref()) else {
            continue;
        };
        let Some(entry) = entries.get(entry_idx) else {
            continue;
        };
        let asked = match entry.kind {
            EntryKind::User => None,
            EntryKind::Assistant | EntryKind::Tool(_) => entries[..entry_idx]
                .iter()
                .rev()
                .find(|prev| prev.kind == EntryKind::User)
                .map(|prev| render::asked(&prev.text)),
        };
        hits.push(Hit {
            address: transcripts[slot_idx].address.clone(),
            number: entry.number,
            time: entry.time.clone(),
            kind: entry.kind.clone(),
            snippet: render::snippet(&entry.text, &q_terms),
            asked,
        });
    }

    Ok(SearchOutcome { hits, unread })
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
    let workers = thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8)
        .min(work.len());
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

fn ensure_entries(slot: &mut Option<Loaded>, item: &TranscriptRef) {
    if let Some(loaded) = slot
        && loaded.entries.is_none()
    {
        loaded.entries = transcript::read(&item.path).ok();
    }
}
