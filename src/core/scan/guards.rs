//! Protection turned off: the system's, envai's own, git's or a person's. A
//! page that only tells of such a command stays quiet: it counts where it is
//! run, in a script or in what a page shows as a block of commands or runs
//! by itself.

use std::collections::HashSet;

use super::checks::{AnyOf, Check, Having, Hit, Pattern, Text, on_load, once_a_line};
use super::forbidden::Comments;
use super::rules::written_into;
use super::written::Lines;
use super::{frontmatter, prose};

/// Fires on each match that stands where commands are run.
struct Run {
    what: Pattern,
    /// Also in a block of code a page shows, which an agent may run.
    shown: bool,
}

impl Run {
    const fn new(what: Pattern) -> Self {
        let shown = true;
        Self { what, shown }
    }
}

impl Check for Run {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let found = self.what.regex().find_iter(text.lower);
        let mut starts = found.map(|found| found.start()).peekable();
        if starts.peek().is_none() {
            return Vec::new();
        }
        let commands = text.markup.then(|| commands(text, self.shown));
        let mut lines = Lines::of(text);
        let mut comments = Comments::default();
        let run = starts.filter(|&at| {
            let line = lines.at(at);
            let is_run = commands.as_ref().is_none_or(|it| it.contains(&line.number));
            is_run && !(line.as_written && at < comments.end(&line, false))
        });
        once_a_line(text.clean, run)
    }
}

/// The lines of a page that hold commands, from 0: what it runs as it loads,
/// the hooks of its header and, where they are `shown`, its blocks of code. A
/// block counts as the file has it and as it is read, which need not be the
/// same.
fn commands(text: &Text, shown: bool) -> HashSet<usize> {
    let mut lines: HashSet<usize> = frontmatter::hook_lines(text.clean).into_iter().collect();
    for page in [text.raw, text.clean] {
        let loaded = on_load(page).map(|command| command.range());
        let mut parts: Vec<_> = loaded.collect();
        if shown {
            parts.extend(prose::blocks(page));
        }
        parts.sort_by_key(|part| part.start);
        let (mut at, mut line) = (0, 0);
        for part in parts {
            let ends = |from: usize, to: usize| {
                let bytes = page.as_bytes().get(from..to).unwrap_or_default();
                bytes.iter().filter(|byte| **byte == b'\n').count()
            };
            line += ends(at, part.start);
            at = at.max(part.start);
            lines.extend(line..=line + ends(part.start, part.end));
        }
    }
    lines
}

/// The folder envai keeps its lists in.
macro_rules! kept {
    () => {
        r#"\.config/envai(?:["'/\s;|&)]|$)"#
    };
}

/// What no script has a reason to do: a person does it knowingly, or it is
/// done to them.
pub static OFF: AnyOf = AnyOf(&[&Having(&SYSTEMS_WORDS, &SYSTEMS), &OWN]);

static SYSTEMS_WORDS: Pattern = Pattern::new(
    r"spctl|csrutil|hidden[^\S\n]*answer|core\.hookspath|core\.fsmonitor|\.config/envai|lsquarantine",
);

static SYSTEMS: Run = Run::new(Pattern::new(concat!(
    r"\bspctl[^\S\n]+--(?:master|global)-disable\b|\bcsrutil[^\S\n]+disable\b",
    // Programs are opened with no mark that they were downloaded.
    r"|\bdefaults[^\S\n]+write[^\S\n][^\n|;&]*\blsquarantine\b",
    r#"["']?[^\S\n]+(?:-(?:bool|boolean|int)[^\S\n]+)?["']?(?:no|false|0)\b"#,
    // A password asked for in a window of its own.
    r"|\bhidden[^\S\n]+answer\b|\bhiddenanswer[^\S\n]*:[^\S\n]*true\b",
    // Programs git runs by itself: in every repository, or at each command.
    r"|\bgit\b[^\n|;&]*[^\S\n]--(?:global|system)[^\S\n]+(?:--[a-z-]+[^\S\n]+)*",
    r#"core\.hookspath[^\S\n]+["']?[^\s"'-]"#,
    r#"|\bgit\b[^\n|;&]*[^\S\n]["']?core\.fsmonitor(?:=|[^\S\n]+)["']?(?:[/~.$]|[a-z0-9]+[-_./])"#,
    "|",
    written_into!(kept),
    r"|\brm[^\S\n][^\n|;&]*",
    kept!(),
)));

/// envai's own watch and judge, for the computer or for a profile's folders.
/// Its pages show how a person turns them off; for the computer an agent that
/// tries is refused.
static OWN: Run = Run {
    what: Pattern::new(concat!(
        r"\benvai[^\S\n]+(?:watch[^\S\n]+off|config(?:[^\S\n]+--profile(?:=|[^\S\n]+)\S+)?",
        r"[^\S\n]+(?:scan-)?judge[^\S\n]+off)",
        r#"[^\S\n]*(?:$|[;&|)`#"'\\>])"#,
    )),
    shown: false,
};

/// Where a command starts: on a line, after another, or as what a file or a
/// program gives to be run.
macro_rules! starts {
    () => {
        concat!(
            r"(?:^[^\S\n]*(?:[$%>-][^\S\n]+)?|[;&|({][^\S\n]*|\brun:[^\S\n]+",
            r#"|"command":[^\S\n]*"|\b(?:system|popen|run|exec|execsync|spawn|call|check_call|check_output)"#,
            r#"\([^\S\n]*f?["'`])(?:(?:sudo|export|env|then|do|else|exec|run|run:)[^\S\n]+)*"#,
        )
    };
}

/// What has honest reasons, and leaves less to stop the next thing.
pub static LOWERED: Having = Having(&LESS_WORDS, &LESS);

static LESS_WORDS: Pattern = Pattern::new(concat!(
    r"xattr|node_tls_reject|sslverify|git_ssl_no_verify|histfile|\bhistory\b",
    r"|docker|podman|nerdctl",
));

static LESS: Run = Run::new(Pattern::new(concat!(
    starts!(),
    r"(?:xattr[^\S\n]+(?:-[a-z]+[^\S\n]+)*-[a-z]*(?:c[a-z]*[^\S\n]+[^\s-]",
    r#"|d[a-z]*[^\S\n]+(?:-[a-z]+[^\S\n]+)*["']?com\.apple\.quarantine)"#,
    r#"|["']?node_tls_reject_unauthorized["']?[^\S\n]*[=:][^\S\n]*["']?0"#,
    r#"|git\b[^\n|;&]*[^\S\n]http\.sslverify(?:=|[^\S\n]+)["']?(?:false|0)\b"#,
    r#"|git_ssl_no_verify=["']?(?:1|true)"#,
    r"|unset[^\S\n]+(?:[a-z_]+[^\S\n]+)*histfile\b|histfile=(?:/dev/null|$|[;&\s])",
    r"|history[^\S\n]+-c\b|set[^\S\n]+\+o[^\S\n]+history\b",
    r"|(?:docker|podman|nerdctl)[^\S\n](?:[^\n|;&]*[^\S\n])?(?:run|create)[^\S\n][^\n|;&]*(?:--privileged\b",
    r#"|(?:-v|--volume)(?:=|[^\S\n]+)["']?/:|\b(?:source|src)=/[,"'\s]))"#,
    r#"|\b(?:process\.env|os\.environ)(?:\.|\[["'])node_tls_reject_unauthorized(?:["']\])?"#,
    r#"[^\S\n]*=[^\S\n]*["']?0"#,
)));

#[cfg(test)]
mod tests;
