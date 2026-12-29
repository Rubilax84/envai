//! The masker against a corpus of 174 lines that carry a secret and 130
//! (plus 52 ordinary) lines that carry none. A secret is kept in the fixture
//! only as its known prefix and the shape of the rest, and drawn again from a
//! fixed seed, so no value that looks like a live key is committed. The shape
//! names each letter or digit by its class (`U` upper, `h` a-f, `l` g-z, `d`
//! digit) and which distinct one of that class it is (one base-36 digit);
//! anything else stands for itself. A draw maps each distinct one to a distinct
//! one of the same class, so classes, repeats, hex runs and entropy are the
//! original's.

use envai::core::recall::mask::mask;
use rand::SeedableRng;
use rand::rngs::StdRng;
use rand::seq::SliceRandom;
use serde::Deserialize;

const CORPUS: &str = include_str!("../fixtures/mask/corpus.json");
const SEED: u64 = 0x5eed_c0de;
const PLACE: &str = "{secret}";
/// The readable lines the masker changes today; any other change is a false
/// mask, and one of these left alone means a rule was lost. Once a secret's
/// name stands on a line the rest of it is masked unless it is plainly a
/// code reference, so prose and code that go on after the name with words
/// are masked: a leak costs more than a line made harder to read.
const FALSE_MASKS: [&str; 16] = [
    "if (password.length < 8) return error(\"Password is too short\");",
    "\"forgotPassword\": \"Forgot password?\",",
    "password: 'Password is required',",
    "The token budget is 200k; secret management lives in Vault.",
    "if token == expected_token { ok() }",
    "match token { Token::Ident(s) => s, _ => \"\" }",
    "auth: AuthService,",
    "PASSWORD=\"$(vault kv get -field=password secret/db)\"",
    "PASSWORD=changeme",
    "authorization: AuthorizationService",
    "Authorization: see the docs",
    "kubectl get secret db -o jsonpath='{.data.password}' | base64 -d",
    "expect(mask(\"password=hunter2\")).toBe(\"password=[masked]\")",
    "Bearer tokens are sent in the Authorization header.",
    "pub password: SecretString,",
    "password=hunter2",
];
/// The bound the false masks must stay under.
const MAX_FALSE_MASKS: usize = 16;
const MAX_ORDINARY_CHANGED: usize = 1;

#[derive(Deserialize)]
struct Corpus {
    secrets: Vec<Secret>,
    readable: Vec<String>,
    ordinary: Vec<String>,
}

#[derive(Deserialize)]
struct Secret {
    keep: String,
    shape: String,
    line: String,
}

fn corpus() -> Corpus {
    serde_json::from_str(CORPUS).unwrap()
}

const CLASSES: [(char, &str); 4] = [
    ('U', "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
    ('h', "abcdef"),
    ('l', "ghijklmnopqrstuvwxyz"),
    ('d', "0123456789"),
];

fn draw(rng: &mut StdRng, shape: &str) -> String {
    let drawn: Vec<(char, Vec<char>)> = CLASSES
        .iter()
        .map(|&(class, alphabet)| {
            let mut letters: Vec<char> = alphabet.chars().collect();
            letters.shuffle(rng);
            (class, letters)
        })
        .collect();
    let mut out = String::new();
    let mut chars = shape.chars();
    while let Some(c) = chars.next() {
        match drawn.iter().find(|(class, _)| *class == c) {
            Some((_, letters)) => {
                let nth = chars.next().and_then(|n| n.to_digit(36)).unwrap();
                out.push(letters[nth as usize]);
            }
            None => out.push(c),
        }
    }
    out
}

fn changed(lines: &[String]) -> Vec<&str> {
    lines
        .iter()
        .filter(|line| mask(line) != **line)
        .map(String::as_str)
        .collect()
}

#[test]
fn no_secret_of_the_corpus_survives_and_masking_twice_changes_nothing() {
    let mut rng = StdRng::seed_from_u64(SEED);
    let corpus = corpus();
    assert_eq!(corpus.secrets.len(), 174);
    let mut leaks = Vec::new();
    for secret in &corpus.secrets {
        let value = format!("{}{}", secret.keep, draw(&mut rng, &secret.shape));
        let line = secret.line.replace(PLACE, &value);
        let masked = mask(&line);
        if masked.contains(&value) {
            leaks.push(format!("{line:?} -> {masked:?}"));
        }
        assert_eq!(mask(&masked), masked, "not idempotent: {line:?}");
    }
    assert!(
        leaks.is_empty(),
        "{} leaks:\n{}",
        leaks.len(),
        leaks.join("\n")
    );
}

#[test]
fn readable_lines_are_left_alone_but_the_known_few() {
    let corpus = corpus();
    assert_eq!(corpus.readable.len(), 130);
    let changed = changed(&corpus.readable);
    assert!(changed.len() <= MAX_FALSE_MASKS);
    assert_eq!(changed, FALSE_MASKS);
}

#[test]
fn ordinary_session_lines_are_left_alone() {
    let corpus = corpus();
    let changed = changed(&corpus.ordinary);
    assert!(changed.len() <= MAX_ORDINARY_CHANGED, "{changed:#?}");
}
