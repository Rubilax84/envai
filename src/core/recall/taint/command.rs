//! Whether a shell command reaches the network or a mailbox. Each simple
//! command of every line is read as the shell would run it: past the
//! assignments that set its variables, the keywords that open a branch or a
//! loop, and the wrappers that run another program (`timeout 5 curl`,
//! `bash -c 'curl …'`). A command substitution (`$(…)`, backticks) and a
//! subshell are commands of their own, so `X=$(curl …)` fetches. Quotes are
//! not followed, so a word that only reads like a fetcher taints too: that
//! costs an excerpt, never a leak.

use crate::core::recall::shell_view::is_assignment;

/// Programs a shell call reads the network or a mailbox with.
const FETCHERS: &[&str] = &[
    "curl",
    "wget",
    "gh",
    "glab",
    "http",
    "https",
    "xh",
    "httpie",
    "lynx",
    "w3m",
    "links",
    "aria2c",
    "himalaya",
    "mutt",
    "neomutt",
    "mail",
    "fetchmail",
    "jira",
    "linear",
];
/// Words before a program that run it rather than name it, with their
/// flags, a count or a duration (`timeout 5`, `nice -n 10`) and, for `env`,
/// assignments.
const RUNNERS: &[&str] = &[
    "env", "sudo", "time", "exec", "command", "nice", "nohup", "timeout", "xargs",
];
/// Shells whose `-c` script is the command they run.
const SHELLS: &[&str] = &["bash", "sh", "zsh", "dash"];
/// Words that open a branch or a loop before the command it tests or runs.
const KEYWORDS: &[&str] = &[
    "if", "then", "elif", "else", "while", "until", "do", "!", "{",
];
/// Where one simple command ends and the next begins: a list, a pipe, a
/// subshell or a substitution.
const SEPARATORS: &[char] = &['\n', ';', '|', '&', '(', ')', '`'];
const QUOTES: &[char] = &['\'', '"'];

/// Whether any simple command of `command` runs a fetcher.
pub(super) fn fetches(command: &str) -> bool {
    command
        .split(SEPARATORS)
        .filter_map(program)
        .any(|program| FETCHERS.contains(&program))
}

/// The name of the program one simple command runs, if it runs one.
fn program(simple: &str) -> Option<&str> {
    let mut words = simple.split_whitespace().peekable();
    loop {
        let word = words.next()?;
        match word {
            _ if is_assignment(word) => skip_quoted_value(word, &mut words),
            _ if KEYWORDS.contains(&word) => {}
            _ if RUNNERS.contains(&word) => {
                while words.next_if(|next| is_option(next)).is_some() {}
            }
            _ if SHELLS.contains(&name(word)) && words.peek().is_some_and(|f| runs_script(f)) => {
                while words.next_if(|next| next.starts_with('-')).is_some() {}
            }
            _ => return Some(name(word)),
        }
    }
}

/// The rest of an assignment whose quoted value holds blanks.
fn skip_quoted_value<'a>(word: &str, words: &mut impl Iterator<Item = &'a str>) {
    let value = word.split_once('=').map_or("", |(_, value)| value);
    let Some(quote) = value.chars().next().filter(|c| QUOTES.contains(c)) else {
        return;
    };
    if value.len() > 1 && value.ends_with(quote) {
        return;
    }
    for next in words.by_ref() {
        if next.ends_with(quote) {
            return;
        }
    }
}

/// A runner's own word: a flag, a count or duration, or `env`'s assignment.
fn is_option(word: &str) -> bool {
    word.starts_with('-') || word.starts_with(|c: char| c.is_ascii_digit()) || is_assignment(word)
}

/// A shell flag that takes a script: `-c`, `-lc`, `-ec`...
fn runs_script(flag: &str) -> bool {
    flag.starts_with('-') && !flag.starts_with("--") && flag.contains('c')
}

/// A program word as a name: its quotes off and its folder dropped.
fn name(word: &str) -> &str {
    let bare = word.trim_matches(QUOTES);
    bare.rsplit('/').next().unwrap_or(bare)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fetchers_it_found_before_still_taint() {
        for command in [
            "curl -s https://example.com",
            "cd x && gh issue view 2",
            "FOO=1 glab issue view 2 --comments",
            "sudo /usr/bin/wget x",
            "ls | (curl x)",
            "ls\ncurl x",
            "make && gh pr view",
        ] {
            assert!(fetches(command), "{command}");
        }
        for command in ["cargo test", "echo curl", "grep curl notes.txt", ""] {
            assert!(!fetches(command), "{command}");
        }
    }

    #[test]
    fn a_leading_assignment_is_passed_and_a_substitution_is_a_command() {
        for command in [
            "X=$(curl https://e.com)",
            "X=`curl https://e.com`",
            "A=1 B=2 curl x",
            "X=\"a b c\" curl x",
            "X='a b' gh issue view 1",
            "echo \"$(gh api user)\"",
        ] {
            assert!(fetches(command), "{command}");
        }
        for command in ["X=$(date) echo hi", "X=\"curl x\" ls", "X= ls"] {
            assert!(!fetches(command), "{command}");
        }
    }

    #[test]
    fn a_wrapper_s_inner_command_is_read() {
        for command in [
            "timeout 5 curl x",
            "timeout 10s curl x",
            "xargs -n1 curl",
            "ls | xargs wget",
            "env A=1 -i curl x",
            "nice -n 10 curl x",
            "command curl x",
            "bash -c 'curl x'",
            "sh -c \"gh pr view\"",
            "bash -lc 'cd x && curl y'",
            "/bin/bash -c 'curl x'",
        ] {
            assert!(fetches(command), "{command}");
        }
        for command in [
            "timeout 5 cargo test",
            "xargs rm",
            "bash -c 'cargo test'",
            "bash curl.sh",
            "bash --norc x",
        ] {
            assert!(!fetches(command), "{command}");
        }
    }

    #[test]
    fn a_branch_or_a_loop_tests_and_runs_commands() {
        for command in [
            "if curl -s x | grep y; then echo ok; fi",
            "if true; then curl x; fi",
            "while gh run view 1; do sleep 1; done",
            "until false; do wget x; done",
            "if ! curl x; then exit 1; fi",
            "{ curl x; }",
        ] {
            assert!(fetches(command), "{command}");
        }
        assert!(!fetches("if test -f x; then echo ok; else ls; fi"));
    }
}
