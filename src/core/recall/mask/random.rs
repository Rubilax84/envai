//! Whether a piece of text reads as random: the judge of the entropy
//! backstop (`entropy`). Random keys interleave letters and digits and turn
//! case mid-word, where a word, a path, an identifier or a version does
//! not. Runs of hex digits as long as a short or whole git object name or
//! a SHA-256 (4 to 16, 40, 64), which also make up a UUID, are left out of
//! the count, so a hash is kept; 32, the usual length of a hex key, is not.

/// Fewer letters and digits than this are never judged: too short to tell.
const MIN_ALNUM: usize = 12;
/// A piece of letters and digits is random when at least one in this many
/// of them turns class (letter to digit, lower to upper). A piece of letters
/// alone is never judged: `camelCase` and a random case mix are too alike.
const TURN_EVERY: usize = 4;
/// Bits a character a random piece carries at least.
const MIN_BITS: f64 = 3.0;
/// The lengths of a hash's hexadecimal: a UUID's groups and a short hash up
/// to 16, a whole SHA-1 or SHA-256. 32, a key's usual length, is not one.
const SHORT_HASH: std::ops::RangeInclusive<usize> = 4..=16;
const WHOLE_HASH: &[usize] = &[40, 64];

/// Letters and digits of a piece: how many, how many digits, how often they turn.
struct Counts {
    alnum: usize,
    digits: usize,
    /// Letter to digit, digit to letter, or lower to upper where the upper
    /// does not start a word (`sClu` starts one, `sCX` and `sC9` do not).
    turns: usize,
    seen: [usize; 128],
}

impl Counts {
    fn new() -> Self {
        Self {
            alnum: 0,
            digits: 0,
            turns: 0,
            seen: [0; 128],
        }
    }

    /// Every run of letters and digits of `text` but the hashes.
    fn add(&mut self, text: &str) {
        for run in text.split(|c: char| !c.is_ascii_alphanumeric()) {
            if !is_hash(run) {
                self.add_run(run.as_bytes());
            }
        }
    }

    fn add_run(&mut self, run: &[u8]) {
        for (at, &b) in run.iter().enumerate() {
            self.alnum += 1;
            self.seen[usize::from(b)] += 1;
            self.digits += usize::from(b.is_ascii_digit());
            let Some(&p) = at.checked_sub(1).map(|before| &run[before]) else {
                continue;
            };
            let digit_turn = p.is_ascii_digit() != b.is_ascii_digit();
            let starts_word = run.get(at + 1).is_some_and(u8::is_ascii_lowercase);
            let hump = p.is_ascii_lowercase() && b.is_ascii_uppercase() && !starts_word;
            self.turns += usize::from(digit_turn || hump);
        }
    }

    fn bits(&self) -> f64 {
        let total = self.alnum as f64;
        self.seen
            .iter()
            .filter(|&&n| n > 0)
            .map(|&n| {
                let share = n as f64 / total;
                -share * share.log2()
            })
            .sum()
    }

    fn random(&self) -> bool {
        self.alnum >= MIN_ALNUM
            && self.digits > 0
            && self.turns * TURN_EVERY >= self.alnum
            && self.bits() >= MIN_BITS
    }
}

/// A piece: its letters and digits, hashes left out, turn class often enough.
pub(super) fn is_random(piece: &str) -> bool {
    if piece.len() < MIN_ALNUM {
        return false;
    }
    let mut counts = Counts::new();
    counts.add(piece);
    counts.random()
}

/// A part that never turns class, hashes left out: a word, a number, a
/// lowercase name. A piece holding one is a path, not a key.
pub(super) fn is_plain(part: &str) -> bool {
    if !part
        .bytes()
        .any(|b| b.is_ascii_digit() || b.is_ascii_uppercase())
    {
        return true;
    }
    let mut counts = Counts::new();
    counts.add(part);
    counts.turns == 0
}

fn is_hash(run: &str) -> bool {
    run.bytes().all(|b| b.is_ascii_hexdigit())
        && (SHORT_HASH.contains(&run.len()) || WHOLE_HASH.contains(&run.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_keys_are_random() {
        for key in [
            "S3cr3t!Pa55w0rd",
            "8f86bebb2737f6a6f0fb23c6f5da2cec",
            "ZJr3J1TWDtkwtDDb/xHKas1VOqg6YYZYn9ZhyiA4",
            "YWRtaW46UzNjcjN0IVBhNTV3MHJk",
            // Twelve, two of them twice: 3.25 bits a character.
            "x7Kq9Lm2Kp7Z",
        ] {
            assert!(is_random(key), "{key}");
        }
    }

    #[test]
    fn words_names_hashes_and_numbers_are_not() {
        for plain in [
            "aarch64-apple-darwin",
            "thisIsAVeryLongCamelCaseIdentifierName",
            "XMLHttpRequestHandler",
            "k8sClusterNameValue",
            "20261205T100000Z",
            "0123456789abcdef",
            "123456789012345678",
            "a1a1a1a1a1a1a1a1",
            // Turns at every step, but a repeat: 2.56 bits a character.
            "g1h2k3g1h2k3g1h2",
            // Letters alone, however often they turn case.
            "aBCdEFgHIjKL",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "9a1b2c3d4e5f60718293a4b5c6d7e8f901234567",
            "123e4567-e89b-12d3-a456-426614174000",
            "/Users/someone/Library/Caches/123e4567-e89b-12d3-a456-426614174000/data",
            "uuid-123e4567-e89b-12d3-a456-426614174000",
            "rustdoc-1a2b3c",
            "envai-4f2a9c1b7e3d5a60.d",
            "diff-1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b",
            "Short1x2Y",
            "qnsGpWLuqIAidVwDQLHAGiXkTpRb",
            "npm_AbCdEf0123456789Gh_suffix",
            "",
        ] {
            assert!(!is_random(plain), "{plain}");
        }
        assert!(
            is_random("key-8f86bebb2737f6a6f0fb23c6f5da2cec"),
            "32 is no hash length"
        );
    }

    #[test]
    fn a_plain_part_never_turns_class_or_is_named() {
        for plain in [
            "files",
            "Users",
            "someOne",
            "x.example",
            "2026",
            "",
            "123e4567-e89b-12d3-a456-426614174000",
        ] {
            assert!(is_plain(plain), "{plain}");
        }
        for turning in ["tAZvlMz", "h97s", "sCX", "v2"] {
            assert!(!is_plain(turning), "{turning}");
        }
    }
}
