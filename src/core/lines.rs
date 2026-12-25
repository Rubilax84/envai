//! What others write a line at a time (a session's transcript, an agent's
//! request), read with a bound on a line: one that never ends must not fill
//! the memory. A line over it is passed over, never taken for a whole one.

use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;

use serde_json::Value;

use super::plain_file;

/// The longest line held. The longest seen in some gigabytes of sessions is
/// 11 MB (a compacted history of Codex) and 4 MB of Claude's, pictures in
/// them: near three times that, and what a provider takes in one request.
pub const LONGEST: usize = 32 * 1024 * 1024;

/// The lines of `input`, one after another, in one buffer.
pub struct Lines<R> {
    input: R,
    most: usize,
    held: Vec<u8>,
}

/// One line of the input.
#[derive(Debug, PartialEq, Eq)]
pub struct Line<'a> {
    /// What it says, its end left out; None of one over the bound.
    pub said: Option<&'a [u8]>,
    /// How much of the input it is, its end among it.
    pub length: u64,
    /// Whether it has an end. The last may have none, being written yet.
    pub is_ended: bool,
}

impl<R: BufRead> Lines<R> {
    pub fn of(input: R) -> Self {
        Self::up_to(input, LONGEST)
    }

    /// With no line held over `most` bytes, its end not counted.
    pub fn up_to(input: R, most: usize) -> Self {
        Self {
            input,
            most,
            held: Vec::new(),
        }
    }

    /// The next line; None where the input ends.
    pub fn read(&mut self) -> io::Result<Option<Line<'_>>> {
        self.held.clear();
        let most = self.most as u64 + 1;
        let mut input = self.input.by_ref().take(most);
        let read = input.read_until(b'\n', &mut self.held)? as u64;
        let is_ended = self.held.last() == Some(&b'\n');
        if is_ended {
            self.held.pop();
        } else if read == most {
            // Not kept for the lines to come, which need no such room.
            self.held = Vec::new();
            let (rest, is_ended) = pass_line(&mut self.input)?;
            return Ok(Some(Line {
                said: None,
                length: read + rest,
                is_ended,
            }));
        }
        Ok((read > 0).then_some(Line {
            said: Some(&self.held),
            length: read,
            is_ended,
        }))
    }
}

/// Reads past the rest of a line: how many bytes, and whether it had an end.
fn pass_line(input: &mut impl BufRead) -> io::Result<(u64, bool)> {
    let mut passed = 0;
    loop {
        let buffer = input.fill_buf()?;
        if buffer.is_empty() {
            return Ok((passed, false));
        }
        let end = buffer.iter().position(|&b| b == b'\n');
        let length = end.map_or(buffer.len(), |at| at + 1);
        input.consume(length);
        passed += length as u64;
        if end.is_some() {
            return Ok((passed, true));
        }
    }
}

/// Each line of the file at `path` that `wanted` lets through, read as JSON.
/// One that is none (cut short, broken, not UTF-8) is skipped, so `wanted`
/// spares the parse of lines nobody needs.
pub fn each_json(
    path: &Path,
    wanted: impl Fn(&[u8]) -> bool,
    mut each: impl FnMut(&Value),
) -> io::Result<()> {
    let mut lines = Lines::of(BufReader::new(plain_file::regular(path)?));
    while let Some(line) = lines.read()? {
        let said = line.said.filter(|said| wanted(said));
        if let Some(value) = said.and_then(|said| serde_json::from_slice(said).ok()) {
            each(&value);
        }
    }
    Ok(())
}

/// The first line of the file at `path`; none in an empty one, or where it
/// is over the bound.
pub fn first(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut lines = Lines::of(BufReader::new(plain_file::regular(path)?));
    let line = lines.read()?;
    Ok(line.and_then(|line| line.said).map(<[u8]>::to_vec))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lines of `input` with a bound of four bytes, through a buffer
    /// smaller than that.
    fn read(input: &str) -> Vec<(Option<String>, u64, bool)> {
        let input = BufReader::with_capacity(3, input.as_bytes());
        let mut lines = Lines::up_to(input, 4);
        let mut all = Vec::new();
        while let Some(line) = lines.read().unwrap() {
            let said = line
                .said
                .map(|said| String::from_utf8(said.into()).unwrap());
            all.push((said, line.length, line.is_ended));
        }
        all
    }

    fn whole(said: &str, is_ended: bool) -> (Option<String>, u64, bool) {
        let length = said.len() + usize::from(is_ended);
        (Some(said.into()), length as u64, is_ended)
    }

    #[test]
    fn each_line_is_given_without_its_end_and_an_empty_one_too() {
        assert_eq!(read(""), []);
        let lines = [whole("a", true), whole("", true), whole("bc", false)];
        assert_eq!(read("a\n\nbc"), lines);
    }

    #[test]
    fn a_line_is_whole_up_to_the_bound_and_passed_over_past_it() {
        assert_eq!(read("abcd\ne\n"), [whole("abcd", true), whole("e", true)]);
        assert_eq!(read("abcd"), [whole("abcd", false)]);
        assert_eq!(read("abcde\ne\n"), [(None, 6, true), whole("e", true)]);
        let long = "x".repeat(50);
        assert_eq!(
            read(&format!("{long}\ne")),
            [(None, 51, true), whole("e", false)]
        );
        assert_eq!(read(&long), [(None, 50, false)]);
        assert_eq!(read("abcde"), [(None, 5, false)]);
    }

    /// The bound holds what is kept, whatever comes.
    #[test]
    fn no_more_than_the_bound_is_held() {
        let endless = io::repeat(b'x').take(64 * 1024 * 1024);
        let mut lines = Lines::up_to(BufReader::new(endless), 1000);
        let line = lines.read().unwrap().unwrap();
        assert_eq!((line.said, line.length), (None, 64 * 1024 * 1024));
        assert_eq!(lines.held.capacity(), 0);
    }

    #[test]
    fn only_wanted_lines_of_json_are_told() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.jsonl");
        std::fs::write(&path, "1\n{broken\n\n22\n\"\u{e9}\"\n3").unwrap();
        let mut told = Vec::new();
        each_json(
            &path,
            |line| line != b"22",
            |value| told.push(value.clone()),
        )
        .unwrap();
        assert_eq!(told, [Value::from(1), "\u{e9}".into(), 3.into()]);
        assert!(each_json(&dir.path().join("none"), |_| true, |_| {}).is_err());
        assert_eq!(first(&path).unwrap().as_deref(), Some(&b"1"[..]));
        std::fs::write(&path, "").unwrap();
        assert_eq!(first(&path).unwrap(), None);
    }
}
