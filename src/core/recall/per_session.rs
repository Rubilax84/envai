//! One session's hits together, and no more than a few of them, so that one
//! chatty session cannot fill the whole top: `cap` keeps at most `per` hits
//! of each session in rank order, `grouped` brings each session's hits under
//! its best one and counts what the cap left out on the last of them. A
//! session is told by `key`; a subagent's transcript is its parent's session.

use std::collections::HashMap;
use std::hash::Hash;

/// The first `take` of `order` (best first) with at most `per` of any session.
pub(super) fn cap<P: Copy, K: Eq + Hash>(
    order: &[P],
    key: impl Fn(&P) -> K,
    per: usize,
    take: usize,
) -> Vec<P> {
    let mut seen: HashMap<K, usize> = HashMap::new();
    let mut kept = Vec::with_capacity(take.min(order.len()));
    for pick in order {
        if kept.len() == take {
            break;
        }
        let count = seen.entry(key(pick)).or_default();
        if *count < per {
            *count += 1;
            kept.push(*pick);
        }
    }
    kept
}

/// `picks` with each session's under the first of them, in rank order
/// otherwise, each with how many of `all` (every match, best first) of its
/// session were left out: a number on a session's last pick, 0 on the rest.
pub(super) fn grouped<P: Copy, K: Eq + Hash>(
    picks: &[P],
    all: &[P],
    key: impl Fn(&P) -> K,
) -> Vec<(P, usize)> {
    // Index only the sessions we display, in order of their first pick.
    let mut positions = HashMap::new();
    let mut sessions: Vec<(Vec<P>, usize)> = Vec::new();
    for pick in picks {
        let index = *positions.entry(key(pick)).or_insert_with(|| {
            sessions.push((Vec::new(), 0));
            sessions.len() - 1
        });
        sessions[index].0.push(*pick);
    }
    for pick in all {
        if let Some(&index) = positions.get(&key(pick)) {
            sessions[index].1 += 1;
        }
    }
    let mut out = Vec::with_capacity(picks.len());
    for (group, matched) in sessions {
        let more = matched.saturating_sub(group.len());
        let last = group.len() - 1;
        out.extend(
            group
                .into_iter()
                .enumerate()
                .map(|(at, pick)| (pick, if at == last { more } else { 0 })),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pick is (session, rank).
    fn session(pick: &(char, u8)) -> char {
        pick.0
    }

    const ORDER: [(char, u8); 7] = [
        ('a', 1),
        ('a', 2),
        ('a', 3),
        ('b', 4),
        ('a', 5),
        ('c', 6),
        ('b', 7),
    ];

    #[test]
    fn the_cap_keeps_at_most_per_of_a_session_and_fills_up_from_the_others() {
        assert_eq!(
            cap(&ORDER, session, 2, 4),
            [('a', 1), ('a', 2), ('b', 4), ('c', 6)]
        );
        assert_eq!(cap(&ORDER, session, 1, 10), [('a', 1), ('b', 4), ('c', 6)]);
        assert_eq!(cap(&ORDER, session, usize::MAX, 3), ORDER[..3]);
        assert_eq!(cap(&ORDER, session, 2, 0), []);
        assert_eq!(cap(&ORDER, session, 0, 5), []);
    }

    #[test]
    fn a_session_s_hits_come_together_under_its_best_and_its_last_counts_the_rest() {
        let picks = cap(&ORDER, session, 2, 5);
        assert_eq!(
            grouped(&picks, &ORDER, session),
            [
                (('a', 1), 0),
                (('a', 2), 2),
                (('b', 4), 0),
                (('b', 7), 0),
                (('c', 6), 0),
            ]
        );
    }

    #[test]
    fn nothing_left_out_counts_nothing_and_no_picks_is_empty() {
        assert_eq!(
            grouped(&ORDER[3..4], &ORDER[3..4], session),
            [(('b', 4), 0)]
        );
        assert_eq!(grouped(&[], &ORDER, session), []);
        let unmatched = grouped(&[('z', 9)], &ORDER, session);
        assert_eq!(unmatched, [(('z', 9), 0)], "a pick of no match counts none");
    }
}
