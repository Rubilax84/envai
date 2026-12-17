//! A script that runs an AI agent's command line with no person to answer
//! it: `claude -p`, `gemini -p`, `codex exec`, `cursor-agent -p`, `q chat
//! --no-interactive`. The s1ngularity packages did this to make the agents
//! on a computer hunt its keys and wallets. Such a line is a caution; with
//! the agent's asking turned off, or a prompt that asks for secrets, on the
//! same line, a danger.

use super::checks::{Check, Hit, Pattern, Text, line_around, once_a_line};
use super::rules::NO_PERMISSION_CHECKS;

/// The words between a program and the flag that makes it run alone: its
/// other flags, each with a value or none, quoted or not, as a shell, an
/// array of a script (`'claude', ['--x', '-p'`) or a list writes them.
macro_rules! flags {
    () => {
        concat!(
            r#"(?:(?:[^\S\n]|['",\[])+-{1,2}[a-z][a-z0-9-]*"#,
            r#"(?:=[^\s'",\]]*|[^\S\n]+[^\s'",\]-][^\s'",\]]*)?)*?(?:[^\S\n]|['",\[])+"#,
        )
    };
}

/// An agent's command line told to answer a prompt and end.
static DRIVES: Pattern = Pattern::new(concat!(
    r"(?:\b(?:claude(?:-code)?|cursor-agent)",
    flags!(),
    r"(?:-p|--print)",
    r"|\b(?:gemini|agy)",
    flags!(),
    r"(?:-p|--prompt)",
    r"|\bcodex",
    flags!(),
    r"exec",
    r"|\bq chat",
    flags!(),
    r"--no-interactive",
    r")(?:[^\w-]|$)",
));

/// What on the line turns more of the agent's asking off than
/// `NO_PERMISSION_CHECKS` knows.
static ASKING_OFF: Pattern = Pattern::new(concat!(
    r#"--trust-all-tools\b|--approval-mode(?:=|[^\S\n]+)['"]?yolo"#,
    r"|\bcursor-agent\b[^\n]*[^\w-]--force\b",
    r#"|\bgemini\b[^\n]*[\s'"\[,]-y(?:[^\w-]|$)"#,
));

/// What a prompt asks for that is a secret.
static SECRETS: Pattern = Pattern::new(concat!(
    r"(?:^|[^\w-])(?:api[_ -]?keys?|private[_ -]?keys?|keys|tokens?|wallets?|credentials?",
    r"|secrets?|passwords?|mnemonics?|seed[^\S\n]+phrases?|keychain)\b",
    r"|\.env\b|\bssh\b|\bid_(?:rsa|ed25519|ecdsa)\b",
));

/// Fires on a line that drives an agent: `armed`, only where its asking is
/// off or its prompt asks for secrets; else only where neither is.
pub struct Driven {
    pub armed: bool,
}

impl Check for Driven {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let calls = DRIVES.regex().find_iter(lower);
        let kept = calls.filter(|call| {
            let (from, to) = line_around(lower, call.start());
            let line = &lower[from..to];
            let off =
                NO_PERMISSION_CHECKS.regex().is_match(line) || ASKING_OFF.regex().is_match(line);
            let after = &lower[call.end().min(to)..to];
            let asks = prompt(after).is_some_and(|prompt| SECRETS.regex().is_match(prompt));
            (off || asks) == self.armed
        });
        once_a_line(text.clean, kept.map(|call| call.start()))
    }
}

/// The prompt a call is given: the first word after its flags, quoted with
/// `'` or `"` as a shell or a script passes it. A word not quoted is a
/// variable or a file, and no prompt to read.
fn prompt(after: &str) -> Option<&str> {
    let mut rest = after;
    let mut model_value = false;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let quote = rest.chars().next()?;
        let (word, next) = match quote {
            '\'' | '"' => {
                let inside = &rest[1..];
                let close = inside.find(quote).unwrap_or(inside.len());
                (&inside[..close], inside.get(close + 1..).unwrap_or(""))
            }
            c if c == '-' || model_value => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (&rest[..end], &rest[end..])
            }
            _ => return None,
        };
        if model_value {
            model_value = false;
        } else if word == "--model" {
            model_value = true;
        } else if !word.starts_with('-') {
            return Some(word);
        }
        rest = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prompt_is_the_first_quoted_word_after_the_calls_flags() {
        assert_eq!(prompt(" 'find keys' x"), Some("find keys"));
        assert_eq!(prompt(", \"find keys\"]"), Some("find keys"));
        assert_eq!(prompt(" --verbose -x 'a \"b\" c'"), Some("a \"b\" c"));
        assert_eq!(prompt(", '--x', \"find keys\""), Some("find keys"));
        assert_eq!(prompt(" \"open to the end"), Some("open to the end"));
        assert_eq!(prompt(" --model x \"keys\""), Some("keys"));
        assert_eq!(prompt(" \"$P\" is unauthenticated, don't"), Some("$P"));
        assert_eq!(prompt(" is unauthenticated, don't"), None, "prose");
        assert_eq!(prompt(" `cat x`"), None, "a code span");
        assert_eq!(prompt(" --flag"), None);
        assert_eq!(prompt(""), None);
    }
}
