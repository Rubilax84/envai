use super::*;
use crate::core::recall::bm25::{WEIGHT_USER, query_terms};

const FILLERS: usize = 10;

/// `texts` numbered 1.. then fillers that hold none of the query's words;
/// the pool's `limit` is their count. A text starting with `tool:` only
/// weighs its words, as a tool's or a tainted entry does.
fn judge(texts: &[&str], query: &str, seen: &[usize]) -> Vec<(usize, Verdict)> {
    judge_at(texts, &(1..=texts.len()).collect::<Vec<_>>(), query, seen)
}

fn judge_at(
    texts: &[&str],
    numbers: &[usize],
    query: &str,
    seen: &[usize],
) -> Vec<(usize, Verdict)> {
    let filler: Vec<String> = (0..FILLERS).map(|i| format!("filler{i} words")).collect();
    let bags: Vec<Bag> = texts
        .iter()
        .copied()
        .chain(filler.iter().map(String::as_str))
        .map(|text| Bag::from_weighted(&[(text, WEIGHT_USER)]))
        .collect();
    let refs: Vec<&Bag> = bags.iter().collect();
    let mut all_numbers = numbers.to_vec();
    let top = numbers.iter().copied().max().unwrap_or(0);
    all_numbers.extend((1..=FILLERS).map(|i| top + i));
    let is_seen = |n: usize| seen.contains(&n);
    let eligible: Vec<bool> = texts
        .iter()
        .map(|text| !text.starts_with("tool:"))
        .chain(filler.iter().map(|_| true))
        .collect();
    let pool = Candidates {
        bags: &refs,
        numbers: &all_numbers,
        eligible: &eligible,
        limit: top + FILLERS,
        seen: &is_seen,
    };
    choose(&query_terms(query), &pool)
        .into_iter()
        .map(|judged| (all_numbers[judged.index], judged.verdict))
        .collect()
}

#[test]
fn an_entry_under_the_floor_is_not_put_back() {
    let judged = judge(&["alpha only here"], "alpha beta gamma", &[]);
    assert_eq!(judged, [(1, Verdict::BelowFloor)]);
}

#[test]
fn an_entry_under_the_margin_to_the_best_is_dropped() {
    let judged = judge(&["alpha beta gamma", "alpha beta"], "alpha beta gamma", &[]);
    assert_eq!(judged, [(1, Verdict::Picked), (2, Verdict::Margin)]);
}

#[test]
fn an_entry_adding_no_new_term_is_dropped() {
    let judged = judge(
        &["alpha beta gamma", "gamma beta alpha again"],
        "alpha beta gamma",
        &[],
    );
    assert_eq!(judged[1].1, Verdict::NoNewTerm, "{judged:?}");
}

#[test]
fn an_entry_already_shown_is_not_shown_again_and_covers_its_terms() {
    let judged = judge(
        &["alpha beta gamma", "alpha beta gamma too"],
        "alpha beta gamma",
        &[2],
    );
    assert_eq!(judged, [(2, Verdict::Seen), (1, Verdict::NoNewTerm)]);
}

#[test]
fn recency_breaks_a_tie_and_never_cuts_an_old_exact_hit() {
    let judged = judge_at(
        &["alpha beta gamma", "alpha beta gamma"],
        &[1, 9],
        "alpha beta gamma",
        &[],
    );
    assert_eq!(
        judged[0],
        (9, Verdict::Picked),
        "the fresher of two equals first"
    );
    let judged = judge_at(
        &["alpha beta gamma delta", "alpha beta gamma"],
        &[1, 9],
        "alpha beta gamma delta",
        &[],
    );
    assert_eq!(
        judged[0],
        (1, Verdict::Picked),
        "an old exact hit still leads"
    );
}

#[test]
fn at_most_max_picks_entries_are_put_back() {
    let base = "b1 b2 b3 b4 b5 b6";
    let texts: Vec<String> = (1..=MAX_PICKS + 1)
        .map(|k| format!("{base} u{k}"))
        .collect();
    let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
    let query = format!("{base} u1 u2 u3 u4");
    let judged = judge(&refs, &query, &[]);
    let picked = judged.iter().filter(|j| j.1 == Verdict::Picked).count();
    assert_eq!(picked, MAX_PICKS, "{judged:?}");
    assert_eq!(judged.last().unwrap().1, Verdict::Full, "{judged:?}");
}

#[test]
fn nothing_matched_is_nothing_judged() {
    assert!(judge(&["unrelated"], "alpha beta gamma", &[]).is_empty());
    assert_eq!(recency(0, 0), RECENCY_FLOOR);
    assert_eq!(recency(10, 10), 1.0);
}

#[test]
fn an_entry_that_may_not_come_back_is_neither_judged_nor_the_leader() {
    let judged = judge(
        &["tool: alpha beta gamma delta", "alpha beta gamma"],
        "alpha beta gamma delta",
        &[],
    );
    assert_eq!(
        judged,
        [(2, Verdict::Picked)],
        "the tool's text would lead and push 2 under the margin"
    );
}
