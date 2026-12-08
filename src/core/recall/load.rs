//! Loads the scoped transcripts a search ranks: each one's cached bags while
//! its stamp holds, else read in parallel (the recent ones always, the older
//! ones within a time budget) and cached; and the full entries of the picked
//! ones, re-read only when shown.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use super::cache::{Cache, CachedEntry, Stamp};
use super::entry::Entry;
use super::scope::TranscriptRef;
use super::search::SearchOptions;

pub(super) struct Loaded {
    pub(super) cached: Vec<CachedEntry>,
    pub(super) entries: Option<Vec<Entry>>,
}

pub(super) fn load_sessions(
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
                    if let Ok(entries) = transcripts[idx].read() {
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
pub(super) fn ensure_entries(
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
                        .map(|&slot_idx| (slot_idx, transcripts[slot_idx].read().ok()))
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

pub(super) fn workers(jobs: usize) -> usize {
    thread::available_parallelism()
        .map_or(4, |n| n.get())
        .min(8)
        .min(jobs)
        .max(1)
}
