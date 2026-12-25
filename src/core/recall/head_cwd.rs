//! The folder a Claude transcript ran in: the first top-level `"cwd"` string
//! of its first lines. A line is never held whole: the head is read through
//! a buffer and scanned byte by byte with JSON's string rules, so a first
//! line of any length (a pasted log, a screenshot) keeps the `cwd` it holds,
//! wherever in the line it stands, and memory stays a buffer and one path.

use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use crate::core::plain_file;

/// How many lines are looked at: summaries and snapshots may come first.
const HEAD_LINES: usize = 1024;
/// How many bytes are read at most: a first message of megabytes fits.
const HEAD_BYTES: u64 = 32 * 1024 * 1024;
/// A longer `cwd` is no folder: it bounds what is kept of a value.
const PATH_BYTES: usize = 4096;
const CWD_KEY: &[u8] = b"cwd";

/// The folder the transcript at `path` ran in; none when none of its first
/// `HEAD_LINES` lines within `HEAD_BYTES` records one.
pub(super) fn recorded_cwd(path: &Path) -> io::Result<Option<PathBuf>> {
    let file = plain_file::regular(path)?;
    first_cwd(BufReader::new(file.take(HEAD_BYTES)))
}

fn first_cwd(mut head: impl BufRead) -> io::Result<Option<PathBuf>> {
    let mut scan = Scan::default();
    loop {
        let buffer = head.fill_buf()?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let read = buffer.len();
        for &byte in buffer {
            match scan.step(byte) {
                Step::On => {}
                Step::Found(cwd) => return Ok(Some(cwd)),
                Step::Stop => return Ok(None),
            }
        }
        head.consume(read);
    }
}

enum Step {
    On,
    Found(PathBuf),
    Stop,
}

/// Where the scan stands among the members of a line's top-level object.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Slot {
    /// Before the line's first bracket.
    #[default]
    None,
    /// A member's name comes next.
    Key,
    /// A name was read; whether it was `cwd`.
    Named(bool),
    /// The value of the member comes next; whether it is `cwd`'s.
    Value(bool),
}

/// What a string being read is to the scan.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Text {
    Key,
    Cwd,
    Other,
}

#[derive(Default)]
struct Scan {
    lines: usize,
    depth: usize,
    slot: Slot,
    string: Option<Text>,
    escaped: bool,
    /// What is kept of the string being read: a name's first bytes or a
    /// `cwd` value up to one byte past `PATH_BYTES`.
    kept: Vec<u8>,
}

impl Scan {
    fn step(&mut self, byte: u8) -> Step {
        if byte == b'\n' {
            return self.next_line();
        }
        match self.string {
            Some(text) => self.in_string(text, byte),
            None => {
                self.between(byte);
                Step::On
            }
        }
    }

    /// A line ends: a string open across it was no JSON.
    fn next_line(&mut self) -> Step {
        let lines = self.lines + 1;
        *self = Self {
            lines,
            ..Self::default()
        };
        match lines >= HEAD_LINES {
            true => Step::Stop,
            false => Step::On,
        }
    }

    fn in_string(&mut self, text: Text, byte: u8) -> Step {
        let closes = !self.escaped && byte == b'"';
        self.escaped = !self.escaped && byte == b'\\';
        if !closes {
            let cap = match text {
                Text::Key => CWD_KEY.len() + 1,
                Text::Cwd => PATH_BYTES + 1,
                Text::Other => 0,
            };
            if self.kept.len() < cap {
                self.kept.push(byte);
            }
            return Step::On;
        }
        self.string = None;
        match text {
            Text::Key => self.slot = Slot::Named(self.kept == CWD_KEY),
            Text::Cwd => return self.decoded().map_or(Step::On, Step::Found),
            Text::Other => {}
        }
        Step::On
    }

    /// Between strings: only the top level's brackets, colons and commas
    /// move the slot, and only its strings are names or `cwd`'s value. An
    /// array line's items never meet a colon, so none is taken for a value.
    fn between(&mut self, byte: u8) {
        match byte {
            b'"' => {
                self.kept.clear();
                self.string = Some(match (self.depth == 1, self.slot) {
                    (true, Slot::Key) => Text::Key,
                    (true, Slot::Value(true)) => Text::Cwd,
                    _ => Text::Other,
                });
            }
            b'{' | b'[' => {
                if self.depth == 0 {
                    self.slot = Slot::Key;
                }
                self.depth += 1;
            }
            b'}' | b']' => self.depth = self.depth.saturating_sub(1),
            b':' => {
                if let Slot::Named(cwd) = self.slot {
                    self.slot = Slot::Value(cwd);
                }
            }
            b',' => self.slot = Slot::Key,
            _ => {}
        }
    }

    /// The `cwd` value read, its escapes decoded; none when it is empty,
    /// longer than `PATH_BYTES` or no JSON string.
    fn decoded(&self) -> Option<PathBuf> {
        if self.kept.is_empty() || self.kept.len() > PATH_BYTES {
            return None;
        }
        let mut quoted = Vec::with_capacity(self.kept.len() + 2);
        quoted.push(b'"');
        quoted.extend_from_slice(&self.kept);
        quoted.push(b'"');
        serde_json::from_slice::<String>(&quoted)
            .ok()
            .map(PathBuf::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cwd_of(head: &str) -> Option<PathBuf> {
        first_cwd(head.as_bytes()).unwrap()
    }

    fn written(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        path
    }

    const SUMMARY: &str = r#"{"type":"summary","summary":"x"}"#;

    fn user(cwd: &str) -> String {
        format!(r#"{{"type":"user","cwd":"{cwd}"}}"#)
    }

    #[test]
    fn the_first_top_level_cwd_of_the_head() {
        let head = format!(
            "{SUMMARY}\nnot json\n{}\n{}\n",
            user("/w/app"),
            user("/w/b")
        );
        assert_eq!(cwd_of(&head), Some(PathBuf::from("/w/app")));
        assert_eq!(cwd_of(&format!("{SUMMARY}\n")), None);
        assert_eq!(cwd_of(""), None);
        let dir = tempfile::tempdir().unwrap();
        let file = written(dir.path(), "a.jsonl", &head);
        assert_eq!(recorded_cwd(&file).unwrap(), Some(PathBuf::from("/w/app")));
        assert!(recorded_cwd(&dir.path().join("missing.jsonl")).is_err());
    }

    #[test]
    fn a_first_line_of_any_length_keeps_its_cwd_before_or_after_the_message() {
        let dir = tempfile::tempdir().unwrap();
        for size in [84 * 1024, 5 * 1024 * 1024] {
            let pasted = "log line \\\"quoted\\\" {not a brace} cwd: /no\\n".repeat(size / 40);
            let before =
                format!(r#"{{"type":"user","cwd":"/w/app","message":{{"content":"{pasted}"}}}}"#);
            let after = format!(
                r#"{{"type":"user","message":{{"content":"{pasted}","cwd":"/no"}},"cwd":"/w/app"}}"#
            );
            for (name, line) in [("before", before), ("after", after)] {
                assert!(line.len() > size, "{name}");
                let file = written(dir.path(), &format!("{name}{size}.jsonl"), &(line + "\n"));
                assert_eq!(
                    recorded_cwd(&file).unwrap(),
                    Some(PathBuf::from("/w/app")),
                    "{name} {size}"
                );
            }
        }
    }

    #[test]
    fn only_a_top_level_cwd_string_counts() {
        let nested = r#"{"message":{"cwd":"/no"},"tool":["cwd","/no"],"x":"\"cwd\":\"/no\""}"#;
        assert_eq!(cwd_of(nested), None);
        assert_eq!(cwd_of(r#"{"cwd":null,"cwdx":"/no","xcwd":"/no"}"#), None);
        assert_eq!(cwd_of(r#"{"cwd":""}"#), None);
        assert_eq!(cwd_of(r#"["cwd","/no"]"#), None);
        assert_eq!(cwd_of(r#"{"cwd":{"x":"/no"}}"#), None);
        assert_eq!(cwd_of(r#"{"cwd":["/no"]}"#), None);
        assert_eq!(cwd_of(r#"{"a":{"b":1,"cwd":"/no"}}"#), None);
        assert_eq!(
            cwd_of(r#"{"cwd" : "/w/a\"bé"}"#),
            Some(PathBuf::from("/w/a\"bé"))
        );
        assert_eq!(
            cwd_of(r#"{"a":{"b":1},"cwd":"/w/app"}"#),
            Some(PathBuf::from("/w/app"))
        );
        let long = format!(r#"{{"cwd":"/{}"}}"#, "x".repeat(PATH_BYTES));
        assert_eq!(cwd_of(&long), None, "longer than a folder");
        let fits = format!(r#"{{"cwd":"/{}"}}"#, "x".repeat(PATH_BYTES - 1));
        assert!(cwd_of(&fits).is_some());
    }

    #[test]
    fn a_string_left_open_ends_with_its_line() {
        let head = format!("{{\"a\":\"open\n{}\n", user("/w/app"));
        assert_eq!(cwd_of(&head), Some(PathBuf::from("/w/app")));
    }

    #[test]
    fn past_the_head_s_lines_or_bytes_nothing_is_read() {
        let late = format!(
            "{}{}\n",
            format!("{SUMMARY}\n").repeat(HEAD_LINES),
            user("/w/app")
        );
        assert_eq!(cwd_of(&late), None);
        let early = format!(
            "{}{}\n",
            format!("{SUMMARY}\n").repeat(HEAD_LINES - 1),
            user("/w/app")
        );
        assert_eq!(cwd_of(&early), Some(PathBuf::from("/w/app")));
        let dir = tempfile::tempdir().unwrap();
        let pad = "x".repeat(HEAD_BYTES as usize);
        let file = written(
            dir.path(),
            "big.jsonl",
            &format!("{{\"pad\":\"{pad}\",{}\n", &user("/w/app")[1..]),
        );
        assert_eq!(recorded_cwd(&file).unwrap(), None, "past the bytes read");
    }
}
