//! Whether a piece of text reads as random: the judge of the entropy
//! backstop (`entropy`). Each two neighbouring letters or digits weigh for
//! or against: a key turns between letters and digits, turns case inside a
//! word, starts words of two letters and joins letters words seldom join
//! (`pairs`), where a word, a name, a path or a version joins its letters as
//! words do and turns once a word. A password's symbol inside a piece
//! (`Xk9$mPq2&`) weighs for. The weights add up, so a key's evidence grows
//! with its length and a miss gets rarer the longer the key.
//!
//! Runs of hex digits as long as a short or whole git object name or a
//! SHA-256 (4 to 16, 40, 64), which also make up a UUID, are left out, so a
//! hash is kept (a `0x` before one as well); 32, the usual length of a hex
//! key, is not.

use super::pairs::is_common;

/// Fewer characters than this, hashes left out, are never judged: too
/// short to tell.
const MIN_LEN: usize = 12;
/// Bits a character a random piece carries at least: a repeat is no key.
const MIN_BITS: f64 = 3.0;
/// The lengths of a hash's hexadecimal: a UUID's groups and a short hash up
/// to 16, a whole SHA-1 or SHA-256. 32, a key's usual length, is not one.
const SHORT_HASH: std::ops::RangeInclusive<usize> = 4..=16;
const WHOLE_HASH: &[usize] = &[40, 64];
/// What a hexadecimal number starts with in code and logs.
const HEX_PREFIX: &str = "0x";

/// The symbols of a password: inside a piece they weigh for random.
pub(super) const SYMBOLS: &[u8] = b"!@#$%^&*?~";

/// What two neighbours weigh, in tenths. A letter and a digit: a key turns
/// between them about one pair in four, a name seldom.
const TURN: i32 = 20;
/// A capital after a small letter that starts no word (`sCX`, not `sClu`).
const HUMP: i32 = 20;
/// A capital starting a word of two letters, as random case makes most of
/// them (`Qi` in `xQiRd`); a longer word weighs by its letters.
const SHORT_WORD: i32 = 15;
/// Two letters words seldom join, and two they often do.
const RARE: i32 = 15;
const COMMON: i32 = -7;
/// Two digits outside a run of hex digits: a number's, not a key's.
const DIGITS: i32 = -7;
/// A password's symbol inside the piece.
const SYMBOL: i32 = 20;
/// The evidence a random piece holds at least.
const MARGIN: i32 = 60;
/// A part that is a word: letters, this many at least, in one case or
/// capitalized, weighing nothing for random.
const PLAIN_MIN: usize = 4;

/// What a piece weighs, and what its letters and digits are made of.
struct Evidence {
    len: usize,
    weight: i32,
    seen: [usize; 128],
}

impl Evidence {
    fn of(piece: &str) -> Self {
        let mut evidence = Self {
            len: 0,
            weight: 0,
            seen: [0; 128],
        };
        for run in piece.split(|c: char| !c.is_ascii_alphanumeric()) {
            let run = run.strip_prefix(HEX_PREFIX).unwrap_or(run);
            if !is_hash(run) {
                evidence.add_run(run.as_bytes());
            }
        }
        evidence.add_symbols(piece);
        evidence
    }

    fn add_run(&mut self, run: &[u8]) {
        let hex = run.iter().all(u8::is_ascii_hexdigit);
        for (at, &b) in run.iter().enumerate() {
            self.len += 1;
            self.seen[usize::from(b)] += 1;
            if at > 0 {
                self.weight = self.weight.saturating_add(weigh(run, at, hex));
            }
        }
    }

    /// The symbols inside the piece; those at its ends close or open it.
    fn add_symbols(&mut self, piece: &str) {
        let inner = piece.trim_matches(is_symbol);
        for _ in inner.chars().filter(|&c| is_symbol(c)) {
            self.len += 1;
            self.weight = self.weight.saturating_add(SYMBOL);
        }
    }

    fn bits(&self) -> f64 {
        let total = self.seen.iter().sum::<usize>() as f64;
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
        self.len >= MIN_LEN && self.weight >= MARGIN && self.bits() >= MIN_BITS
    }
}

fn is_symbol(c: char) -> bool {
    u8::try_from(c).is_ok_and(|b| SYMBOLS.contains(&b))
}

/// What the pair ending at `at` weighs; `hex` when the run is hex digits.
fn weigh(run: &[u8], at: usize, hex: bool) -> i32 {
    let (a, b) = (run[at - 1], run[at]);
    if a.is_ascii_digit() != b.is_ascii_digit() {
        return TURN;
    }
    if a.is_ascii_digit() {
        return if hex { 0 } else { DIGITS };
    }
    // Letters in order (`abc`, `cba`) are a sample's, not a key's.
    if a.to_ascii_lowercase().abs_diff(b.to_ascii_lowercase()) == 1 {
        return 0;
    }
    let small_at = |n: usize| run.get(n).is_some_and(u8::is_ascii_lowercase);
    if b.is_ascii_uppercase() && small_at(at + 1) {
        return if small_at(at + 2) { 0 } else { SHORT_WORD };
    }
    if a.is_ascii_lowercase() && b.is_ascii_uppercase() {
        return HUMP;
    }
    if is_common(a, b) { COMMON } else { RARE }
}

/// A piece: its letters, digits and symbols, hashes left out, weigh as a
/// random key's do.
pub(super) fn is_random(piece: &str) -> bool {
    piece.len() >= MIN_LEN && Evidence::of(piece).random()
}

/// A part that is a word: letters only, at least `PLAIN_MIN`, in one case
/// or capitalized, weighing nothing for random. A piece holding one is a
/// path or a name, not a key.
pub(super) fn is_plain(part: &str) -> bool {
    let bytes = part.as_bytes();
    let one_case = |letters: &[u8]| {
        letters.iter().all(u8::is_ascii_lowercase) || letters.iter().all(u8::is_ascii_uppercase)
    };
    bytes.len() >= PLAIN_MIN
        && bytes.iter().all(u8::is_ascii_alphabetic)
        && (one_case(bytes) || bytes[1..].iter().all(u8::is_ascii_lowercase))
        && Evidence::of(part).weight <= 0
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
            "x7Kq9Lm2Kp7Z",
            // What an audit found let through.
            "grbbnGgVhjx34qhpgzLmTVVEqN3BjnKi",
            "aEaQOalo0XLGCCODhtg+DPN/4C+JgwGyvsdVmPRS",
            "MGui6fzb0IdiawkFawDwHEcdokl",
            "Xk9$mPq2&vL7#nR4",
            // Letters alone, their case turning at random.
            "qnsGpWLuqIAidVwDQLHAGiXkTpRb",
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
            "1Z999AA10123456784",
            "a1a1a1a1a1a1a1a1",
            // Turns at every step, but a repeat: 2.56 bits a character.
            "g1h2k3g1h2k3g1h2",
            // Letters in order, whatever their case.
            "AbCdEfGhIjKlMnOpQrStUv",
            "abcdefghijklmnopqrstuvwxyz",
            "aBCdEFgHIjKL",
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            "9a1b2c3d4e5f60718293a4b5c6d7e8f901234567",
            "123e4567-e89b-12d3-a456-426614174000",
            "/Users/someone/Library/Caches/123e4567-e89b-12d3-a456-426614174000/data",
            "uuid-123e4567-e89b-12d3-a456-426614174000",
            "0x7ffee4b3c8a0-0xC037001A_u32",
            "rustdoc-1a2b3c",
            "envai-4f2a9c1b7e3d5a60.d",
            "diff-1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b",
            "Short1x2Y",
            concat!("npm_", "AbCdEf0123456789Gh_suffix"),
            "correcthorsebatterystaple",
            "someone@mail.example.org",
            // Weighty, but too short once the hash is left out.
            "x7Kq9Lm2Kp-e3b0c442",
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
    fn each_pair_weighs_by_what_it_joins() {
        let weight = |run: &str, at: usize| weigh(run.as_bytes(), at, false);
        assert_eq!(weight("a1", 1), TURN);
        assert_eq!(weight("1a", 1), TURN);
        assert_eq!(weight("12", 1), DIGITS);
        assert_eq!(weigh(b"12", 1, true), 0, "a hex run's digits");
        assert_eq!(weight("ab", 1), 0, "in order");
        assert_eq!(weight("xQix", 1), 0, "a capital starting a word");
        assert_eq!(weight("xQi1", 1), SHORT_WORD, "a word of two letters");
        assert_eq!(weight("xQ1", 1), HUMP);
        assert_eq!(weight("XQ1", 1), RARE, "capitals weigh by their letters");
        assert_eq!(weight("th", 1), COMMON);
        assert_eq!(weight("qz", 1), RARE);
    }

    #[test]
    fn a_piece_is_random_from_the_margin_the_length_and_the_bits_on() {
        let varied = |len: usize, weight: i32| {
            let mut seen = [0; 128];
            seen[usize::from(b'a')..usize::from(b'a') + len].fill(1);
            Evidence { len, weight, seen }
        };
        assert!(varied(MIN_LEN, MARGIN).random());
        assert!(!varied(MIN_LEN, MARGIN - 1).random(), "the margin");
        assert!(!varied(MIN_LEN - 1, MARGIN).random(), "the length");
        let mut repeated = varied(MIN_LEN, MARGIN);
        repeated.seen = [0; 128];
        repeated.seen[usize::from(b'a')..usize::from(b'a') + 4].fill(3);
        assert!(!repeated.random(), "two bits a character");
    }

    #[test]
    fn symbols_inside_a_piece_weigh_for_random_and_at_its_ends_do_not() {
        let inside = Evidence::of("ab$cd");
        assert_eq!((inside.weight, inside.len), (SYMBOL, 5));
        let at_ends = Evidence::of("$wxyz$");
        assert_eq!((at_ends.weight, at_ends.len), (0, 4));
    }

    #[test]
    fn a_hex_number_and_a_hash_weigh_nothing() {
        for hashed in ["0x7ffee4b3c8a0", "e3b0c442", "0xC037001A"] {
            assert_eq!(Evidence::of(hashed).len, 0, "{hashed}");
        }
        assert_eq!(Evidence::of("0xZZ").len, 2, "no hex after the prefix");
    }

    #[test]
    fn a_plain_part_is_a_word() {
        for plain in ["files", "Users", "README", "Library", "example"] {
            assert!(is_plain(plain), "{plain}");
        }
        for not_plain in [
            "tAZvlMz", "h97s", "sCX", "v2", "DPN", "Web", "someOne", "Xkcd", "2026", "zzqx",
            "7file", "",
        ] {
            assert!(!is_plain(not_plain), "{not_plain}");
        }
    }
}
