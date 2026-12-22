//! The model of a unigram tokenizer over a flat vocabulary (`vocab`): cuts
//! a text into the pieces whose scores sum highest, exactly as the
//! `tokenizers` crate does. That crate still does all around it: it
//! normalises the text, cuts it into words and adds the special tokens.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde::de::{Deserializer, Error};
use tokenizers::models::unigram::UnigramTrainer;
use tokenizers::{Model, Result, Token};

use crate::vocab::Vocab;

/// How much worse than the worst piece a letter no piece holds is.
const UNKNOWN_PENALTY: f64 = 10.0;

pub struct Unigram {
    vocab: Vocab,
    /// The number given to what no piece holds.
    unknown: u32,
    unknown_score: f64,
}

/// The model as the tokenizer's file writes it.
#[derive(Deserialize)]
struct Written {
    r#type: String,
    vocab: Vocab,
    unk_id: u32,
    #[serde(default)]
    byte_fallback: bool,
}

impl<'de> Deserialize<'de> for Unigram {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let written = Written::deserialize(deserializer)?;
        if written.r#type != "Unigram" || written.byte_fallback {
            return Err(D::Error::custom("not a tokenizer of the kind envai reads"));
        }
        if written.unk_id as usize >= written.vocab.len() {
            return Err(D::Error::custom(
                "the unknown piece is not in the vocabulary",
            ));
        }
        Ok(Self {
            unknown: written.unk_id,
            unknown_score: written.vocab.lowest_score() - UNKNOWN_PENALTY,
            vocab: written.vocab,
        })
    }
}

/// The best way found to cut a text up to one place.
#[derive(Clone, Copy)]
struct Best {
    score: f64,
    /// Where its last piece starts, and that piece.
    from: usize,
    piece: u32,
}

/// Keeps the better of the two; of equals, the one found first.
fn improve(best: &mut Option<Best>, new: Best) {
    if best.is_none_or(|best| new.score > best.score) {
        *best = Some(new);
    }
}

impl Unigram {
    /// The best way to cut `text` up to each of its bytes.
    fn paths(&self, text: &str) -> Vec<Option<Best>> {
        let mut paths: Vec<Option<Best>> = vec![None; text.len() + 1];
        for (from, letter) in text.char_indices() {
            let so_far = paths[from].map_or(0.0, |best| best.score);
            for (length, piece) in self.vocab.starts_of(&text.as_bytes()[from..]) {
                let score = self.vocab.score(piece) + so_far;
                improve(&mut paths[from + length], Best { score, from, piece });
            }
            // Worse than any piece, so it stays only where the letter is none.
            let unknown = Best {
                score: self.unknown_score + so_far,
                from,
                piece: self.unknown,
            };
            improve(&mut paths[from + letter.len_utf8()], unknown);
        }
        paths
    }

    /// Where the best cut's pieces start and end; unknown letters next to
    /// each other are one piece.
    fn cut(&self, text: &str) -> Vec<(usize, usize)> {
        let paths = self.paths(text);
        let mut pieces: Vec<(usize, usize)> = Vec::new();
        let mut end = text.len();
        let mut after_unknown = false;
        while let Some(best) = paths[end] {
            let unknown = best.piece == self.unknown;
            match pieces.last_mut() {
                Some(last) if unknown && after_unknown => last.0 = best.from,
                _ => pieces.push((best.from, end)),
            }
            after_unknown = unknown;
            end = best.from;
        }
        pieces.reverse();
        pieces
    }
}

impl Model for Unigram {
    type Trainer = UnigramTrainer;

    fn tokenize(&self, text: &str) -> Result<Vec<Token>> {
        let token = |(from, to): (usize, usize)| {
            let piece = &text[from..to];
            let id = self.vocab.id(piece).unwrap_or(self.unknown);
            Token::new(id, piece.to_owned(), (from, to))
        };
        Ok(self.cut(text).into_iter().map(token).collect())
    }

    fn token_to_id(&self, token: &str) -> Option<u32> {
        self.vocab.id(token)
    }

    fn id_to_token(&self, id: u32) -> Option<String> {
        self.vocab.piece(id).map(str::to_owned)
    }

    fn get_vocab(&self) -> HashMap<String, u32> {
        let pieces = (0..).map_while(|id| Some((self.id_to_token(id)?, id)));
        pieces.collect()
    }

    fn get_vocab_size(&self) -> usize {
        self.vocab.len()
    }

    fn save(&self, _: &Path, _: Option<&str>) -> Result<Vec<PathBuf>> {
        Err("envai only reads tokenizers".into())
    }

    fn get_trainer(&self) -> UnigramTrainer {
        UnigramTrainer::default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tokenizers::models::unigram::Unigram as Theirs;

    use super::*;

    fn pieces(list: &[(&str, f64)]) -> Vec<(String, f64)> {
        list.iter().map(|(p, s)| ((*p).to_owned(), *s)).collect()
    }

    /// The same vocabulary read by envai and by the crate.
    fn both(vocab: &[(String, f64)], unk_id: usize) -> (Unigram, Theirs) {
        let written = json!({"type": "Unigram", "unk_id": unk_id, "vocab": vocab});
        let ours = serde_json::from_value(written).unwrap();
        let theirs = Theirs::from(vocab.to_vec(), Some(unk_id), false).unwrap();
        (ours, theirs)
    }

    fn same(ours: &Unigram, theirs: &Theirs, text: &str) {
        let (a, b) = (ours.tokenize(text), theirs.tokenize(text));
        assert_eq!(a.unwrap(), b.unwrap(), "{text:?}");
    }

    #[test]
    fn a_text_is_cut_as_the_crate_cuts_it() {
        // "xy" is a piece though neither of its letters is; "ab" and "b"
        // after "a" score the same; "é" is a letter of two bytes.
        let vocab = pieces(&[
            ("<unk>", 0.0),
            ("a", -1.0),
            ("b", -1.0),
            ("ab", -2.0),
            ("abc", -2.5),
            ("cd", -1.0),
            ("é", -3.0),
            ("éa", -3.5),
            ("xy", -4.0),
            ("a", -1.5),
        ]);
        let (ours, theirs) = both(&vocab, 0);
        for text in [
            "",
            "a",
            "ab",
            "abcd",
            "abab",
            "z",
            "zz",
            "zaz",
            "zzazz",
            "xy",
            "x",
            "yx",
            "éab",
            "zéz",
            "ééa",
            "漢字a漢",
            "<unk>",
            "a<unk>",
        ] {
            same(&ours, &theirs, text);
        }
    }

    #[test]
    fn random_texts_over_random_vocabularies_are_cut_alike() {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % below as u64) as usize
        };
        let letters: Vec<char> = "abcdé漢🦀▁".chars().collect();
        for _ in 0..200 {
            let mut word = |most: usize| -> String {
                let length = 1 + next(most);
                (0..length).map(|_| letters[next(letters.len())]).collect()
            };
            let words: Vec<String> = (0..40).map(|_| word(4)).collect();
            let texts: Vec<String> = (0..40).map(|_| word(30)).collect();
            // Few scores, so that equal sums come often.
            let scored = words.into_iter().map(|w| (w, -((1 + next(4)) as f64)));
            let vocab: Vec<_> = scored.collect();
            let (ours, theirs) = both(&vocab, next(vocab.len()));
            for text in &texts {
                same(&ours, &theirs, text);
            }
        }
    }

    #[test]
    fn a_piece_is_told_by_its_text_and_by_its_number() {
        let vocab = pieces(&[("<unk>", 0.0), ("a", -1.0), ("b", -2.0)]);
        let (ours, theirs) = both(&vocab, 0);
        assert_eq!(ours.get_vocab(), theirs.get_vocab());
        assert_eq!(ours.get_vocab_size(), 3);
        assert_eq!(ours.token_to_id("b"), Some(2));
        assert_eq!(ours.token_to_id("c"), None);
        assert_eq!(ours.id_to_token(1).as_deref(), Some("a"));
        assert_eq!(ours.id_to_token(3), None);
        assert!(ours.save(Path::new("/"), None).is_err());
    }

    #[test]
    fn a_model_of_another_kind_is_refused() {
        let vocab = json!([["<unk>", 0.0], ["a", -1.0]]);
        let read = |more: serde_json::Value| serde_json::from_value::<Unigram>(more).is_ok();
        assert!(read(
            json!({"type": "Unigram", "unk_id": 1, "vocab": vocab})
        ));
        assert!(!read(json!({"type": "BPE", "unk_id": 0, "vocab": vocab})));
        assert!(!read(
            json!({"type": "Unigram", "unk_id": 2, "vocab": vocab})
        ));
        assert!(!read(
            json!({"type": "Unigram", "unk_id": null, "vocab": vocab})
        ));
        let bytes = json!({"type": "Unigram", "unk_id": 0, "byte_fallback": true, "vocab": vocab});
        assert!(!read(bytes));
        assert!(!read(json!({"type": "Unigram", "unk_id": 0})));
    }
}
