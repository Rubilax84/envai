//! Whether a shell command runs git to make a commit: `git commit`, `merge`,
//! `cherry-pick` or `revert`, at the start of any command of its script
//! (after `&&`, `||`, `;`, `|`, a bracket or a line break), past leading
//! `NAME=value`, `env` and git's own options. Only such a call's output is
//! read for git's commit line (`git_line`); every other call's output is
//! dropped unread.
//!
//! Words are split at blanks, quotes ignored: a quoted option value with a
//! blank (`git -c "user.name=A B" commit`) hides the commit, which only
//! loses its mark, and a separator inside quotes may start a command that
//! is not one, which still needs git's exact line to keep anything.

use super::shell_view;

/// The git commands that print `[<branch> <hash>] <subject>`.
const MAKING: &[&str] = &["commit", "merge", "cherry-pick", "revert"];
const GIT: &str = "git";
/// git's own options whose value is the next word.
const VALUED: &[&str] = &[
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--config-env",
];
/// Where one command of a script ends and the next begins.
const SEPARATORS: &[char] = &['\n', ';', '&', '|', '(', ')'];

/// Whether any command of `command`'s script is git making a commit.
pub(super) fn makes_commit(command: &str) -> bool {
    shell_view::unwrapped(command)
        .split(SEPARATORS)
        .any(is_making)
}

fn is_making(command: &str) -> bool {
    let mut words = command
        .split_whitespace()
        .skip_while(|word| *word == "env" || shell_view::is_assignment(word));
    let Some(program) = words.next() else {
        return false;
    };
    if program.rsplit('/').next() != Some(GIT) {
        return false;
    }
    while let Some(word) = words.next() {
        if !word.starts_with('-') {
            return MAKING.contains(&word);
        }
        if VALUED.contains(&word) {
            words.next();
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_making_a_commit_anywhere_in_the_script() {
        for command in [
            "git commit -m x",
            "git commit --amend --no-edit",
            "/usr/bin/git merge --no-ff topic",
            "git cherry-pick 1a2b3c4",
            "git revert HEAD",
            "git add -A && git commit -m 'Fix'",
            "cd app; git -C sub -c user.name=T --no-pager commit -q -m x",
            "GIT_AUTHOR_DATE=now env A=1 git commit -m x",
            "bash -lc 'git commit -m x'",
            "git status\ngit commit -F msg.txt",
            "git commit -m \"$(cat <<'EOF'\nSubject\nEOF\n)\"",
        ] {
            assert!(makes_commit(command), "{command}");
        }
    }

    #[test]
    fn any_other_command_is_not() {
        for command in [
            "",
            "echo '[main 1a2b3c4] Fix'",
            "printf 'git commit'",
            "python3 -c \"print(['bob', 'hunter2', 1764583200])\"",
            "git status",
            "git log --oneline",
            "git -C commit status",
            "git --no-pager",
            "gitk commit",
            "legit commit",
            "cat commit.txt",
        ] {
            assert!(!makes_commit(command), "{command}");
        }
    }
}
