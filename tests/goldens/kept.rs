//! The pictures in `tests/fixtures/screens`: one file for each board and
//! depth of colour, with every size it is drawn at.

use std::collections::BTreeSet;
use std::path::PathBuf;

/// Set, the pictures are written anew instead of compared.
const RENEW: &str = "ENVAI_RENEW_GOLDENS";
const HOW: &str = "cargo test --test goldens";

pub fn renewing() -> bool {
    std::env::var_os(RENEW).is_some_and(|value| !value.is_empty())
}

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/screens")
}

/// The file of a board; `board` begins with the skin where it is not the
/// first one.
fn file(board: &str, depth: &str) -> String {
    format!("{board}.{depth}.txt")
}

/// Writes `drawn` where the pictures are being renewed; else says how it
/// differs from the one kept, if it does.
pub fn check(board: &str, depth: &str, drawn: &str) -> Result<(), String> {
    let name = file(board, depth);
    let path = dir().join(&name);
    if renewing() {
        return std::fs::write(&path, drawn).map_err(|error| format!("{name}: {error}"));
    }
    let kept = std::fs::read_to_string(&path).map_err(|error| format!("{name}: {error}"))?;
    match difference(&kept, drawn) {
        None => Ok(()),
        Some(difference) => Err(format!("{name}, {difference}")),
    }
}

/// The first line that differs, under the size it belongs to.
fn difference(kept: &str, drawn: &str) -> Option<String> {
    if kept == drawn {
        return None;
    }
    let (kept, drawn): (Vec<_>, Vec<_>) = (kept.lines().collect(), drawn.lines().collect());
    let at = (0..kept.len().max(drawn.len())).find(|&n| kept.get(n) != drawn.get(n));
    let at = at.unwrap_or(kept.len());
    let size = kept
        .iter()
        .take(at + 1)
        .rfind(|line| line.starts_with("== "));
    let line = |lines: &[&str]| lines.get(at).copied().unwrap_or("(nothing)").to_owned();
    Some(format!(
        "{} line {}\n  kept:  {}\n  drawn: {}",
        size.unwrap_or(&""),
        at + 1,
        line(&kept),
        line(&drawn)
    ))
}

/// What to say when `wrong` screens are not as kept.
pub fn verdict(wrong: &[String]) -> String {
    format!(
        "{} screens are not as kept:\n{}\n\nMeant? {RENEW}=1 {HOW} writes them anew; read the diff.",
        wrong.len(),
        wrong.join("\n")
    )
}

/// The files there are and those the boards have, where they are not the same.
pub fn strays(boards: &[String], depths: &[&str]) -> Vec<String> {
    let there: BTreeSet<String> = std::fs::read_dir(dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    let wanted = boards
        .iter()
        .flat_map(|b| depths.iter().map(|d| file(b, d)));
    let wanted: BTreeSet<String> = wanted.collect();
    there.symmetric_difference(&wanted).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_difference_is_told_with_its_size_and_both_lines() {
        assert_eq!(difference("== 1x1\na\n", "== 1x1\na\n"), None);
        let told = difference("== 1x1\na\n== 2x2\nb\n", "== 1x1\na\n== 2x2\nc\n").unwrap();
        assert_eq!(told, "== 2x2 line 4\n  kept:  b\n  drawn: c");
        let longer = difference("== 1x1\na\n", "== 1x1\na\nb\n").unwrap();
        assert!(longer.contains("kept:  (nothing)"), "{longer}");
        assert!(difference("a", "a\n").is_some(), "the last newline too");
    }
}
