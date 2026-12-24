//! A long encoded run, and the one kind of it that can be read: the map of
//! its sources that a tool which builds scripts leaves in them. It is let be
//! only once it is decoded and the rules find nothing in what it holds. What
//! they find is told of; what does not decode is a run like any other.

use std::ops::Range;

use serde_json::Value;

use super::checks::{Check, Hit, Pattern, Text, once_a_line};
use super::written::Lines;
use super::{HITS, contextual};

/// Fires on a line with a long encoded run.
pub struct LongRun;

static RUN: Pattern = Pattern::new(r"[a-z0-9+/]{200,}={0,2}|(?:\\x[0-9a-f]{2}){20,}");

/// What stands before a map, and how far back it is looked for.
static MAP: Pattern =
    Pattern::new(r"[#@] ?sourcemappingurl=data:application/json(?:;charset=utf-?8)?;base64,$");
const BEFORE: usize = 80;
/// What a map inside a map begins with: it is not decoded in its turn.
const INNER: &str = "sourcemappingurl=data:";

impl Check for LongRun {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let mut lines = Lines::of(text);
        let mut told: Option<usize> = None;
        let mut hits: Vec<Hit> = Vec::new();
        for run in RUN.regex().find_iter(text.lower) {
            if hits.len() == HITS {
                break;
            }
            // The line is told of already.
            if told.is_some_and(|end| run.start() <= end) {
                continue;
            }
            let line = lines.at(run.start());
            let sources = match line.as_written {
                true => sources(text, run.range()),
                false => None,
            };
            let inside = sources.map(|sources| contextual(&sources, false, None));
            if inside.as_ref().is_some_and(Vec::is_empty) {
                continue;
            }
            let mut hit = once_a_line(text.clean, std::iter::once(run.start()));
            if let Some((rule, found)) = inside.and_then(|found| found.into_iter().next())
                && let Some(hit) = hit.first_mut()
            {
                hit.excerpt = format!("in its source map, {}: {}", rule.id, found.excerpt);
            }
            hits.append(&mut hit);
            told = Some(line.from + line.text.len());
        }
        hits
    }
}

/// All the text in the map that the run at `run` is, each piece on lines of
/// its own; none where it is no map, or not all of it can be read.
fn sources(text: &Text, run: Range<usize>) -> Option<String> {
    let mut near = run.start.saturating_sub(BEFORE);
    while !text.lower.is_char_boundary(near) {
        near += 1;
    }
    let after = &text.clean[run.end..];
    let ends = after.is_empty() || after.starts_with(char::is_whitespace);
    if !ends || !MAP.regex().is_match(&text.lower[near..run.start]) {
        return None;
    }
    let map = serde_json::from_slice(&decoded(&text.clean[run])?).ok()?;
    let mut sources = String::new();
    gather(&map, &mut sources);
    let nested = sources.to_ascii_lowercase().contains(INNER);
    (!nested).then_some(sources)
}

/// Adds each string of `value` to `all`, the names of its fields too.
fn gather(value: &Value, all: &mut String) {
    match value {
        Value::String(text) => add(text, all),
        Value::Array(each) => each.iter().for_each(|it| gather(it, all)),
        Value::Object(fields) => {
            for (name, value) in fields {
                add(name, all);
                gather(value, all);
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn add(text: &str, all: &mut String) {
    all.push_str(text);
    all.push('\n');
}

/// The bytes that `text` is the base64 of, with its `=` or without.
fn decoded(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for four in text.chunks(4) {
        let mut bits = 0u32;
        for sign in four {
            bits = bits << 6 | u32::from(six(*sign)?);
        }
        let missing = 4 - four.len();
        if missing > 2 {
            return None;
        }
        bits <<= 6 * missing;
        bytes.extend_from_slice(&bits.to_be_bytes()[1..4 - missing]);
    }
    Some(bytes)
}

/// What one sign of base64 stands for.
fn six(sign: u8) -> Option<u8> {
    match sign {
        b'A'..=b'Z' => Some(sign - b'A'),
        b'a'..=b'z' => Some(sign - b'a' + 26),
        b'0'..=b'9' => Some(sign - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
