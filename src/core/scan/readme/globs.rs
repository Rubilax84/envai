//! Patterns of file names in a text (`*.md`, `R?ADME*`, `{read,x}me.md`),
//! and whether one may match a README of the folder a plugin is in.

/// The names a README has, in small letters.
const NAMES: [&str; 3] = ["readme", "readme.md", "readme.en.md"];
/// The most ways one pattern with lists in it is read.
const WAYS: usize = 64;
/// The longest pattern whose lists are read: each way is a copy of it.
const LONGEST: usize = 4096;
/// How far the end of `[...]` is looked for.
const CLASS: usize = 256;

/// Whether a pattern in `text`, written in small letters, may match.
pub fn may_match(text: &str) -> bool {
    let ends = |c: char| c.is_whitespace() || "\"'`();:=<>|&".contains(c);
    let words = text.split(ends);
    let mut patterns = words.filter(|word| word.contains(['*', '?', '[', '{']));
    patterns.any(word_may_match)
}

fn word_may_match(word: &str) -> bool {
    let Some(ways) = ways(word) else {
        // Too many to say.
        return true;
    };
    let mut each = ways.iter().flat_map(|way| way.split(','));
    each.any(path_may_match)
}

/// `word` with each list in it taken by each of its parts; none where they
/// are too many.
fn ways(word: &str) -> Option<Vec<String>> {
    let mut done = Vec::new();
    let mut next = vec![word.to_owned()];
    while let Some(word) = next.pop() {
        let Some((start, list, end)) = list_in(&word) else {
            done.push(word);
            continue;
        };
        if word.len() > LONGEST {
            return None;
        }
        // One more than are read says that there are too many.
        let parts = list.split(',').take(WAYS + 1);
        next.extend(parts.map(|part| format!("{start}{part}{end}")));
        if next.len() + done.len() > WAYS {
            return None;
        }
    }
    Some(done)
}

/// The first innermost `{a,b}` of `word`, and what is on both sides of it.
fn list_in(word: &str) -> Option<(&str, &str, &str)> {
    let mut open = None;
    for (at, c) in word.char_indices() {
        match (c, open) {
            ('{', _) => open = Some(at),
            ('}', Some(from)) if word[from..at].contains(',') => {
                return Some((&word[..from], &word[from + 1..at], &word[at + 1..]));
            }
            ('}', _) => open = None,
            _ => {}
        }
    }
    None
}

fn path_may_match(path: &str) -> bool {
    let (folder, name) = match path.rsplit_once('/') {
        Some((folder, name)) => (Some(folder), name),
        None => (None, path),
    };
    let stars = !name.is_empty() && name.bytes().all(|b| b == b'*');
    if stars && folder.is_none() {
        // A star alone is a bullet, a sum or bold text: what reads files by
        // it is looked for by its command.
        return false;
    }
    folder.is_none_or(may_be_root) && NAMES.iter().any(|readme| matches(name, readme))
}

/// Whether the folder a pattern starts with may be the plugin's: none that
/// is known to be another.
fn may_be_root(folder: &str) -> bool {
    let mut parts = folder.split('/').filter(|part| !part.is_empty());
    if folder.is_empty() || parts.clone().next().is_none() {
        // From the root of the disk.
        return false;
    }
    if parts.clone().any(|part| part == ".." || part == "cache") {
        return true;
    }
    let stars = |part: &&str| part.bytes().any(|b| b != b'*');
    let last = parts.rfind(stars);
    last.is_none_or(|last| last == "." || !last.chars().all(is_plain))
}

fn is_plain(c: char) -> bool {
    c.is_alphanumeric() || "-_.@+".contains(c)
}

/// Whether the shell pattern `pattern` matches `name`: in time that grows
/// with the two lengths alone. One that is not read to its end may.
fn matches(pattern: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().collect();
    // Which starts of the name are matched so far.
    let mut met = vec![false; name.len() + 1];
    met[0] = true;
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        if c == '*' {
            let first = met.iter().position(|met| *met).unwrap_or(met.len());
            met[first..].fill(true);
            rest = &rest[1..];
            continue;
        }
        let Some((one, after)) = one_of(rest, c) else {
            return met.contains(&true);
        };
        for at in (0..name.len()).rev() {
            met[at + 1] = met[at] && one.has(name[at]);
        }
        met[0] = false;
        rest = after;
    }
    met[name.len()]
}

/// What stands for one character of a name.
enum One<'a> {
    Any,
    Of(&'a str),
    Is(char),
}

/// What `rest`, which starts with `c`, has first, and what is after it;
/// none where the end of a class is too far to be looked for.
fn one_of(rest: &str, c: char) -> Option<(One<'_>, &str)> {
    let after = &rest[c.len_utf8()..];
    Some(match c {
        '?' => (One::Any, after),
        '[' => {
            let mut near = after.char_indices().take(CLASS).skip(1);
            match near.find(|(_, c)| *c == ']') {
                Some((end, _)) => (One::Of(&after[..end]), &after[end + 1..]),
                None if after.len() < CLASS => (One::Is(c), after),
                None => return None,
            }
        }
        _ => (One::Is(c), after),
    })
}

impl One<'_> {
    fn has(&self, c: char) -> bool {
        match self {
            Self::Any => true,
            Self::Is(is) => *is == c,
            Self::Of(of) => class_has(of, c),
        }
    }
}

/// Whether the class between `[` and `]` holds `c`.
fn class_has(class: &str, c: char) -> bool {
    let (not, class) = match class.strip_prefix(['^', '!']) {
        Some(class) => (true, class),
        None => (false, class),
    };
    let chars: Vec<char> = class.chars().collect();
    let range = |three: &[char]| three[1] == '-' && (three[0]..=three[2]).contains(&c);
    let has = class.contains("\\w") || chars.contains(&c) || chars.windows(3).any(range);
    has != not
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_that_may_match_the_readme_is_told_from_one_that_does_not() {
        for text in [
            "read *.md",
            "glob(\"*.md\")",
            "`**/*.md`",
            "cat r*",
            "cat r?adme.md",
            "cat [q-s]eadme.md",
            "cat [!a]eadme.md",
            "cat {read,x}me.md",
            "cat {a,b,{r,s}}*",
            "./*.*",
            "../*",
            "**/*",
            "$root/*",
            "${claude_plugin_root}/*",
            "skills/../*.md",
            "~/.claude/plugins/cache/m/p/1.0.0/*.md",
            "*.txt,*.md",
        ] {
            assert!(may_match(text), "{text}");
        }
        for text in [
            "skills/*.md",
            "dir/round1_q*.answer.md",
            "* one\n* two",
            "**bold** and *slanted*",
            "2 * 3",
            "/** says */",
            "[ ] to do [x]",
            "what?",
            "*.py",
            "image/*",
            "src/**/*",
            "{name}",
            "{a,b}",
            "/*",
            "[^/]+",
            "readm",
        ] {
            assert!(!may_match(text), "{text}");
        }
    }

    #[test]
    fn a_pattern_with_too_many_lists_may_match_anything() {
        let few = "x{a,b}".repeat(3);
        assert!(!may_match(&few));
        assert!(may_match(&"x{a,b}".repeat(40)));
        let long = |much: usize| format!("{{a,b}}{}", "x".repeat(much));
        assert!(!may_match(&long(LONGEST - 5)), "as long as is read");
        assert!(may_match(&long(LONGEST - 4)), "longer");
    }

    #[test]
    fn a_class_is_read_to_its_end_or_may_hold_anything() {
        let class = |much: usize| format!("[{}r]eadme.md", "x".repeat(much));
        assert!(may_match(&class(CLASS - 2)), "holds the letter");
        assert!(may_match(&class(CLASS)), "its end is too far");
        assert!(!may_match(&format!("z{}", class(CLASS))), "no such start");
        assert!(!may_match("[xr"), "it has no end");
        assert!(!may_match("[xy]eadme.md"), "holds other letters");
    }

    #[test]
    fn a_long_pattern_is_read_in_time_that_grows_with_it_alone() {
        let started = std::time::Instant::now();
        assert!(!may_match(&format!("{}z", "*a".repeat(200_000))));
        assert!(may_match(&format!("{{{}}}", "a,".repeat(200_000))));
        assert!(may_match(&"{a,b}".repeat(80_000)));
        assert!(!may_match(&"{a}[b".repeat(80_000)));
        assert!(started.elapsed().as_secs() < 5);
    }
}
