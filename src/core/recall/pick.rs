//! Which entries of one transcript a `--show` address asks for, the part
//! after its `#`: one entry (`#12`), a span of them (`#480-489`) or the
//! last few (`#-10`). Numbers are 1-based, as hits print them.

use std::fmt;
use std::ops::RangeInclusive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    One(usize),
    Span(usize, usize),
    Last(usize),
}

/// The entries a pick finds in a transcript, and the part of it that names
/// entries the transcript does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub found: RangeInclusive<usize>,
    pub missing: Option<Pick>,
}

impl Pick {
    /// `12`, `480-489` or `-10`; none for anything else, a zero, or a span
    /// that runs backwards.
    pub fn parse(raw: &str) -> Option<Self> {
        if let Some(count) = raw.strip_prefix('-') {
            return positive(count).map(Pick::Last);
        }
        match raw.split_once('-') {
            Some((first, last)) => {
                let (first, last) = (positive(first)?, positive(last)?);
                (first <= last).then_some(Pick::Span(first, last))
            }
            None => positive(raw).map(Pick::One),
        }
    }

    /// The numbers of the entries this pick finds among `len`, and what it
    /// asks for past them. The last few of a shorter transcript are all of
    /// it, nothing missing: a tail asks for at most that many.
    pub fn among(self, len: usize) -> Picked {
        match self {
            Pick::One(n) | Pick::Span(n, _) if n > len => Picked {
                found: empty(),
                missing: Some(self),
            },
            Pick::One(n) => Picked {
                found: n..=n,
                missing: None,
            },
            Pick::Span(first, last) => Picked {
                found: first..=last.min(len),
                missing: (last > len).then(|| shorter(len + 1, last)),
            },
            Pick::Last(count) => Picked {
                found: len.saturating_sub(count) + 1..=len,
                missing: None,
            },
        }
    }
}

impl fmt::Display for Pick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Pick::One(n) => write!(f, "#{n}"),
            Pick::Span(first, last) => write!(f, "#{first}-{last}"),
            Pick::Last(count) => write!(f, "#-{count}"),
        }
    }
}

/// Digits alone (`usize` would take a `+` too), one or more.
fn positive(raw: &str) -> Option<usize> {
    let digits = !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit());
    digits
        .then(|| raw.parse().ok())
        .flatten()
        .filter(|&n| n >= 1)
}

/// `first..=last` as a pick: one entry when they meet.
fn shorter(first: usize, last: usize) -> Pick {
    match first == last {
        true => Pick::One(first),
        false => Pick::Span(first, last),
    }
}

#[allow(clippy::reversed_empty_ranges)]
fn empty() -> RangeInclusive<usize> {
    1..=0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pick_is_one_number_a_span_or_a_tail_and_nothing_else() {
        assert_eq!(Pick::parse("12"), Some(Pick::One(12)));
        assert_eq!(Pick::parse("480-489"), Some(Pick::Span(480, 489)));
        assert_eq!(Pick::parse("7-7"), Some(Pick::Span(7, 7)));
        assert_eq!(Pick::parse("-10"), Some(Pick::Last(10)));
        for bad in [
            "", "0", "-0", "-", "a", "3-", "-3-4", "5-4", "0-4", "4-x", "1-2-3", "+3", "--2",
        ] {
            assert_eq!(Pick::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_pick_finds_what_exists_and_names_what_does_not() {
        let among = |pick, len| {
            let Picked { found, missing } = Pick::among(pick, len);
            (found.collect::<Vec<_>>(), missing.map(|m| m.to_string()))
        };
        assert_eq!(among(Pick::One(3), 5), (vec![3], None));
        assert_eq!(among(Pick::One(5), 5), (vec![5], None));
        assert_eq!(among(Pick::One(6), 5), (vec![], Some("#6".into())));
        assert_eq!(among(Pick::Span(2, 4), 5), (vec![2, 3, 4], None));
        assert_eq!(among(Pick::Span(4, 5), 5), (vec![4, 5], None));
        assert_eq!(among(Pick::Span(4, 6), 5), (vec![4, 5], Some("#6".into())));
        assert_eq!(
            among(Pick::Span(4, 9), 5),
            (vec![4, 5], Some("#6-9".into()))
        );
        assert_eq!(among(Pick::Span(6, 9), 5), (vec![], Some("#6-9".into())));
        assert_eq!(among(Pick::Span(8, 9), 5), (vec![], Some("#8-9".into())));
        assert_eq!(among(Pick::Last(2), 5), (vec![4, 5], None));
        assert_eq!(among(Pick::Last(5), 5), (vec![1, 2, 3, 4, 5], None));
        assert_eq!(among(Pick::Last(9), 5), (vec![1, 2, 3, 4, 5], None));
        assert_eq!(among(Pick::Last(3), 0), (vec![], None));
    }
}
