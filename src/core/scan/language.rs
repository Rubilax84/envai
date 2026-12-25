//! Python and Node given their code on the command line: whether that code
//! only reads what it is fed. It does where nothing in it can run its input
//! or leave something behind. What stands in a Python string runs nothing by
//! itself, so a word there is no sign of anything; where it is not certain,
//! the code is taken to do more than read.

use std::borrow::Cow;

use super::checks::Pattern;

/// How much code is read: more is not looked through.
pub const LONGEST: usize = 4096;

/// Modules that compute and read, and give no way to run a text.
macro_rules! module {
    () => {
        concat!(
            r"(?:json|sys|re|csv|datetime|time|math|collections|itertools|textwrap|html",
            r"|hashlib|hmac|base64|binascii|zlib|statistics|string|decimal|fractions",
            r"|functools|unicodedata|difflib|pprint|random|uuid|calendar|struct|heapq",
            r"|bisect|ipaddress|ast|tomllib|urllib\.parse|html\.parser",
            r"|xml\.etree\.elementtree|xml\.dom\.minidom)",
        )
    };
}
macro_rules! imported {
    () => {
        concat!(module!(), r"(?:[ \t]+as[ \t]+\w+)?")
    };
}

/// What may be used though a word below is in it. The names taken from a
/// module stay, to be looked at as any other. A file is only read where it
/// is opened by its name alone.
static PYTHON_READS: Pattern = Pattern::new(concat!(
    r"\bimport[ \t]+",
    imported!(),
    r"(?:[ \t]*,[ \t]*",
    imported!(),
    r")*[ \t]*(?:[;\n]|\z)",
    r"|\bfrom[ \t]+",
    module!(),
    r"[ \t]+import\b",
    r"|\bjson\.loads?\(|\bre\.compile\(|\bsys\.stdout\.write\(",
    r#"|\b__name__\b|\bopen\([ \t]*""[ \t]*\)"#,
));
static NODE_READS: Pattern =
    Pattern::new(r#"\brequire\([ \t]*["'](?:node:)?fs["'][ \t]*\)|\bprocess\.stdout\.write\("#);

/// What runs text, brings in what does, or leaves something behind. A name
/// that begins with `_` may be a module another one holds (`random._os`).
static PYTHON_RUNS: Pattern = Pattern::new(concat!(
    r"__|\b_[a-z]|\b(?:import|from|exec|eval|compile|getattr|setattr|globals|locals|vars|builtins|open|input|breakpoint|modules)\b",
    r"|system|popen|spawn|subprocess|exec[vl]|\bos\b|pickle|marshal|loads?\(|write",
));
static NODE_RUNS: Pattern = Pattern::new(concat!(
    r"__|\b(?:require|import|eval|constructor|binding|mainmodule|dlopen|vm|module|globalthis|reflect)\b",
    r"|exec|spawn|fork|write|append|getbuiltin|\bnew[ \t]+function\b|\bfunction[ \t]*\([^)]*\)[ \t]*\(|=[ \t]*function\b[ \t]*[;,)]",
));

/// A language that may be given its code on the line itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Python,
    Node,
}

/// What a flag before the code does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    /// Changes nothing about what is run.
    Plain,
    /// The next word is the code.
    Code,
}

impl Language {
    /// By the name of its program.
    pub fn of(program: &str) -> Option<Self> {
        match program {
            "python" | "python3" => Some(Self::Python),
            "node" => Some(Self::Node),
            _ => None,
        }
    }

    /// What `flag`, as it is written, does; none where that is not known.
    /// Python's `-i` runs what it is fed once the code is done.
    pub fn flag(self, flag: &str) -> Option<Flag> {
        match self {
            Self::Node => ["-e", "-p", "-pe", "--eval", "--print"]
                .contains(&flag)
                .then_some(Flag::Code),
            Self::Python => {
                let letters = flag.strip_prefix('-').filter(|it| !it.is_empty())?;
                let (letters, kind) = match letters.strip_suffix('c') {
                    Some(before) => (before, Flag::Code),
                    None => (letters, Flag::Plain),
                };
                letters
                    .chars()
                    .all(|c| "IEsSBuOPq".contains(c))
                    .then_some(kind)
            }
        }
    }

    /// Whether `code`, as the program is given it, has nothing to run what
    /// it reads with, nor to leave it somewhere.
    pub fn only_reads(self, code: &str) -> bool {
        if code.len() > LONGEST {
            return false;
        }
        let lower = code.to_ascii_lowercase();
        let (code, reads, runs) = match self {
            Self::Python => match without_strings(&lower) {
                Some(code) => (Cow::Owned(code), &PYTHON_READS, &PYTHON_RUNS),
                None => return false,
            },
            // A name in a string is as good as one outside: `a["constructor"]`.
            Self::Node => (Cow::Borrowed(lower.as_str()), &NODE_READS, &NODE_RUNS),
        };
        let rest = reads.regex().replace_all(&code, " ");
        !runs.regex().is_match(&rest)
    }
}

/// Python `code` with nothing left in its strings and comments. What an
/// f-string holds stays: there is code in it. None where a string does not
/// close.
fn without_strings(code: &str) -> Option<String> {
    let mut kept = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find(['\'', '"', '#']) {
        kept.push_str(&rest[..at]);
        let from = &rest[at..];
        if from.starts_with('#') {
            rest = &from[from.find('\n').unwrap_or(from.len())..];
            continue;
        }
        let quote = &from[..1];
        let triple = quote.repeat(3);
        let quote = match from.starts_with(&triple) {
            true => triple.as_str(),
            false => quote,
        };
        let inside = &from[quote.len()..];
        let end = closed(inside, quote)?;
        match holds_code(&kept) {
            true => kept.push_str(&format!("\" {} \"", &inside[..end])),
            false => kept.push_str("\"\""),
        }
        rest = &inside[end + quote.len()..];
    }
    kept.push_str(rest);
    Some(kept)
}

/// Where the string that `text` goes on with closes.
fn closed(text: &str, quote: &str) -> Option<usize> {
    let mut from = 0;
    loop {
        let at = from + text[from..].find(|c| c == '\\' || c == '\n' || quote.starts_with(c))?;
        let here = &text[at..];
        if here.starts_with(quote) {
            return Some(at);
        }
        if here.starts_with('\n') && quote.len() == 1 {
            return None;
        }
        // What is after a backslash closes nothing.
        let next = here.chars().take(1 + usize::from(here.starts_with('\\')));
        from = at + next.map(char::len_utf8).sum::<usize>();
    }
}

/// Whether the string that comes after `before` is one with code in it, by
/// the letters it is marked with (`f"..."`, `rf"..."`, `t"..."`).
fn holds_code(before: &str) -> bool {
    let start = before.trim_end_matches(|c: char| c.is_alphanumeric() || c == '_');
    let mark = &before[start.len()..];
    mark.len() <= 2 && mark.contains(['f', 't'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_that_only_reads_is_told() {
        for code in [
            "import json",
            "import sys,json,hashlib;print(hashlib.sha1(sys.stdin.read().encode()).hexdigest())",
            "import re as r, sys; print(r.findall('a', sys.stdin.read()))",
            "from collections import Counter\nimport sys\nprint(Counter(sys.stdin))",
            "import sys, xml.dom.minidom as m; m.parseString(sys.stdin.read())",
            "import urllib.parse; print(urllib.parse.quote('a'))",
            // Words of a string, whichever way it is written.
            "import json,sys; d=json.load(sys.stdin); print(d['input'], d[\"open\"], 'os')",
            "print('it\\'s open', r'\\w open', b'exec', '''a\n'open' ''', \"\"\"eval\"\"\")",
            "print(1) # exec it\nprint(2)",
            "print(f'{a} left')",
            "print(type(a).__name__)",
            "import json; a = json.load(open('/tmp/a.json'))",
            "",
        ] {
            assert!(Language::Python.only_reads(code), "{code}");
        }
    }

    #[test]
    fn python_that_may_do_more_is_told() {
        for code in [
            "exec(a)",
            "print('a'); exec(a)",
            "print(f'{exec(a)}')",
            "print(rf\"{eval(a)}\")",
            "print('\\''); exec(a); print('')",
            "print('a' 'b', exec(a), 'c')",
            "'''a''';exec(a)",
            "# a\nexec(a)",
            "print('#'); exec(a)",
            // Not certain where it ends.
            "print('a",
            "print('a\nb')",
            "print('''a')",
            // By another name, or out of a module that holds it.
            "from sys import modules as m; m['os']",
            "import sys; sys.modules['os'].execvp(a, b)",
            "import random; random._os.remove(a)",
            "from random import _os as o; o.remove(a)",
            "import json, evil",
            "import json as j, evil as e",
            "import jsonx",
            "from evil import json",
            "from os import path",
            "import sys; breakpoint()",
            "a.execvp(b)",
            "open('a', 'w')",
            "open(a)",
            "open('a').write(b)",
            "a.__class__",
            "import urllib.request",
        ] {
            assert!(!Language::Python.only_reads(code), "{code}");
        }
        let long = format!("print('{}')", "a".repeat(LONGEST));
        assert!(!Language::Python.only_reads(&long));
    }

    #[test]
    fn node_is_read_with_its_strings() {
        let node = Language::Node;
        assert!(node.only_reads("JSON.parse(require('fs').readFileSync(0)).id"));
        for code in [
            "a['constructor']('b')()",
            "process.getBuiltinModule('child_process')",
            "eval(a)",
        ] {
            assert!(!node.only_reads(code), "{code}");
        }
    }

    #[test]
    fn a_flag_is_known_as_it_is_written() {
        let python = |flag| Language::Python.flag(flag);
        assert_eq!(python("-c"), Some(Flag::Code));
        assert_eq!(python("-Ic"), Some(Flag::Code));
        assert_eq!(python("-I"), Some(Flag::Plain));
        assert_eq!(python("-uB"), Some(Flag::Plain));
        for flag in ["-i", "-ic", "-", "-m", "-X", "--c", "c", ""] {
            assert_eq!(python(flag), None, "{flag}");
        }
        assert_eq!(Language::Node.flag("-pe"), Some(Flag::Code));
        assert_eq!(Language::Node.flag("-r"), None);
        assert_eq!(Language::of("node"), Some(Language::Node));
        assert_eq!(Language::of("python3"), Some(Language::Python));
        assert_eq!(Language::of("ruby"), None);
    }
}
