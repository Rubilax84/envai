//! Weighted BM25 (BM25F-style) over hashed term bags. Weights are stored in
//! half-units (`× 2`) so every field weight is exact as an integer:
//! user = 2.0 (4), assistant = 1.5 (3), tool input = 1.0 (2), tool result = 0.5 (1).

use super::words::words;

const K1: f32 = 1.2;
const B: f32 = 0.75;
const COVERAGE_POWER: f32 = 1.0;

pub const WEIGHT_USER: u16 = 4;
pub const WEIGHT_ASSISTANT: u16 = 3;
pub const WEIGHT_TOOL_INPUT: u16 = 2;
pub const WEIGHT_TOOL_RESULT: u16 = 1;

/// A word as a 32-bit FNV-1a hash.
pub type Term = u32;

pub fn term(word: &str) -> Term {
    word.bytes().fold(0x811c_9dc5, |hash, byte| {
        (hash ^ Term::from(byte)).wrapping_mul(0x0100_0193)
    })
}

/// Distinct hashed terms of `text`, sorted.
pub fn query_terms(text: &str) -> Vec<Term> {
    let mut terms: Vec<Term> = words(text).iter().map(|word| term(word)).collect();
    terms.sort_unstable();
    terms.dedup();
    terms
}

/// One entry's weighted terms, sorted strictly by term, plus its total
/// weighted length (both in half-units).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bag {
    pub weighted_len: u32,
    pub counts: Vec<(Term, u16)>,
}

impl Bag {
    pub fn from_weighted(parts: &[(&str, u16)]) -> Self {
        let mut raw: Vec<(Term, u16)> = Vec::new();
        let mut weighted_len: u32 = 0;
        for &(text, weight) in parts {
            if weight == 0 {
                continue;
            }
            for word in words(text) {
                raw.push((term(&word), weight));
                weighted_len = weighted_len.saturating_add(u32::from(weight));
            }
        }
        raw.sort_unstable_by_key(|&(t, _)| t);
        let mut counts: Vec<(Term, u16)> = Vec::new();
        for (t, w) in raw {
            match counts.last_mut() {
                Some((last, count)) if *last == t => *count = count.saturating_add(w),
                _ => counts.push((t, w)),
            }
        }
        Self {
            weighted_len,
            counts,
        }
    }

    /// Weighted frequency in half-units.
    pub fn count(&self, target: Term) -> u16 {
        self.counts
            .binary_search_by_key(&target, |&(t, _)| t)
            .map_or(0, |i| self.counts[i].1)
    }
}

/// One BM25 score per bag, in order; 0 when no query term matches or query is empty.
pub fn scores(query: &[Term], bags: &[&Bag]) -> Vec<f32> {
    if query.is_empty() || bags.is_empty() {
        return vec![0.0; bags.len()];
    }
    let counts: Vec<u16> = bags
        .iter()
        .flat_map(|bag| query.iter().map(move |&t| bag.count(t)))
        .collect();
    let n = bags.len() as f32;
    let idf: Vec<f32> = (0..query.len())
        .map(|q| {
            let df = counts
                .iter()
                .skip(q)
                .step_by(query.len())
                .filter(|&&c| c > 0)
                .count() as f32;
            (1.0 + (n - df + 0.5) / (df + 0.5)).ln()
        })
        .collect();
    let lengths: Vec<f32> = bags
        .iter()
        .map(|bag| bag.weighted_len as f32 * 0.5)
        .collect();
    let average = (lengths.iter().sum::<f32>() / n).max(1.0);
    let total = query.len() as f32;
    lengths
        .iter()
        .zip(counts.chunks_exact(query.len()))
        .map(|(&length, row)| {
            let norm = K1 * (1.0 - B + B * length / average);
            let mut score = 0.0_f32;
            let mut matched = 0_usize;
            for (&count, &idf) in row.iter().zip(&idf) {
                if count > 0 {
                    matched += 1;
                    let tf = f32::from(count) * 0.5;
                    score += idf * tf * (K1 + 1.0) / (tf + norm);
                }
            }
            if matched == 0 {
                return 0.0;
            }
            score * (matched as f32 / total).powf(COVERAGE_POWER)
        })
        .collect()
}

/// Indices of up to `limit` positive-scoring bags, highest score first.
pub fn top_k(query: &[Term], bags: &[&Bag], limit: usize) -> Vec<usize> {
    let scores = scores(query, bags);
    let mut order: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] > 0.0).collect();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    order.truncate(limit);
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_entry_outranks_tool_result_with_same_words() {
        let user = Bag::from_weighted(&[("deploy migration timeout", WEIGHT_USER)]);
        let result = Bag::from_weighted(&[("deploy migration timeout", WEIGHT_TOOL_RESULT)]);
        let filler = Bag::from_weighted(&[("unrelated other text", WEIGHT_ASSISTANT)]);
        let q = query_terms("migration");
        let s = scores(&q, &[&result, &user, &filler]);
        assert!(
            s[1] > s[0],
            "user ({}) must outrank tool result ({})",
            s[1],
            s[0]
        );
        assert_eq!(s[2], 0.0);
    }

    #[test]
    fn empty_query_or_docs_returns_zeroes() {
        let bag = Bag::from_weighted(&[("hello world", WEIGHT_USER)]);
        assert_eq!(scores(&[], &[&bag]), [0.0]);
        assert!(scores(&query_terms("hello"), &[]).is_empty());
    }

    #[test]
    fn query_coverage_favors_more_distinct_terms_and_leaves_single_term_unchanged() {
        let two_words = Bag::from_weighted(&[("alpha beta pad", WEIGHT_USER)]);
        let one_rare_thrice = Bag::from_weighted(&[("gamma gamma gamma", WEIGHT_USER)]);
        let common_a = Bag::from_weighted(&[("alpha beta filler", WEIGHT_USER)]);
        let common_b = Bag::from_weighted(&[("alpha beta filler", WEIGHT_USER)]);
        let neutral_a = Bag::from_weighted(&[("delta epsilon zeta", WEIGHT_USER)]);
        let neutral_b = Bag::from_weighted(&[("delta epsilon zeta", WEIGHT_USER)]);
        let bags = [
            &two_words,
            &one_rare_thrice,
            &common_a,
            &common_b,
            &neutral_a,
            &neutral_b,
        ];

        let multi = scores(&query_terms("alpha beta gamma"), &bags);
        assert!(
            multi[0] > multi[1],
            "two-of-three terms ({}) must outrank one rare term repeated thrice ({})",
            multi[0],
            multi[1]
        );
        assert_eq!(multi[4], 0.0);

        let single = scores(&query_terms("alpha"), &bags);
        let idf = (1.0_f32 + (6.0 - 3.0 + 0.5) / (3.0 + 0.5)).ln();
        let expected = idf * 2.0 * (K1 + 1.0) / (2.0 + K1);
        assert!(
            (single[0] - expected).abs() < 1e-5,
            "single-word query score ({}) must match plain BM25 ({})",
            single[0],
            expected
        );
        assert_eq!(single[1], 0.0);
    }
}
