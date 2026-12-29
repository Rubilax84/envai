//! The backstop against keys no rule names (`use <key> for it`), drawn at
//! random from a fixed seed per alphabet and length, and against ordinary
//! text it must leave alone: identifiers and paths of open-source Rust
//! crates (`fixtures/mask/identifiers.txt`, `paths.txt`), git object names,
//! SHA-256 sums and UUIDs. A key counts as missed when it is printed whole
//! or any `VISIBLE` of its characters in a row are.

use envai::core::recall::mask::mask;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

const SEED: u64 = 0x8a0d_17e5_7a71_571c;
const DRAWS: usize = 1000;
/// Characters of a key in a row that are a leak.
const VISIBLE: usize = 12;

const ALNUM: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const BASE64: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const BASE64URL: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const BASE36: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
const HEX: &str = "0123456789abcdef";
/// A password generator's letters, digits and its usual symbols.
const PASSWORD: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789!@#$%^&*";

/// An alphabet, a length, and the share of keys in tenths of a percent the
/// backstop may miss: at most 1% from 20 characters on.
const KEYS: &[(&str, &str, usize, usize)] = &[
    ("alnum", ALNUM, 20, 10),
    ("alnum", ALNUM, 32, 10),
    ("alnum", ALNUM, 40, 10),
    ("alnum", ALNUM, 64, 10),
    ("base64", BASE64, 40, 10),
    ("base64", BASE64, 44, 10),
    ("base64", BASE64, 88, 10),
    ("base64url", BASE64URL, 43, 10),
    ("base36", BASE36, 32, 10),
    ("hex", HEX, 32, 10),
    ("password", PASSWORD, 16, 30),
    ("password", PASSWORD, 24, 10),
];

const IDENTIFIERS: &str = include_str!("../fixtures/mask/identifiers.txt");
const PATHS: &str = include_str!("../fixtures/mask/paths.txt");
/// The ordinary tokens the backstop may mask, in tenths of a percent: names
/// made of abbreviations and digits (`LPFN_WSARECVMSG`, `lcg64xsh32.rs`).
const MAX_FALSE_PER_MILLE: usize = 3;

fn draw(rng: &mut StdRng, alphabet: &str, len: usize) -> String {
    let letters = alphabet.as_bytes();
    let mut key: String = (0..len)
        .map(|_| char::from(letters[rng.gen_range(0..letters.len())]))
        .collect();
    // Standard base64 pads a length not a multiple of three bytes.
    if alphabet == BASE64 && len.is_multiple_of(4) && rng.gen_bool(0.5) {
        key.replace_range(len - 2.., "==");
    }
    key
}

fn leaks(key: &str, masked: &str) -> bool {
    let window = VISIBLE.min(key.len());
    (0..=key.len() - window).any(|at| masked.contains(&key[at..at + window]))
}

#[test]
fn keys_no_rule_names_are_masked_whatever_their_alphabet() {
    let mut rng = StdRng::seed_from_u64(SEED);
    let mut failed = Vec::new();
    for &(name, alphabet, len, bound) in KEYS {
        let mut missed = Vec::new();
        for _ in 0..DRAWS {
            let key = draw(&mut rng, alphabet, len);
            let masked = mask(&format!("use {key} for it"));
            assert_eq!(mask(&masked), masked, "not idempotent: {key}");
            if leaks(&key, &masked) {
                missed.push(masked);
            }
        }
        let per_mille = missed.len() * 1000 / DRAWS;
        eprintln!("{name} x{len}: {per_mille}/1000 missed");
        if per_mille > bound {
            failed.push(format!(
                "{name} x{len}: {per_mille}/1000 > {bound}: {missed:?}"
            ));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

fn hex(rng: &mut StdRng, len: usize) -> String {
    draw(rng, HEX, len)
}

/// Git object names whole and short, SHA-256 sums and UUIDs, written as
/// tools print them.
fn hashes(rng: &mut StdRng) -> Vec<String> {
    let mut lines = Vec::new();
    for _ in 0..200 {
        let uuid = format!(
            "{}-{}-4{}-a{}-{}",
            hex(rng, 8),
            hex(rng, 4),
            hex(rng, 3),
            hex(rng, 3),
            hex(rng, 12)
        );
        lines.push(format!("commit {}", hex(rng, 40)));
        lines.push(format!("{} fix: the mask", hex(rng, 7)));
        lines.push(format!("Merge: {} {}", hex(rng, 12), hex(rng, 12)));
        lines.push(format!("sha256:{}", hex(rng, 64)));
        lines.push(format!("request_id={uuid} status=200"));
        lines.push(format!("/tmp/{uuid}/out-{}.log", hex(rng, 16)));
    }
    lines
}

#[test]
fn ordinary_names_paths_and_hashes_are_left_alone() {
    let mut rng = StdRng::seed_from_u64(SEED);
    let hashes = hashes(&mut rng);
    let ordinary = IDENTIFIERS
        .lines()
        .chain(PATHS.lines())
        .chain(hashes.iter().map(String::as_str));
    let lines: Vec<&str> = ordinary.collect();
    let changed: Vec<&&str> = lines.iter().filter(|line| mask(line) != **line).collect();
    let per_mille = changed.len() * 1000 / lines.len();
    eprintln!("{} of {} ordinary lines masked", changed.len(), lines.len());
    assert!(
        per_mille < MAX_FALSE_PER_MILLE,
        "{} of {}: {changed:#?}",
        changed.len(),
        lines.len()
    );
    let hashes_changed: Vec<&String> = hashes.iter().filter(|line| mask(line) != **line).collect();
    assert!(hashes_changed.is_empty(), "{hashes_changed:#?}");
}
