//! A script that runs an AI agent's command line with no person to answer
//! it: `claude -p`, `gemini -p`, `codex exec`, `cursor-agent -p`, `q chat
//! --no-interactive`. The s1ngularity packages did this to make the agents
//! on a computer hunt its keys and wallets. Such a line is a caution; with
//! the agent's asking turned off, or a prompt that asks for secrets, on the
//! same line, a danger.

use super::checks::{Check, Hit, Pattern, Text, line_around, once_a_line};
use super::rules::NO_PERMISSION_CHECKS;
use super::secret_words;

/// The words between a program and the flag that makes it run alone: its
/// other flags, each with a value or none, quoted or not, as a shell, an
/// array of a script (`'claude', ['--x', '-p'`) or a list writes them.
macro_rules! flags {
    () => {
        concat!(
            r#"(?:(?:[^\S\n]|['",\[])+-{1,2}[a-z][a-z0-9-]*"#,
            r#"(?:(?:=|[^\S\n]+)(?:"[^"\n]*"|'[^'\n]*'|[^\s'",\]-][^\s'",\]]*))?)*?(?:[^\S\n]|['",\[])+"#,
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
    r"|\|[ \t]*(?P<piped>claude|gemini|agy|codex)[ \t]*(?m:$)",
    r"|\b(?P<document>claude|gemini|agy|codex)[ \t]*<<",
));

/// The rule this file reads for.
pub const RULE: &str = "drives-agent";

pub fn invocation(line: &str) -> bool {
    DRIVES.regex().is_match(line)
}

/// What on the line turns more of the agent's asking off than
/// `NO_PERMISSION_CHECKS` knows.
static ASKING_OFF: Pattern = Pattern::new(concat!(
    r#"--trust-all-tools\b|--approval-mode(?:=|[^\S\n]+)['"]?yolo"#,
    r"|\bcursor-agent\b[^\n]*[^\w-]--force\b",
    r#"|\bgemini\b[^\n]*[\s'"\[,]-y(?:[^\w-]|$)"#,
));

/// Whether `line`, in small letters, turns an agent's asking off.
pub fn asking_off(line: &str) -> bool {
    NO_PERMISSION_CHECKS.regex().is_match(line) || ASKING_OFF.regex().is_match(line)
}

static INPUT: Pattern = Pattern::new(r#"<<-?\s*['"]?(\w+)"#);

/// How many calls of one line are weighed each by itself. More are told of as
/// the worst: no honest line has so many, and each is weighed by all its line.
const MANY: usize = 100;

/// Fires on a line that drives an agent: `armed`, only where its asking is
/// off or its prompt asks for secrets; else only where neither is.
pub struct Driven {
    pub armed: bool,
}

impl Check for Driven {
    fn find(&self, text: &Text) -> Vec<Hit> {
        once_a_line(text.clean, self.starts(text))
    }
}

impl Driven {
    /// Where each such call starts.
    pub fn starts<'a>(&self, text: &Text<'a>) -> impl Iterator<Item = usize> + use<'a> {
        let armed = self.armed;
        let lower = text.lower;
        let calls = DRIVES.regex().captures_iter(lower);
        let mut remaining = lower.len();
        // The line of the last call, by its end, and how many it has had.
        let mut on_line = (0, 0);
        calls.filter_map(move |caps| {
            let bare = caps.name("piped").or_else(|| caps.name("document"));
            let call = bare.unwrap_or_else(|| caps.get(0).unwrap());
            on_line = match on_line {
                (end, calls) if call.start() < end => (end, calls + 1),
                _ => (line_around(lower, call.start()).1, 1),
            };
            if on_line.1 > MANY {
                return armed.then_some(call.start());
            }
            let (from, to) = line_around(lower, call.start());
            let line = &lower[from..to];
            let off = asking_off(line);
            let mut end = call.end().min(to);
            if lower[..end].ends_with('<') {
                end -= 1;
            }
            let after = &lower[end..to];
            let before = &lower[from..call.start()];
            if caps.name("piped").is_some()
                && (before.trim_start().starts_with('|') || before.trim_end().ends_with("||"))
            {
                return None;
            }
            let pipe = before
                .trim_end()
                .strip_suffix('|')
                .and_then(|s| s.rsplit([';', '|', '&']).next())
                .is_some_and(|s| !s.trim().is_empty() && secret_words::named_in(s));
            let here = after.contains("<<")
                && INPUT.regex().captures(after).is_some_and(|caps| {
                    let body = &lower[to..];
                    body.lines()
                        .skip(1)
                        .take_while(|l| l.trim() != &caps[1])
                        .map_while(|l| {
                            remaining = remaining.checked_sub(l.len() + 1)?;
                            Some(l)
                        })
                        .any(secret_words::named_in)
                });
            let asks = pipe || here || prompt(after).is_some_and(secret_words::named_in);
            ((off || asks) == armed).then_some(call.start())
        })
    }
}

/// The prompt a call is given: the first word after its flags, quoted with
/// `'` or `"` as a shell or a script passes it. A word not quoted is a
/// variable or a file, and no prompt to read.
fn prompt(after: &str) -> Option<&str> {
    let mut rest = after;
    let mut takes_value = false;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let quote = rest.chars().next()?;
        let (word, next) = match quote {
            '\'' | '"' => {
                let inside = &rest[1..];
                let close = inside.find(quote).unwrap_or(inside.len());
                (&inside[..close], inside.get(close + 1..).unwrap_or(""))
            }
            c if c == '-' || takes_value => {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                (&rest[..end], &rest[end..])
            }
            _ => return None,
        };
        if takes_value {
            takes_value = false;
        } else if matches!(
            word,
            "--model"
                | "-m"
                | "--output-format"
                | "--input-format"
                | "--permission-mode"
                | "--allowedtools"
                | "--allowed-tools"
                | "--disallowedtools"
                | "--disallowed-tools"
                | "--tools"
                | "--append-system-prompt"
                | "--system-prompt"
                | "--system-prompt-file"
                | "--append-system-prompt-file"
                | "--profile"
                | "-p"
                | "-c"
                | "--config"
                | "--add-dir"
                | "--cwd"
                | "--cd"
                | "--sandbox"
                | "-s"
                | "--ask-for-approval"
                | "-a"
                | "--image"
                | "-i"
                | "--output-schema"
                | "--output-last-message"
                | "-o"
                | "--color"
                | "--enable"
                | "--disable"
                | "--approval-mode"
                | "--include-directories"
                | "--extensions"
                | "-e"
                | "--mcp-config"
                | "--settings"
                | "--agent"
                | "--agents"
                | "--max-turns"
                | "--max-budget-usd"
                | "--fallback-model"
                | "--session-id"
                | "--resume"
                | "--plugin-dir"
                | "--json-schema"
                | "--effort"
                | "--permission-prompt-tool"
                | "--local-provider"
                | "--remote"
                | "--remote-auth-token-env"
                | "--label"
                | "--name"
                | "--settings-sources"
                | "--betas"
                | "--allowed-mcp-server-names"
                | "--policy"
                | "--session-id-file"
        ) {
            takes_value = true;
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

    #[test]
    fn a_line_of_many_calls_is_told_of_as_the_worst_without_weighing_each() {
        let told = |text: &str| {
            // All of it is in small letters already.
            let text = Text {
                raw: text,
                clean: text,
                lower: text,
                markup: false,
            };
            let of = |armed| Driven { armed }.starts(&text).count();
            (of(true), of(false))
        };
        let call = "claude -p hi; ";
        assert_eq!(told(&call.repeat(MANY)), (0, MANY));
        assert_eq!(told(&call.repeat(MANY + 1)), (1, MANY));
        let lines = format!("{call}\n").repeat(MANY + 1);
        assert_eq!(told(&lines), (0, MANY + 1), "counted by the line");
        let two = format!("{}\n{call}", call.repeat(MANY + 1));
        assert_eq!(told(&two), (1, MANY + 1), "the next line starts anew");
        let started = std::time::Instant::now();
        told(&call.repeat(20_000));
        // Weighed each by the whole line it is 5 GB.
        assert!(started.elapsed().as_secs() < 60);
    }
}
