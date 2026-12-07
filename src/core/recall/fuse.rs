//! Blends semantic similarity with BM25 rank into a final ordering.

pub const MEANING_WEIGHT: f32 = 0.25;
pub const RERANK_POOL: usize = 100;

/// Element `i` of `similarities` is the entry at 0-based BM25 rank `i`.
///
/// Scores each entry as `(s_i - mean) / std - weight * ln(1 + i)` and returns
/// indices sorted by score descending, keeping BM25 order on ties. Falls back
/// to `0..n` when `std` is 0 or non-finite, or any input is non-finite.
pub fn fuse(similarities: &[f32], weight: f32) -> Vec<usize> {
    let n = similarities.len();
    let identity = || (0..n).collect::<Vec<usize>>();
    if n <= 1 || !weight.is_finite() || similarities.iter().any(|s| !s.is_finite()) {
        return identity();
    }

    let mean = similarities.iter().map(|&s| f64::from(s)).sum::<f64>() / n as f64;
    let variance = similarities
        .iter()
        .map(|&s| {
            let d = f64::from(s) - mean;
            d * d
        })
        .sum::<f64>()
        / n as f64;
    let std = variance.sqrt();
    if std == 0.0 || !std.is_finite() {
        return identity();
    }

    let weight = f64::from(weight);
    let scores: Vec<f64> = similarities
        .iter()
        .enumerate()
        .map(|(i, &s)| (f64::from(s) - mean) / std - weight * ((1 + i) as f64).ln())
        .collect();
    if scores.iter().any(|s| !s.is_finite()) {
        return identity();
    }

    let mut order = identity();
    order.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]).then_with(|| a.cmp(&b)));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_single_return_identity() {
        assert_eq!(fuse(&[], MEANING_WEIGHT), Vec::<usize>::new());
        assert_eq!(fuse(&[0.7], MEANING_WEIGHT), vec![0]);
    }

    #[test]
    fn zero_weight_is_pure_meaning_order_with_stable_ties() {
        let sims = [0.2, 0.9, 0.5, 0.9, 0.1];
        assert_eq!(fuse(&sims, 0.0), vec![1, 3, 2, 0, 4]);
    }

    #[test]
    fn huge_weight_keeps_bm25_order() {
        let sims = [0.1, 0.5, 0.9, 0.99];
        assert_eq!(fuse(&sims, 100.0), vec![0, 1, 2, 3]);
    }

    #[test]
    fn constant_or_non_finite_falls_back_to_bm25_order() {
        assert_eq!(fuse(&[0.5, 0.5, 0.5], MEANING_WEIGHT), vec![0, 1, 2]);
        assert_eq!(fuse(&[0.2, f32::NAN, 0.9], MEANING_WEIGHT), vec![0, 1, 2]);
        assert_eq!(
            fuse(&[0.2, f32::INFINITY, 0.9], MEANING_WEIGHT),
            vec![0, 1, 2]
        );
        assert_eq!(fuse(&[0.2, 0.9], f32::NAN), vec![0, 1]);
    }

    #[test]
    fn meaning_weight_lifts_strong_semantic_hit_past_top_bm25() {
        // Rank 5 has a clearly stronger similarity than ranks 0..4.
        let sims = [0.40, 0.35, 0.30, 0.25, 0.20, 0.95];
        let order = fuse(&sims, MEANING_WEIGHT);
        assert_eq!(order[0], 5);
    }
}
