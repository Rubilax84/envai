//! Which pool entries a prompt's terms put back. Never cut on a rank: a
//! rank's gaps are fixed by position, not by how well an entry matches.
//! The cut is on `cover`, the share of the terms' weight an entry holds
//! (`bm25::Ranked`): an absolute floor, and a margin to the best match.
//! Recency only orders, it never cuts: a constraint decided early can be
//! the one needed now, so a fresher entry wins a near tie and an exact old
//! one still passes. An entry already put back since the compaction, or one
//! that adds no term the entries above it did not already hold, is left out.

use crate::core::recall::bm25::{self, Bag, Term};

/// The least share of the prompt terms' weight an entry must hold. A step
/// above the subagent start's 0.45 (`subagent_start::MIN_COVER`), measured
/// across sessions: within one session the work's own words are everywhere,
/// so a chance match holds more of a prompt than it would across a history.
pub(super) const MIN_COVER: f32 = 0.5;
/// An entry holding less than this share of the best match's cover is a
/// weaker reading of the same prompt (the design review's 0.70).
pub(super) const MIN_RATIO: f32 = 0.70;
/// The recency factor of the session's first entry; its last is 1.0.
pub(super) const RECENCY_FLOOR: f32 = 0.85;
/// At most this many entries a prompt; the byte cap may show fewer.
pub(super) const MAX_PICKS: usize = 3;
/// How many of the best-ordered matches are judged (and logged).
pub(super) const JUDGED: usize = 8;

/// Why a judged entry was or was not put back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Picked,
    /// Put back earlier since the compaction.
    Seen,
    BelowFloor,
    /// Under [`MIN_RATIO`] of the best match.
    Margin,
    /// Holds no prompt term the entries above it did not.
    NoNewTerm,
    /// Past [`MAX_PICKS`].
    Full,
}

impl Verdict {
    pub(super) fn word(self) -> &'static str {
        match self {
            Verdict::Picked => "shown",
            Verdict::Seen => "seen",
            Verdict::BelowFloor => "floor",
            Verdict::Margin => "margin",
            Verdict::NoNewTerm => "no-new-term",
            Verdict::Full => "full",
        }
    }
}

/// One judged entry: its index in the pool, its cover and its cover over
/// the best match's.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Judged {
    pub index: usize,
    pub cover: f32,
    pub ratio: f32,
    pub verdict: Verdict,
}

/// What the pool is: each entry's bag and number, whether it may be put
/// back at all (a tool's or a tainted entry only weighs its words), the
/// entries before the compaction (`limit`), and whether a number was put
/// back already.
pub(super) struct Candidates<'a> {
    pub bags: &'a [&'a Bag],
    pub numbers: &'a [usize],
    pub eligible: &'a [bool],
    pub limit: usize,
    pub seen: &'a dyn Fn(usize) -> bool,
}

/// The best-ordered matches of `query`, each judged, best first.
pub(super) fn choose(query: &[Term], pool: &Candidates<'_>) -> Vec<Judged> {
    let ranked = bm25::ranked(query, pool.bags);
    let matched: Vec<usize> = (0..ranked.len())
        .filter(|&i| pool.eligible[i] && ranked[i].score > 0.0)
        .collect();
    let best = matched
        .iter()
        .map(|&i| ranked[i].cover)
        .fold(0.0_f32, f32::max);
    if best <= 0.0 {
        return Vec::new();
    }
    let key = |i: usize| ranked[i].cover * recency(pool.numbers[i], pool.limit);
    let mut order = matched;
    order.sort_by(|&a, &b| {
        key(b)
            .total_cmp(&key(a))
            .then(ranked[b].score.total_cmp(&ranked[a].score))
    });
    order.truncate(JUDGED);

    let mut held: Vec<Term> = Vec::new();
    let mut picked = 0;
    order
        .into_iter()
        .map(|index| {
            let cover = ranked[index].cover;
            let ratio = cover / best;
            let terms = held_terms(query, pool.bags[index]);
            let verdict = if (pool.seen)(pool.numbers[index]) {
                Verdict::Seen
            } else if cover < MIN_COVER {
                Verdict::BelowFloor
            } else if ratio < MIN_RATIO {
                Verdict::Margin
            } else if terms.iter().all(|term| held.contains(term)) {
                Verdict::NoNewTerm
            } else if picked >= MAX_PICKS {
                Verdict::Full
            } else {
                picked += 1;
                Verdict::Picked
            };
            if matches!(verdict, Verdict::Picked | Verdict::Seen) {
                held.extend(terms);
            }
            Judged {
                index,
                cover,
                ratio,
                verdict,
            }
        })
        .collect()
}

/// From [`RECENCY_FLOOR`] for the first entry to 1.0 for the last.
fn recency(number: usize, limit: usize) -> f32 {
    let at = number.min(limit) as f32 / limit.max(1) as f32;
    RECENCY_FLOOR + (1.0 - RECENCY_FLOOR) * at
}

/// The terms of `query` that `bag` holds.
fn held_terms(query: &[Term], bag: &Bag) -> Vec<Term> {
    query
        .iter()
        .copied()
        .filter(|&term| bag.count(term) > 0)
        .collect()
}

#[cfg(test)]
mod tests;
