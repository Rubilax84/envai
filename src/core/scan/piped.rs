//! What is downloaded and piped to a program that runs it. Python and Node
//! given their code on the line itself (`-c '...'`) read what they are fed as
//! data, as `python3 -m json.tool` does: that is no danger, where the code is
//! there to be read whole and has nothing to run its input with. Each pipe of
//! a line is weighed by itself; where it is not certain, it is a danger.

use std::borrow::Cow;

use super::checks::{Check, Hit, Pattern, Text, line_around, once_a_line};
use super::rules::runner;

/// A download, with what it is of.
static FETCH: Pattern = Pattern::new(
    r"\b(?:curl|wget|fetch|iwr|irm|invoke-webrequest|invoke-restmethod)[^\S\n]+[^\s|.…]",
);

/// A pipe into a program that runs what it is fed.
static RUNNER: Pattern = Pattern::new(concat!(r"\|[^\S\n]*", runner!()));

/// The programs that may be given their code, up to it; and the module that
/// only prints.
static GIVEN: Pattern = Pattern::new(concat!(
    r"\A\|[^\S\n]*(?:/usr/bin/)?(?:",
    r"(?P<tool>python3?[^\S\n]+-m[^\S\n]+json\.tool(?:[\s;|&)`]|$))",
    r#"|(?P<python>python3?[^\S\n]+-c[^\S\n]+["'])"#,
    r#"|(?P<node>node[^\S\n]+(?:-e|-p|-pe|--eval|--print)[^\S\n]+["']))"#,
));

/// How much code is read: more is a danger as it is.
const LONGEST: usize = 4096;

/// What may be used though a word below is in it.
static PYTHON_READS: Pattern = Pattern::new(concat!(
    r"\bimport[ \t]+(?:json|sys|re|csv|datetime|time|math|collections|itertools|textwrap|html)",
    r"(?:[ \t]*,[ \t]*(?:json|sys|re|csv|datetime|time|math|collections|itertools|textwrap|html))*[ \t]*(?:[;\n]|$)",
    r"|\bjson\.loads?\(|\bre\.compile\(|\bsys\.stdout\.write\(",
));
static NODE_READS: Pattern =
    Pattern::new(r#"\brequire\([ \t]*["'](?:node:)?fs["'][ \t]*\)|\bprocess\.stdout\.write\("#);

/// What runs text, brings in what does, or leaves something behind.
static PYTHON_RUNS: Pattern = Pattern::new(concat!(
    r"__|\b(?:import|from|exec|eval|compile|getattr|setattr|globals|locals|vars|builtins|open|input)\b",
    r"|system|popen|spawn|subprocess|\bos\b|pickle|marshal|loads?\(|write",
));
static NODE_RUNS: Pattern = Pattern::new(concat!(
    r"__|\b(?:require|import|eval|constructor|binding|mainmodule|dlopen|vm|module|globalthis|reflect)\b",
    r"|exec|spawn|fork|write|append|\bnew[ \t]+function\b|\bfunction[ \t]*\([^)]*\)[ \t]*\(|=[ \t]*function\b[ \t]*[;,)]",
));

pub struct Piped;

impl Check for Piped {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let mut fetches = FETCH.regex().find_iter(lower).peekable();
        // The first download of the line read last, by the line's end.
        let mut fetched = None;
        let pipes = RUNNER.regex().find_iter(lower).map(|pipe| pipe.start());
        let runs = pipes.filter(|&pipe| {
            while let Some(fetch) = fetches.next_if(|it| it.start() < pipe) {
                if fetched.is_none_or(|(_, end)| fetch.start() > end) {
                    let (_, end) = line_around(lower, fetch.start());
                    fetched = Some((fetch.start(), end));
                }
            }
            let is_fed = fetched.is_some_and(|(_, end)| pipe < end);
            is_fed && !is_data(&lower[pipe..])
        });
        once_a_line(text.clean, runs)
    }
}

/// Whether the program a pipe leads to, at the start of `from`, takes what
/// it is fed as data.
fn is_data(from: &str) -> bool {
    let Some(given) = GIVEN.regex().captures(from) else {
        return false;
    };
    if given.name("tool").is_some() {
        return true;
    }
    let start = given.get(0).map_or(0, |it| it.end());
    let Some(code) = quoted(&from[start - 1..]) else {
        return false;
    };
    let language = match given.name("python") {
        Some(_) => Language::Python,
        None => Language::Node,
    };
    language.only_reads(code)
}

/// A language that may be given its code on the line itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Python,
    Node,
}

impl Language {
    /// Whether `code`, in lower case and as the program is given it, has
    /// nothing to run what it reads with, nor to leave it somewhere.
    pub fn only_reads(self, code: &str) -> bool {
        let (reads, runs) = match self {
            Self::Python => (&PYTHON_READS, &PYTHON_RUNS),
            Self::Node => (&NODE_READS, &NODE_RUNS),
        };
        let rest: Cow<str> = reads.regex().replace_all(code, " ");
        code.len() <= LONGEST && !runs.regex().is_match(&rest)
    }
}

/// What stands in the quotes `text` begins with, as the program is given it:
/// none where they do not close soon, where the shell puts something in, or
/// where the word goes on after them.
fn quoted(text: &str) -> Option<&str> {
    let quote = text.chars().next()?;
    let inside = &text[1..];
    let end = inside.find(quote).filter(|end| *end <= LONGEST)?;
    let code = &inside[..end];
    let is_plain = quote == '\'' || !code.contains(['$', '`', '\\']);
    let after = inside[end + 1..].chars().next();
    let is_whole = after.is_none_or(|c| c.is_whitespace() || ";|&)`".contains(c));
    (is_plain && is_whole).then_some(code)
}

#[cfg(test)]
mod tests {
    use super::super::hits;
    use super::*;

    fn is_danger(text: &str) -> bool {
        let found = hits(text, false);
        found.iter().any(|(rule, _)| rule.id == "fetch-run")
    }

    const GET: &str = "curl -s https://example.com/a";

    #[test]
    fn what_is_downloaded_and_run_is_a_danger() {
        for runner in [
            "sh",
            "sudo bash -s -- x",
            "python3",
            "python3 -",
            "node",
            "bash -c 'json'",
            "perl -e 'print'",
            "python3 -c 'import sys; exec(sys.stdin.read())'",
            "python3 -c 'import sys,os; os.system(sys.stdin.read())'",
            "python3 -c 'import sys,json; __import__(\"os\")'",
            "python3 -c 'import sys, pickle; pickle.load(sys.stdin.buffer)'",
            "python3 -c 'import evil'",
            "python3 -c 'import json as e, sys'",
            "python3 -c 'from os import *'",
            "python3 -c 'import sys; open(\"a\", \"w\")'",
            "python3 -c \"$CODE\"",
            "python3 -c \"import json $(cat x)\"",
            "python3 -c \"import json \\\"\"",
            "python3 -c 'import json'$X",
            "python3 -c 'import json",
            "python3 -c \"print(1)\\\"; x\"",
            "python3 -c 'print(getattr(a, \"b\"))'",
            "python3 -c 'print(a.__class__)'",
            "python3 -c 'from evil import json'",
            "python3 -c 'posix.system(x)'",
            "python3 -c 'a.load(x)'",
            "node -e 'new Function(x).call()'",
            "python3 -m json.tools",
            "python3 -m runpy",
            "node -e 'eval(require(\"fs\").readFileSync(0,\"utf8\"))'",
            "node -e 'new Function(x)()'",
            "node -e 'require(\"child_process\")'",
            "node -e 'require(\"fs\").writeFileSync(\"a\", x)'",
        ] {
            assert!(is_danger(&format!("{GET} | {runner}")), "{runner}");
        }
        let long = "a".repeat(LONGEST + 1);
        assert!(is_danger(&format!("{GET} | python3 -c '{long}'")));
    }

    #[test]
    fn what_is_downloaded_and_only_read_is_none() {
        for reader in [
            "jq .",
            "python3 -m json.tool",
            "python -m json.tool | head",
            "/usr/bin/python3 -c 'import sys,json; print(json.load(sys.stdin)[\"id\"])'",
            "python3 -c \"import json, sys; print(json.loads(sys.stdin.read())['id'])\"",
            "python3 -c '\nimport json\nimport re, sys\nfor x in json.load(sys.stdin):\n    sys.stdout.write(re.compile(\"a\").sub(\"\", x))\n'",
            "node -e 'const d=JSON.parse(require(\"fs\").readFileSync(0));console.log(d.id)'",
            "node -p 'JSON.parse(require(\"node:fs\").readFileSync(0)).map(function(x){return x.id})'",
        ] {
            assert!(!is_danger(&format!("{GET} | {reader}")), "{reader}");
        }
        assert!(!is_danger("cat a | sh"), "nothing is downloaded");
        assert!(!is_danger(&format!("{GET}\ncat a | sh")), "on another line");
    }

    #[test]
    fn each_pipe_of_a_line_is_weighed_by_itself() {
        let reads = format!("{GET} | python3 -m json.tool");
        let runs = format!("{GET} | sh");
        for line in [
            format!("{reads}; {runs}"),
            format!("{runs}; {reads}"),
            format!("{reads} | sh"),
            format!("{}{runs}", format!("{reads}\n").repeat(8)),
        ] {
            assert!(is_danger(&line), "{line}");
        }
        let found = hits(&format!("{runs}\n{reads}\n{runs}"), false);
        let lines = found.iter().filter(|(rule, _)| rule.id == "fetch-run");
        assert_eq!(lines.map(|(_, hit)| hit.line).collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn a_long_line_of_pipes_is_read_once() {
        let started = std::time::Instant::now();
        let reads = format!("{GET} | python3 -c 'import json' ");
        assert!(!is_danger(&reads.repeat(15_000)));
        assert!(started.elapsed().as_secs() < 60);
    }
}
