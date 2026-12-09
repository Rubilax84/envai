//! A switch that says secret to one program: `mysql -phunter2`, `sshpass -p
//! 'x'`, `redis-cli -a x`, `openssl enc -k x`, `docker login -p x`, `az
//! login -p x`. The program stands earlier in the same command, within
//! `MAX_WORDS` words and `MAX_COMMAND` bytes, so `mkdir -p dir` and `docker
//! run -p 8080:80` are left alone. mysql's password is only ever glued to its switch: `mysql -p app`
//! asks for one, and `app` is the database.

use super::flags::{mask_argument, starts_argument};
use super::{Found, skip_blanks};

/// How a switch takes its value.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Takes {
    /// Glued to it only (`-phunter2`).
    Glued,
    /// Glued, or after blanks.
    Either,
}

/// A program, the switch that gives it a password, and how.
struct Switch {
    /// Its words, as a command starts it (`docker login`).
    program: &'static [&'static str],
    flag: &'static str,
    takes: Takes,
}

const SWITCHES: &[Switch] = &[
    Switch {
        program: &["mysql"],
        flag: "-p",
        takes: Takes::Glued,
    },
    Switch {
        program: &["mariadb"],
        flag: "-p",
        takes: Takes::Glued,
    },
    Switch {
        program: &["mysqldump"],
        flag: "-p",
        takes: Takes::Glued,
    },
    Switch {
        program: &["sshpass"],
        flag: "-p",
        takes: Takes::Either,
    },
    Switch {
        program: &["redis-cli"],
        flag: "-a",
        takes: Takes::Either,
    },
    Switch {
        program: &["openssl"],
        flag: "-k",
        takes: Takes::Either,
    },
    Switch {
        program: &["docker", "login"],
        flag: "-p",
        takes: Takes::Either,
    },
    Switch {
        program: &["az", "login"],
        flag: "-p",
        takes: Takes::Either,
    },
];

/// How far back the program is looked for, in bytes and in words: the
/// bounds keep every attempt constant.
const MAX_COMMAND: usize = 128;
const MAX_WORDS: usize = 12;

impl Switch {
    /// Where the value this switch takes at `i` starts; none when the
    /// switch is not there or no value follows it as it takes one.
    fn value_at(&self, text: &str, i: usize) -> Option<usize> {
        if !text[i..].starts_with(self.flag) {
            return None;
        }
        let bytes = text.as_bytes();
        let after = i + self.flag.len();
        match *bytes.get(after)? {
            b' ' | b'\t' if self.takes == Takes::Either => {
                let start = skip_blanks(bytes, after);
                let value = bytes
                    .get(start)
                    .is_some_and(|&b| b != b'-' && !b.is_ascii_whitespace());
                value.then_some(start)
            }
            b if !b.is_ascii_whitespace() => Some(after),
            _ => None,
        }
    }
}

/// Whether `b` ends the command before a switch: a line, a list, a pipe, a
/// subshell.
fn ends_command(b: u8) -> bool {
    matches!(b, b'\n' | b'\r' | b';' | b'|' | b'&' | b'`' | b'(')
}

/// A program's password switch at `i`, its value masked.
pub(super) fn try_program_switch(text: &str, i: usize, before: &str) -> Found {
    if text.as_bytes()[i] != b'-' || !starts_argument(before) {
        return None;
    }
    let fits = |s: &Switch| s.value_at(text, i).is_some();
    if !SWITCHES.iter().any(fits) {
        return None;
    }
    let switch = program_before(before, fits)?;
    mask_argument(text, i, switch.value_at(text, i)?)
}

/// The switch whose program the command `before` ends in runs, read word
/// by word back to the command's start, at most `MAX_WORDS` words and
/// `MAX_COMMAND` bytes.
fn program_before(before: &str, fits: impl Fn(&Switch) -> bool) -> Option<&'static Switch> {
    let bytes = before.as_bytes();
    let from = bytes.len().saturating_sub(MAX_COMMAND);
    let (mut at, mut word_end, mut next_word, mut words) = (bytes.len(), bytes.len(), "", 0);
    while at >= from && words < MAX_WORDS {
        let start = at == 0 || matches!(bytes[at - 1], b' ' | b'\t') || ends_command(bytes[at - 1]);
        if start {
            if at < word_end {
                let word = &before[at..word_end];
                if let Some(switch) = run_by(word, next_word, &fits) {
                    return Some(switch);
                }
                next_word = word;
                words += 1;
            }
            if at == 0 || ends_command(bytes[at - 1]) {
                return None;
            }
            word_end = at - 1;
        }
        at = at.checked_sub(1)?;
    }
    None
}

/// The switch whose program a word of a command, and the word after it,
/// name; a flag names none.
fn run_by(word: &str, next_word: &str, fits: impl Fn(&Switch) -> bool) -> Option<&'static Switch> {
    if word.as_bytes()[0] == b'-' {
        return None;
    }
    let folder = word.bytes().rposition(|b| b == b'/');
    let name = folder.map_or(word, |at| &word[at + 1..]);
    SWITCHES
        .iter()
        .find(|s| names(s.program, name, next_word) && fits(s))
}

/// Whether a word, and the word after it, are `program`'s.
fn names(program: &[&str], word: &str, next_word: &str) -> bool {
    match program {
        [one] => word == *one,
        [first, second] => word == *first && next_word == *second,
        _ => false,
    }
}
