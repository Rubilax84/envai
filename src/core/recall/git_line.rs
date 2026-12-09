//! Git's own line for a commit it made, `[<branch> <hash>] <subject>`: the one
//! thing recall keeps of a tool's output, and only of a call that ran git to
//! make a commit (`git_call`). Only git's exact shape is taken: `<branch>` a
//! ref name or `detached HEAD`, then ` (root-commit)` on the first commit, a
//! lowercase hash with at least one letter (a word of digits is a number,
//! a date or an id), the bracket at most `MARK_MAX` bytes. Of the line only
//! the bracket is kept, never the subject, so `recall --commit` can still
//! tell the call that made a commit.

use super::commit::{SHA_MAX, SHA_MIN};

/// The longest bracket taken: a long branch name and a whole SHA-256 hash.
const MARK_MAX: usize = 192;
const DETACHED: &str = "detached HEAD";
const ROOT_COMMIT: &str = " (root-commit)";
/// What git refuses in a ref name (`git check-ref-format`), besides controls.
const NOT_IN_REF: &[u8] = b" ~^:?*[\\";

/// The bracket of git's commit line and the hash in it; `None` for any other line.
pub(super) fn commit_mark(line: &str) -> Option<(&str, &str)> {
    let close = line.strip_prefix('[')?.find(']')? + 1;
    let after = &line[close + 1..];
    if close >= MARK_MAX || !(after.is_empty() || after.starts_with(' ')) {
        return None;
    }
    let (head, hash) = line[1..close].rsplit_once(' ')?;
    let head = head.strip_suffix(ROOT_COMMIT).unwrap_or(head);
    let named = head == DETACHED || is_ref_name(head);
    (named && is_hash(hash)).then_some((&line[..=close], hash))
}

/// Only git's commit brackets of an output, one a line; empty when it has none.
pub(super) fn commit_marks(output: &str) -> String {
    output
        .lines()
        .filter_map(commit_mark)
        .map(|(mark, _)| mark)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Lowercase hexadecimal as git prints it, with a letter among the digits.
fn is_hash(word: &str) -> bool {
    let bytes = word.as_bytes();
    (SHA_MIN..=SHA_MAX).contains(&bytes.len())
        && bytes.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        && bytes.iter().any(u8::is_ascii_lowercase)
}

/// A branch name git would take: no blank, control or pattern character, no
/// `..`, `@{` or `//`, no part starting with `.`, no `-` first, no `/`, `.`
/// or `.lock` last.
fn is_ref_name(name: &str) -> bool {
    let refused = |b: &u8| b.is_ascii_control() || NOT_IN_REF.contains(b);
    !name.is_empty()
        && name != "@"
        && !name.starts_with('-')
        && !name.as_bytes().iter().any(refused)
        && !["..", "@{", "//"].iter().any(|bad| name.contains(bad))
        && !name.split('/').any(|part| part.starts_with('.'))
        && ![".lock", "/", "."].iter().any(|end| name.ends_with(end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_bracket_of_git_commit_lines_and_nothing_else() {
        let output = "[main 1a2b3c4] Fix the lease\n 2 files changed\n\
                      [detached HEAD 0123abcd] wip\n[INFO] 1a2b3c4\n[x zzzzzzz] no\n[only 1a2b3c4] ok";
        assert_eq!(
            commit_marks(output),
            "[main 1a2b3c4]\n[detached HEAD 0123abcd]\n[only 1a2b3c4]"
        );
        assert_eq!(commit_mark("[main 1a2b3c] short"), None);
        assert_eq!(commit_mark("[1a2b3c4] one word"), None);
        assert_eq!(commit_mark("no bracket 1a2b3c4"), None);
        assert_eq!(commit_mark("[main 1a2b3c4"), None);
        assert_eq!(commit_marks("secret output only"), "");
        assert_eq!(commit_marks("[main 1a2b3c4]\r\nok"), "[main 1a2b3c4]");
    }

    #[test]
    fn takes_git_s_three_shapes_exactly() {
        for line in [
            "[main 1a2b3c4] Fix",
            "[feat/x-1.2 1a2b3c4d5e] Fix",
            "[main (root-commit) 1a2b3c4] First",
            "[detached HEAD (root-commit) 1a2b3c4] First",
            "[main 1a2b3c4]",
        ] {
            let hash = commit_mark(line).map(|(_, hash)| hash);
            assert!(hash.is_some_and(|h| h.starts_with("1a2b3c4")), "{line}");
        }
        for line in [
            " [main 1a2b3c4] indented",
            "[main 1a2b3c4]glued",
            "[main  1a2b3c4] two blanks",
            "[main 1A2B3C4] capitals",
        ] {
            assert_eq!(commit_mark(line), None, "{line}");
        }
    }

    #[test]
    fn a_word_of_digits_is_no_hash_and_a_list_or_sentence_no_branch() {
        for line in [
            "['bob', 'hunter2', 1764583200]",
            "['bob', 'hunter2', 1764583200a]",
            "[admin hunter2 20261201]",
            "[admin hunter2 2026120a]",
            "[admin 20261201] log",
            "[a..b 1a2b3c4] x",
            "[-x 1a2b3c4] x",
            "[.hidden 1a2b3c4] x",
            "[x/.hidden 1a2b3c4] x",
            "[x.lock 1a2b3c4] x",
            "[x/ 1a2b3c4] x",
            "[x. 1a2b3c4] x",
            "[a//b 1a2b3c4] x",
            "[a@{1 1a2b3c4] x",
            "[@ 1a2b3c4] x",
            "[a:b 1a2b3c4] x",
            "[a\tb 1a2b3c4] x",
        ] {
            assert_eq!(commit_mark(line), None, "{line}");
        }
    }

    #[test]
    fn a_bracket_longer_than_git_s_is_not_taken() {
        let branch = |len: usize| "b".repeat(len);
        let hash = "1a2b3c4";
        let fits = format!("[{} {hash}] x", branch(MARK_MAX - hash.len() - 3));
        assert!(commit_mark(&fits).is_some());
        let long = format!("[{} {hash}] x", branch(MARK_MAX - hash.len() - 2));
        assert_eq!(commit_mark(&long), None);
        let huge = format!("[{} {hash}] x", branch(100_000));
        assert_eq!(commit_mark(&huge), None);
    }
}
