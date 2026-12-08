//! Searches scoped transcripts (loaded by `load`): weighted BM25 ranking, an
//! optional semantic rerank, and lazy re-reading of only the shown hits.

use std::path::Path;
use std::time::Duration;

use anyhow::{Result, bail};

use super::bm25::{self, Bag};
use super::cache::Cache;
use super::entry::{Entry, EntryKind};
use super::format::Format;
use super::fuse;
use super::load::{Loaded, ensure_entries, load_sessions};
use super::render;
use super::scope::{Address, TranscriptRef};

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
    pub format: Format,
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

pub(super) fn build_hit(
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
        format: item.format,
        number: entry.number,
        time: entry.time.clone(),
        kind: entry.kind.clone(),
        snippet: render::snippet(&entry.text, q_terms),
        asked,
    })
}

#[cfg(test)]
mod tests;
