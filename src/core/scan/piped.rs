//! What is downloaded and piped to a program that runs it. Python and Node
//! given their code on the line itself (`-c '...'`) read what they are fed as
//! data, as `python3 -m json.tool` does: that is no danger, where the code is
//! there to be read whole and has nothing to run its input with. Each pipe of
//! a line is weighed by itself; where it is not certain, it is a danger.

use std::borrow::Cow;

use super::checks::{Check, Hit, Pattern, Text, line_around, once_a_line};
use super::language::{Flag, LONGEST, Language};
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
    r#"|(?P<python>python3?(?:[^\S\n]+-[a-z]+)+[^\S\n]+["'])"#,
    r#"|(?P<node>node[^\S\n]+(?:-e|-p|-pe|--eval|--print)[^\S\n]+["']))"#,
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
            is_fed && !is_data(&lower[pipe..], &text.clean[pipe..])
        });
        once_a_line(text.clean, runs)
    }
}

/// Whether the program a pipe leads to, at the start of `from`, takes what
/// it is fed as data; `clean` is the same place as it is written.
fn is_data(from: &str, clean: &str) -> bool {
    let Some(given) = GIVEN.regex().captures(from) else {
        return false;
    };
    if given.name("tool").is_some() {
        return true;
    }
    let start = given.get(0).map_or(0, |it| it.end());
    let language = match given.name("python") {
        Some(_) => Language::Python,
        None => Language::Node,
    };
    // Up to the quote the code begins with: the pipe, the program, its flags.
    let flags = clean[..start - 1].split_whitespace();
    let flags = flags.skip_while(|word| !word.starts_with('-'));
    let flags: Option<Vec<Flag>> = flags.map(|flag| language.flag(flag)).collect();
    let is_given = flags.is_some_and(|flags| {
        flags.iter().position(|flag| *flag == Flag::Code) == flags.len().checked_sub(1)
    });
    is_given && quoted(&clean[start - 1..]).is_some_and(|code| language.only_reads(&code))
}

/// What stands in the quotes `text` begins with, as the program is given it:
/// none where they do not close soon, where the shell puts something in, or
/// where the word goes on after them.
fn quoted(text: &str) -> Option<Cow<'_, str>> {
    let quote = text.chars().next()?;
    let inside = &text[1..];
    let (code, end) = match quote {
        '\'' => {
            let near = inside.bytes().take(LONGEST + 1);
            let end = near.into_iter().position(|byte| byte == b'\'')?;
            (Cow::Borrowed(&inside[..end]), end)
        }
        _ => unescaped(inside)?,
    };
    let after = inside[end + 1..].chars().next();
    let is_whole = after.is_none_or(|c| c.is_whitespace() || ";|&)`".contains(c));
    is_whole.then_some(code)
}

/// What double quotes that `text` goes on with hold, and where they close.
fn unescaped(text: &str) -> Option<(Cow<'_, str>, usize)> {
    let mut code = String::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if at > LONGEST {
            return None;
        }
        let next = chars.peek().map(|(_, next)| *next);
        match (c, next) {
            ('"', _) => return Some((Cow::Owned(code), at)),
            ('`', _) => return None,
            ('$', Some(next)) if is_put_in(next) => return None,
            ('\\', Some('\n')) => _ = chars.next(),
            ('\\', Some(next)) if "\"\\$`".contains(next) => {
                code.push(next);
                chars.next();
            }
            _ => code.push(c),
        }
    }
    None
}

/// Whether a `$` with `next` after it is something the shell puts in.
pub fn is_put_in(next: char) -> bool {
    next.is_ascii_alphanumeric() || "_{(@*#?!-$[".contains(next)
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
            "python3 -i -c 'import json'",
            "python3 -ic 'import json'",
            "python3 -I 'import json'",
            "python3 -c -I 'import json'",
            "python3 -m x -c 'import json'",
            "python3 -c 'import sys; breakpoint()'",
            "python3 -c \"print('\\$X'); exec(a)\"",
            "python3 -c \"print('$X')\"",
            "python3 -c \"print('`x`')\"",
            "python3 -c 'from os import *'",
            "python3 -c 'import sys; open(\"a\", \"w\")'",
            "python3 -c \"$CODE\"",
            "python3 -c \"import json $(cat x)\"",
            "python3 -c \"import json \\\"\"",
            "python3 -c \"import json \\\"",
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
            "python3 -c 'import json as e, sys'",
            "python3 -I -c 'import sys,json,hashlib;print(hashlib.sha1(b\"a\"))'",
            "python3 -Ic 'import json'",
            "python3 -c \"import sys,re;print(re.sub('\\\\s+$', \\\"open\\\", sys.stdin.read()))\"",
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
