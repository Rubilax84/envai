//! Loads the scoped transcripts a search ranks: each one's cached bags while
//! its stamp holds, else read in parallel (the recent ones always, the older
//! ones within a time budget) and cached; and the full entries of the picked
//! ones, re-read only when shown.

use std::fs;
use std::io::{self, ErrorKind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Instant;

use super::cache::{Cache, CachedEntry, Stamp};
use super::entry::Entry;
use super::scope::TranscriptRef;
use super::search::SearchOptions;

/// The transcripts in scope that a search went without.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Unread {
    /// The time for older ones ran out before them: another search goes on.
    pub later: usize,
    /// They are there and could not be read.
    pub failed: usize,
}

pub(super) struct Loaded {
    pub(super) cached: Vec<CachedEntry>,
    pub(super) entries: Option<Vec<Entry>>,
    /// Its words came from the cache, and its file cannot be read any more.
    pub(super) unreadable: bool,
}

pub(super) fn load_sessions(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    opts: SearchOptions,
) -> (Vec<Option<Loaded>>, Unread) {
    let mut slots: Vec<Option<Loaded>> = (0..transcripts.len()).map(|_| None).collect();
    let mut recent_miss: Vec<(usize, Stamp)> = Vec::new();
    let mut older_miss: Vec<(usize, Stamp)> = Vec::new();
    let mut unstamped = 0;

    for (idx, item) in transcripts.iter().enumerate() {
        let stamp = match fs::metadata(&item.path) {
            Err(error) if is_gone(&error) => continue,
            found => found.ok().and_then(|meta| Stamp::of_meta(&meta)),
        };
        let Some(stamp) = stamp else {
            unstamped += 1;
            continue;
        };
        if let Some(cached) = cache.load(&item.path, stamp) {
            slots[idx] = Some(Loaded {
                cached,
                entries: None,
                unreadable: false,
            });
        } else if idx < opts.recent {
            recent_miss.push((idx, stamp));
        } else {
            older_miss.push((idx, stamp));
        }
    }

    let recent = read_parallel(transcripts, cache, &recent_miss, None, &mut slots);

    let deadline = Instant::now() + opts.budget;
    let older = read_parallel(transcripts, cache, &older_miss, Some(deadline), &mut slots);
    let unread = Unread {
        later: older.later,
        failed: unstamped + recent.failed + older.failed,
    };
    (slots, unread)
}

/// Deleted since it was listed: nothing is left to read, so nothing is missed.
fn is_gone(error: &io::Error) -> bool {
    error.kind() == ErrorKind::NotFound
}

fn read_parallel(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    work: &[(usize, Stamp)],
    deadline: Option<Instant>,
    slots: &mut [Option<Loaded>],
) -> Unread {
    if work.is_empty() {
        return Unread::default();
    }
    let workers = workers(work.len());
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Loaded)>> = Mutex::new(Vec::new());
    let attempted = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);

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
                    let entries = match transcripts[idx].read() {
                        Ok(entries) => entries,
                        Err(error) => {
                            let counts = usize::from(!is_gone(&error));
                            failed.fetch_add(counts, Ordering::Relaxed);
                            continue;
                        }
                    };
                    let cached: Vec<CachedEntry> =
                        entries.iter().map(CachedEntry::from_entry).collect();
                    cache.save(&transcripts[idx].path, stamp, &cached);
                    let loaded = Loaded {
                        cached,
                        entries: Some(entries),
                        unreadable: false,
                    };
                    if let Ok(mut guard) = results.lock() {
                        guard.push((idx, loaded));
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
    Unread {
        later: work.len().saturating_sub(attempted.into_inner()),
        failed: failed.into_inner(),
    }
}

/// Reads the full entries of every picked transcript that only came from the
/// cache, in parallel: a pool of a hundred picks can span dozens of files.
/// One that could not be read is marked, and not asked again.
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
                .is_some_and(|l| l.entries.is_none() && !l.unreadable)
        })
        .collect();
    need.sort_unstable();
    need.dedup();
    if need.is_empty() {
        return;
    }
    let chunk = need.len().div_ceil(workers(need.len()));
    let read: Vec<(usize, io::Result<Vec<Entry>>)> = thread::scope(|scope| {
        let handles: Vec<_> = need
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|&slot_idx| (slot_idx, transcripts[slot_idx].read()))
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
            loaded.unreadable = entries.as_ref().is_err_and(|error| !is_gone(error));
            loaded.entries = entries.ok();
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
