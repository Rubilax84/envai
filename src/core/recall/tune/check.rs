//! Whether the tuned model is better: recall@5 on the held-out pairs, each
//! model through the Core ML package recall would load, and a swap only when
//! the new one wins by a clear margin.

// recall@5 is measured only where a model runs: the Mac, and the tests.
#[cfg(any(target_os = "macos", test))]
use {super::pairs::Pair, crate::core::recall::semantic::Embed, anyhow::Result};

pub const RECALL_AT: usize = 5;
/// About two standard errors of recall@5 on 2,000 held-out pairs near 0.3:
/// less could be chance, and every swap costs re-embedding the cache.
pub const MIN_GAIN: f64 = 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Swap,
    Keep,
}

pub fn verdict(old: f64, new: f64) -> Verdict {
    if new >= old + MIN_GAIN {
        Verdict::Swap
    } else {
        Verdict::Keep
    }
}

/// The share of questions whose own answer is among the `RECALL_AT` passages
/// nearest to it, out of every held-out answer.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn recall_at(model: &impl Embed, pairs: &[Pair]) -> Result<f64> {
    if pairs.is_empty() {
        return Ok(0.0);
    }
    let queries = pairs
        .iter()
        .map(|pair| model.query(&pair.q))
        .collect::<Result<Vec<_>>>()?;
    let passages = pairs
        .iter()
        .map(|pair| model.passage(&pair.p))
        .collect::<Result<Vec<_>>>()?;
    let found = queries
        .iter()
        .enumerate()
        .filter(|&(i, query)| {
            let own = dot(query, &passages[i]);
            let closer = passages.iter().filter(|p| dot(query, p) > own).count();
            closer < RECALL_AT
        })
        .count();
    Ok(found as f64 / pairs.len() as f64)
}

#[cfg(any(target_os = "macos", test))]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vector per text from a table: the test decides who is near whom.
    struct Table(Vec<(&'static str, [f32; 2])>);

    impl Embed for Table {
        fn query(&self, text: &str) -> Result<Vec<f32>> {
            self.passage(text)
        }
        fn passage(&self, text: &str) -> Result<Vec<f32>> {
            let found = self
                .0
                .iter()
                .find(|(t, _)| *t == text)
                .expect("a text of the table");
            Ok(found.1.to_vec())
        }
    }

    fn pair(q: &str, p: &str) -> Pair {
        Pair {
            q: q.into(),
            p: p.into(),
        }
    }

    #[test]
    fn recall_counts_answers_within_the_nearest_five() {
        // q0's answer is nearest; q1's answer has exactly five passages closer, one too many.
        let mut table = vec![
            ("q0", [1.0, 0.0]),
            ("a0", [1.0, 0.0]),
            ("q1", [0.0, 1.0]),
            ("a1", [-1.0, 0.0]),
        ];
        let mut pairs = vec![pair("q0", "a0"), pair("q1", "a1")];
        const NEAR_Q1: [(&str, &str); 5] = [
            ("x0", "y0"),
            ("x1", "y1"),
            ("x2", "y2"),
            ("x3", "y3"),
            ("x4", "y4"),
        ];
        for (q, p) in NEAR_Q1 {
            table.push((q, [1.0, 0.0]));
            table.push((p, [0.0, 1.0]));
            pairs.push(pair(q, p));
        }
        let recall = recall_at(&Table(table), &pairs).unwrap();
        // q0 finds a0 (nothing is closer); q1 has the five y* closer than a1; each x* has a0 only.
        assert!((recall - 6.0 / 7.0).abs() < 1e-9, "{recall}");
        assert_eq!(recall_at(&Table(vec![]), &[]).unwrap(), 0.0);
    }

    #[test]
    fn only_a_clear_gain_swaps() {
        assert_eq!(verdict(0.20, 0.39), Verdict::Swap);
        assert_eq!(verdict(0.20, 0.20 + MIN_GAIN), Verdict::Swap);
        assert_eq!(verdict(0.20, 0.21), Verdict::Keep);
        assert_eq!(verdict(0.30, 0.25), Verdict::Keep);
    }
}
