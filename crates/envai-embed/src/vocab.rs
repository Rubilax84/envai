//! A tokenizer's vocabulary kept flat: the text of all its pieces in one
//! string and their numbers sorted by it. The `tokenizers` crate keeps a
//! hash table for each letter of a tree of them, which for the 250,000
//! pieces of this model took most of a search's memory and time.

use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};

pub struct Vocab {
    text: String,
    /// Where each piece ends in `text`, by its number.
    ends: Vec<u32>,
    scores: Vec<f64>,
    /// The numbers, by the bytes of their pieces and then by themselves.
    sorted: Vec<u32>,
}

/// One piece as the tokenizer's file writes it.
#[derive(Deserialize)]
struct Piece<'a>(#[serde(borrow)] Cow<'a, str>, f64);

impl Vocab {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn piece(&self, id: u32) -> Option<&str> {
        let at = id as usize;
        let end = *self.ends.get(at)?;
        let start = at.checked_sub(1).map_or(0, |before| self.ends[before]);
        Some(&self.text[start as usize..end as usize])
    }

    pub fn score(&self, id: u32) -> f64 {
        self.scores[id as usize]
    }

    pub fn lowest_score(&self) -> f64 {
        self.scores.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// The number of the piece that is `text` whole.
    pub fn id(&self, text: &str) -> Option<u32> {
        if text.is_empty() {
            return self.whole(&(0..self.sorted.len()), 0);
        }
        let longest = self.starts_of(text.as_bytes()).last()?;
        (longest.0 == text.len()).then_some(longest.1)
    }

    /// Every piece `text` starts with, the shortest first: its length in
    /// bytes and its number. The empty piece is none of them.
    pub fn starts_of<'a>(&'a self, text: &'a [u8]) -> impl Iterator<Item = (usize, u32)> + 'a {
        let mut alike = 0..self.sorted.len();
        let narrowed = text.iter().enumerate().map_while(move |(depth, &byte)| {
            alike = self.with_next(&alike, depth, byte);
            (!alike.is_empty()).then(|| (depth + 1, self.whole(&alike, depth + 1)))
        });
        narrowed.filter_map(|(length, id)| Some((length, id?)))
    }

    /// Of the pieces in `alike`, the same in their first `depth` bytes,
    /// those with `byte` next.
    fn with_next(&self, alike: &Range<usize>, depth: usize, byte: u8) -> Range<usize> {
        let next = |id: &u32| self.bytes(*id).get(depth).copied();
        let pieces = &self.sorted[alike.clone()];
        let from = pieces.partition_point(|id| next(id) < Some(byte));
        let to = from + pieces[from..].partition_point(|id| next(id) == Some(byte));
        alike.start + from..alike.start + to
    }

    /// The piece of `alike` that is no longer than the `length` they share.
    /// It sorts first; of one written twice the last number counts.
    fn whole(&self, alike: &Range<usize>, length: usize) -> Option<u32> {
        let pieces = &self.sorted[alike.clone()];
        let same = pieces
            .iter()
            .take_while(|id| self.bytes(**id).len() == length);
        same.last().copied()
    }

    fn bytes(&self, id: u32) -> &[u8] {
        self.piece(id).unwrap_or_default().as_bytes()
    }

    fn push(&mut self, piece: &str, score: f64) -> Result<(), std::num::TryFromIntError> {
        self.text.push_str(piece);
        self.ends.push(u32::try_from(self.text.len())?);
        self.scores.push(score);
        Ok(())
    }

    fn sort(&mut self) {
        let count = u32::try_from(self.len()).unwrap_or(u32::MAX);
        // The first bytes beside each number settle most comparisons
        // without a look into the text.
        let mut keyed: Vec<(u64, u32)> = (0..count).map(|id| (head(self.bytes(id)), id)).collect();
        keyed.sort_unstable_by(|(a_head, a), (b_head, b)| {
            let whole = || self.bytes(*a).cmp(self.bytes(*b)).then(a.cmp(b));
            a_head.cmp(b_head).then_with(whole)
        });
        self.sorted = keyed.into_iter().map(|(_, id)| id).collect();
    }
}

/// The first eight bytes as a number that orders as they do.
fn head(bytes: &[u8]) -> u64 {
    let mut first = [0; 8];
    let length = bytes.len().min(first.len());
    first[..length].copy_from_slice(&bytes[..length]);
    u64::from_be_bytes(first)
}

impl<'de> Deserialize<'de> for Vocab {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_seq(Pieces)
    }
}

/// Reads the pieces one by one, so the file's list is never held as well.
struct Pieces;

impl<'de> Visitor<'de> for Pieces {
    type Value = Vocab;

    fn expecting(&self, to: &mut fmt::Formatter) -> fmt::Result {
        to.write_str("a list of pieces and their scores")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Vocab, A::Error> {
        let mut vocab = Vocab {
            text: String::new(),
            ends: Vec::new(),
            scores: Vec::new(),
            sorted: Vec::new(),
        };
        while let Some(Piece(piece, score)) = list.next_element()? {
            vocab.push(&piece, score).map_err(A::Error::custom)?;
        }
        vocab.sort();
        Ok(vocab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vocab(pieces: &[&str]) -> Vocab {
        let list: Vec<_> = pieces.iter().zip(1i32..).map(|(p, n)| (p, -n)).collect();
        serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap()
    }

    #[test]
    fn a_piece_is_found_by_its_text_and_by_its_number() {
        let pieces = [
            "▁de",
            "a",
            "",
            "ab",
            "abcdefghi",
            "abcdefghj",
            "a\0",
            "\"é\"",
        ];
        let vocab = vocab(&pieces);
        assert_eq!(vocab.len(), pieces.len());
        for (id, piece) in (0..).zip(pieces) {
            assert_eq!(vocab.id(piece), Some(id), "{piece:?}");
            assert_eq!(vocab.piece(id), Some(piece));
            assert_eq!(vocab.score(id), -f64::from(id + 1));
        }
        for none in ["b", "abc", "abcdefgh", "abcdefghij", "▁", "z"] {
            assert_eq!(vocab.id(none), None, "{none:?}");
        }
        assert_eq!(vocab.piece(pieces.len() as u32), None);
        assert_eq!(vocab.lowest_score(), -8.0);
    }

    #[test]
    fn the_pieces_a_text_starts_with_are_told_the_shortest_first() {
        let vocab = vocab(&["abcd", "b", "a", "", "ab", "abd"]);
        let starts = |text: &str| vocab.starts_of(text.as_bytes()).collect::<Vec<_>>();
        assert_eq!(starts("abcde"), [(1, 2), (2, 4), (4, 0)]);
        assert_eq!(starts("abc"), [(1, 2), (2, 4)]);
        assert_eq!(starts("b"), [(1, 1)]);
        assert_eq!(starts("c"), []);
        assert_eq!(starts(""), []);
    }

    #[test]
    fn of_a_piece_written_twice_the_last_counts() {
        let vocab = vocab(&["x", "a", "a", "ab"]);
        assert_eq!(vocab.id("a"), Some(2));
        assert_eq!(vocab.starts_of(b"ab").collect::<Vec<_>>(), [(1, 2), (2, 3)]);
    }

    #[test]
    fn an_empty_list_holds_nothing_and_a_wrong_one_is_refused() {
        let none = vocab(&[]);
        assert_eq!((none.len(), none.id("a"), none.id("")), (0, None, None));
        for wrong in [r#"{"a":1}"#, r#"[["a"]]"#, r#"[["a","b"]]"#] {
            assert!(serde_json::from_str::<Vocab>(wrong).is_err(), "{wrong}");
        }
    }
}
