//! The past entries nearest a text, for what is put before an agent unasked:
//! BM25 by the text's most specific terms over the scoped transcripts, and
//! only entries old enough and holding enough of those terms' weight
//! (`bm25::Ranked::cover`), so a text that shares only words found
//! everywhere finds nothing rather than noise.

use std::time::Duration;

use super::bm25::{self, Bag};
use super::cache::Cache;
use super::load::{ensure_entries, load_sessions};
use super::scope::TranscriptRef;
use super::search::{Hit, SearchOptions, build_hit};

/// What is asked of [`nearest`].
#[derive(Debug, Clone)]
pub struct Near {
    /// At most this many entries.
    pub limit: usize,
    /// The text's most specific terms it is searched by (`bm25::specific`).
    pub terms: usize,
    /// The least share of the text's idf an entry must hold.
    pub min_cover: f32,
    /// Only entries written before this minute (`YYYY-MM-DD HH:MM`, UTC).
    pub before: String,
    /// The transcripts read even when not cached, and the time older ones get.
    pub recent: usize,
    pub budget: Duration,
}

/// The entries of `transcripts` nearest `text`, best first.
pub fn nearest(transcripts: &[TranscriptRef], cache: &Cache, text: &str, near: &Near) -> Vec<Hit> {
    let all_terms = bm25::query_terms(text);
    if all_terms.is_empty() {
        return Vec::new();
    }
    let opts = SearchOptions {
        limit: near.limit,
        recent: near.recent,
        budget: near.budget,
    };
    let (mut slots, _) = load_sessions(transcripts, cache, opts);
    let mut bags: Vec<&Bag> = Vec::new();
    let mut locations: Vec<(usize, usize)> = Vec::new();
    for (slot_idx, slot) in slots.iter().enumerate() {
        let Some(loaded) = slot else { continue };
        for (entry_idx, entry) in loaded.cached.iter().enumerate() {
            if entry.time < near.before {
                bags.push(&entry.bag);
                locations.push((slot_idx, entry_idx));
            }
        }
    }
    let q_terms = bm25::specific(&all_terms, &bags, near.terms);
    let ranked = bm25::ranked(&q_terms, &bags);
    let mut order: Vec<usize> = (0..ranked.len())
        .filter(|&i| ranked[i].score > 0.0 && ranked[i].cover >= near.min_cover)
        .collect();
    order.sort_by(|&a, &b| ranked[b].score.total_cmp(&ranked[a].score));
    order.truncate(near.limit);
    let chosen: Vec<(usize, usize)> = order.into_iter().map(|i| locations[i]).collect();
    ensure_entries(&mut slots, transcripts, &chosen);
    chosen
        .into_iter()
        .filter_map(|(slot_idx, entry_idx)| {
            build_hit(
                &slots[slot_idx],
                &transcripts[slot_idx],
                entry_idx,
                &q_terms,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests;
