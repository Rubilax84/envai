//! Git's own line for a commit it made, `[<branch> <hash>] <subject>`: the one
//! thing recall keeps of a tool's output, cut to `[<branch> <hash>]`, so
//! `recall --commit` can still tell the call that made a commit.

use super::commit::{SHA_MAX, SHA_MIN};

/// The bracket of git's commit line and the hash in it; `None` for any other line.
pub(super) fn commit_mark(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let close = line.strip_prefix('[')?.find(']')? + 1;
    let inside = &line[1..close];
    let mut words = inside.split_whitespace().rev();
    let (hash, _branch) = (words.next()?, words.next()?);
    let hex = hash.bytes().all(|b| b.is_ascii_hexdigit());
    (hex && (SHA_MIN..=SHA_MAX).contains(&hash.len())).then_some((&line[..=close], hash))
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
    }
}
