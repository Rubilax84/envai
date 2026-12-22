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
use super::load::{Loaded, Unread, ensure_entries, load_sessions};
use super::per_session;
use super::render;
use super::scope::{Address, TranscriptRef};
use super::since::Since;

pub const DEFAULT_LIMIT: usize = 10;
pub const RECENT_ALWAYS: usize = 10;
pub const DEFAULT_BUDGET: Duration = Duration::from_secs(3);
/// At most this many hits of one session, unless asked for another number.
pub const PER_SESSION: usize = 3;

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

/// What a search is narrowed to beyond its words; by default nothing.
#[derive(Debug, Clone, Default)]
pub struct Narrow {
    /// Only entries written from then on.
    pub since: Option<Since>,
    /// Only one agent's transcripts.
    pub agent: Option<Format>,
    /// At most this many hits of a session, each session's together.
    pub per_session: Option<usize>,
}

impl Narrow {
    fn admits(&self, transcript: &TranscriptRef) -> bool {
        self.agent.is_none_or(|agent| transcript.format == agent)
            && self
                .since
                .as_ref()
                .is_none_or(|since| since.may_hold(transcript))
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
    /// How many more entries of this hit's session matched (`Narrow::per_session`).
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchOutcome {
    pub hits: Vec<Hit>,
    pub unread: Unread,
    /// Why the order is by words alone, where the meaning was asked and did
    /// not answer.
    pub by_words: Option<String>,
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
    search_narrowed(
        transcripts,
        cache,
        query,
        opts,
        &Narrow::default(),
        reranker,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SnippetStyle {
    Default,
    Compact,
}

/// `search`, narrowed (see `Narrow`).
pub fn search_narrowed(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    narrow: &Narrow,
    reranker: Option<&dyn Reranker>,
) -> Result<SearchOutcome> {
    search_styled(
        transcripts,
        cache,
        query,
        opts,
        narrow,
        reranker,
        SnippetStyle::Default,
    )
}

/// `search_narrowed`, with compact word-boundary snippets for `--compact`.
pub fn search_compact(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    narrow: &Narrow,
    reranker: Option<&dyn Reranker>,
) -> Result<SearchOutcome> {
    search_styled(
        transcripts,
        cache,
        query,
        opts,
        narrow,
        reranker,
        SnippetStyle::Compact,
    )
}

fn search_styled(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    narrow: &Narrow,
    reranker: Option<&dyn Reranker>,
    style: SnippetStyle,
) -> Result<SearchOutcome> {
    let admitted: Vec<TranscriptRef> = transcripts
        .iter()
        .filter(|transcript| narrow.admits(transcript))
        .cloned()
        .collect();
    run_search_styled(&admitted, cache, query, opts, narrow, reranker, style)
        .map(|(outcome, _)| outcome)
}

#[cfg(test)]
fn run_search(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    narrow: &Narrow,
    reranker: Option<&dyn Reranker>,
) -> Result<(SearchOutcome, Vec<Option<Loaded>>)> {
    run_search_styled(
        transcripts,
        cache,
        query,
        opts,
        narrow,
        reranker,
        SnippetStyle::Default,
    )
}

fn run_search_styled(
    transcripts: &[TranscriptRef],
    cache: &Cache,
    query: &str,
    opts: SearchOptions,
    narrow: &Narrow,
    reranker: Option<&dyn Reranker>,
    style: SnippetStyle,
) -> Result<(SearchOutcome, Vec<Option<Loaded>>)> {
    let query = query.trim();
    if query.is_empty() {
        bail!("say what you are looking for: a command, a path, a number, a decision");
    }
    let q_terms = bm25::query_terms(query);
    let (mut slots, mut unread) = load_sessions(transcripts, cache, opts);
    let (bags, locations) = searchable(&slots, narrow.since.as_ref());

    let pool = match reranker {
        Some(_) if opts.limit > 0 => opts.limit.max(fuse::RERANK_POOL),
        _ => opts.limit,
    };
    let session = |&(slot_idx, _): &(usize, usize)| {
        let transcript = &transcripts[slot_idx];
        (transcript.format, transcript.address.session.as_str())
    };
    let matched: Vec<(usize, usize)> = bm25::top_k(&q_terms, &bags, usize::MAX)
        .into_iter()
        .map(|i| locations[i])
        .collect();
    let per = narrow.per_session.unwrap_or(usize::MAX);
    let picks = per_session::cap(&matched, session, per, pool);

    let (chosen, by_words) = match reranker {
        Some(reranker) => {
            let (mut reordered, by_words) = rerank(reranker, query, picks, &mut slots, transcripts);
            reordered.truncate(opts.limit);
            (reordered, by_words)
        }
        None => (picks, None),
    };

    ensure_entries(&mut slots, transcripts, &chosen);
    unread.failed += slots.iter().flatten().filter(|l| l.unreadable).count();

    let chosen: Vec<((usize, usize), usize)> = match narrow.per_session {
        Some(_) => per_session::grouped(&chosen, &matched, session),
        None => chosen.into_iter().map(|pick| (pick, 0)).collect(),
    };
    let hits = hits_of(&chosen, &slots, transcripts, &q_terms, style);
    let outcome = SearchOutcome {
        hits,
        unread,
        by_words,
    };
    Ok((outcome, slots))
}

/// The bag of every loaded entry written `since` (all without it), and
/// where each one is: its slot and its place among the slot's entries.
fn searchable<'a>(
    slots: &'a [Option<Loaded>],
    since: Option<&Since>,
) -> (Vec<&'a Bag>, Vec<(usize, usize)>) {
    let mut bags = Vec::new();
    let mut locations = Vec::new();
    for (slot_idx, slot) in slots.iter().enumerate() {
        let Some(loaded) = slot else { continue };
        for (entry_idx, entry) in loaded.cached.iter().enumerate() {
            if since.is_none_or(|since| since.keeps(&entry.time)) {
                bags.push(&entry.bag);
                locations.push((slot_idx, entry_idx));
            }
        }
    }
    (bags, locations)
}

/// The hit of each chosen entry, with how many more of its session matched.
fn hits_of(
    chosen: &[((usize, usize), usize)],
    slots: &[Option<Loaded>],
    transcripts: &[TranscriptRef],
    q_terms: &[bm25::Term],
    style: SnippetStyle,
) -> Vec<Hit> {
    chosen
        .iter()
        .filter_map(|&((slot_idx, entry_idx), more)| {
            let hit = build_hit_styled(
                &slots[slot_idx],
                &transcripts[slot_idx],
                entry_idx,
                q_terms,
                style,
            )?;
            Some(Hit { more, ..hit })
        })
        .collect()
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

/// `picks` in the order of words and meaning together; where the meaning
/// did not answer, as they were, and why. One alone has no order: nothing is
/// asked of the model, which would be loaded for it.
fn rerank(
    reranker: &dyn Reranker,
    query: &str,
    picks: Vec<(usize, usize)>,
    slots: &mut [Option<Loaded>],
    transcripts: &[TranscriptRef],
) -> (Vec<(usize, usize)>, Option<String>) {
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
    if valid_picks.len() < 2 {
        return (valid_picks, None);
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
            let order = order.into_iter().map(|i| valid_picks[i]).collect();
            (order, None)
        }
        Ok(sims) => {
            let why = format!(
                "reranker returned {} scores for {} entries",
                sims.len(),
                valid_picks.len()
            );
            (valid_picks, Some(why))
        }
        Err(err) => {
            let why = format!("semantic rerank failed ({err:#})");
            (valid_picks, Some(why))
        }
    }
}

pub(super) fn build_hit(
    slot: &Option<Loaded>,
    item: &TranscriptRef,
    entry_idx: usize,
    q_terms: &[bm25::Term],
) -> Option<Hit> {
    build_hit_styled(slot, item, entry_idx, q_terms, SnippetStyle::Default)
}

fn build_hit_styled(
    slot: &Option<Loaded>,
    item: &TranscriptRef,
    entry_idx: usize,
    q_terms: &[bm25::Term],
    style: SnippetStyle,
) -> Option<Hit> {
    let entries = slot.as_ref()?.entries.as_ref()?;
    let entry = entries.get(entry_idx)?;
    let asked = match style {
        SnippetStyle::Compact => None,
        SnippetStyle::Default => match entry.kind {
            EntryKind::User => None,
            EntryKind::Assistant | EntryKind::Tool(_) => entries[..entry_idx]
                .iter()
                .rev()
                .find(|prev| prev.kind == EntryKind::User)
                .map(|prev| render::asked(&prev.text)),
        },
    };
    let snippet = match style {
        SnippetStyle::Compact => render::compact_snippet(&entry.text, q_terms),
        SnippetStyle::Default => render::snippet(&entry.text, q_terms),
    };
    Some(Hit {
        address: item.address.clone(),
        format: item.format,
        number: entry.number,
        time: entry.time.clone(),
        kind: entry.kind.clone(),
        snippet,
        asked,
        more: 0,
    })
}

#[cfg(test)]
mod tests;
