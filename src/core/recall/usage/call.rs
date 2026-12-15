//! Which recall lookup a shell command makes, if any: `envai recall`, its
//! `--show` and `--commit`, and `envai handoff`, run where a command
//! starts on its first line (at its head, or after `;`, `|`, `&&`, `(`).
//! A mention is no call: `echo`, `grep`, a commit message or a heredoc's
//! body only name it. Help and the settings (`--set`, `--tune`, …) look
//! nothing up and are not counted.

use super::super::noise::first_line_parts;

const PROGRAM: &str = "envai";
const RECALL: &str = "recall";
const HANDOFF: &str = "handoff";
const SHOW: &str = "--show";
const COMMIT: &str = "--commit";
/// Words after which a call asks for help or changes a setting.
const NOT_A_LOOKUP: &[&str] = &[
    "--help",
    "-h",
    "--set",
    "--tune",
    "--untune",
    "--get-model",
    "--event",
];

/// One lookup an agent made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// A search, or one session's latest entries (`--session`).
    Search,
    Show,
    Commit,
    Handoff,
}

/// The lookup `command` makes, if it makes one.
pub fn call_of(command: &str) -> Option<Call> {
    first_line_parts(command).find_map(call_in_part)
}

fn call_in_part(part: &str) -> Option<Call> {
    let mut words = part
        .split_whitespace()
        .skip_while(|word| is_assignment(word));
    let program = words.next()?.trim_start_matches(['(', '$']);
    if program.rsplit('/').next() != Some(PROGRAM) {
        return None;
    }
    let verb = words.next()?;
    let args: Vec<&str> = words.collect();
    if args
        .iter()
        .any(|word| NOT_A_LOOKUP.contains(&flag_name(word)))
    {
        return None;
    }
    match verb {
        RECALL if has(&args, SHOW) => Some(Call::Show),
        RECALL if has(&args, COMMIT) => Some(Call::Commit),
        RECALL => Some(Call::Search),
        HANDOFF => Some(Call::Handoff),
        _ => None,
    }
}

fn has(args: &[&str], flag: &str) -> bool {
    args.iter().any(|word| flag_name(word) == flag)
}

/// `--show` of `--show=x#1`.
fn flag_name(word: &str) -> &str {
    word.split('=').next().unwrap_or(word)
}

/// `NAME=value` set for the command that follows it.
fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_its_show_its_commit_and_a_handoff_are_each_their_own_call() {
        assert_eq!(call_of("envai recall migration"), Some(Call::Search));
        assert_eq!(call_of("envai recall --session 4f03e3"), Some(Call::Search));
        assert_eq!(call_of("envai recall --show ab12cd34#7"), Some(Call::Show));
        assert_eq!(call_of("envai recall --show=ab12cd34#7"), Some(Call::Show));
        assert_eq!(call_of("envai recall --commit 1a2b3c4"), Some(Call::Commit));
        assert_eq!(call_of("envai handoff --max 3"), Some(Call::Handoff));
    }

    #[test]
    fn a_call_counts_at_the_head_of_any_part_of_the_first_line() {
        assert_eq!(
            call_of("cd ~/w && envai recall x 2>&1 | head"),
            Some(Call::Search)
        );
        assert_eq!(call_of("ls; envai recall --show a#1"), Some(Call::Show));
        assert_eq!(call_of("true | envai handoff"), Some(Call::Handoff));
        assert_eq!(call_of("(envai recall x)"), Some(Call::Search));
        assert_eq!(call_of("echo $(envai recall x)"), None);
        assert_eq!(call_of("NO_COLOR=1 envai recall x"), Some(Call::Search));
        assert_eq!(
            call_of("/opt/homebrew/bin/envai recall x"),
            Some(Call::Search)
        );
    }

    #[test]
    fn a_mention_is_no_call() {
        assert_eq!(call_of("echo \"run envai recall later\""), None);
        assert_eq!(call_of("grep -n 'envai recall' notes.md"), None);
        assert_eq!(call_of("git commit -m 'use envai recall'"), None);
        assert_eq!(call_of("cat <<'EOF' > a.toml\nenvai recall x\nEOF"), None);
        assert_eq!(call_of("codeglance recall x"), None);
        assert_eq!(call_of("$E recall x"), None);
        assert_eq!(call_of("envai doctor"), None);
        assert_eq!(call_of("envai"), None);
        assert_eq!(call_of(""), None);
    }

    #[test]
    fn help_and_settings_look_nothing_up() {
        assert_eq!(call_of("envai recall --help"), None);
        assert_eq!(call_of("envai handoff -h"), None);
        assert_eq!(call_of("envai recall --set on --profile work"), None);
        assert_eq!(call_of("envai recall --tune --yes"), None);
        assert_eq!(call_of("envai recall --get-model"), None);
        assert_eq!(call_of("envai recall --event"), None);
    }

    #[test]
    fn a_later_part_still_counts_after_a_part_that_is_no_call() {
        assert_eq!(
            call_of("envai recall --help; envai recall x"),
            Some(Call::Search)
        );
    }
}
