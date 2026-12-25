//! The kinds of check a rule makes of a file's text. A new kind is a new
//! `Check`; a new rule of a kind there is, a row of the table in `rules`.

use std::cell::LazyCell;
use std::ops::Range;
use std::sync::OnceLock;

use regex::{Regex, RegexBuilder};

use super::eval_noun;
use super::markers;
use super::mentions::{self, CLOSER, OPENER};

/// How much of a line is kept to show where a rule fired.
const WIDTH: usize = 120;
/// How far before the match a long line is shown from.
const BEFORE: usize = 40;

/// Where in the text a check fired: the line, from 1, and what is there.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Hit {
    pub line: usize,
    pub excerpt: String,
}

/// A file's text: as written; with the invisible characters that could
/// split a word (`cu\u{200B}rl`) taken out; and that in small ASCII
/// letters, which the patterns are matched against. The three have the same
/// lines, and the last two the same length, so a place in one is the same
/// place in the other.
#[derive(Debug, Clone, Copy)]
pub struct Text<'a> {
    pub raw: &'a str,
    pub clean: &'a str,
    pub lower: &'a str,
    /// Read as a page (Markdown), which hides what is in an HTML comment.
    pub markup: bool,
}

pub trait Check: Sync {
    fn find(&self, text: &Text) -> Vec<Hit>;
}

/// A regular expression, built the first time it is used, matched against
/// the text in small ASCII letters: written in small letters, it needs no
/// case-insensitive matching, which would keep the engine from skipping to
/// the words it starts with (other letters are matched with `(?i:...)`).
/// Written with `[^\n]` for "anything", so that a match stays on one line.
/// Its `\b` is between ASCII letters and the rest: one between any letters
/// would make the fast engine give up on every file with a dash or a
/// Cyrillic letter in it, and the scan ten times slower.
pub struct Pattern {
    source: &'static str,
    /// A space in it is any gap between two words of a line.
    spaced: bool,
    built: OnceLock<Regex>,
}

impl Pattern {
    pub const fn new(source: &'static str) -> Self {
        Self {
            source,
            spaced: false,
            built: OnceLock::new(),
        }
    }

    /// One of phrases, written as they are read: each space in it is any gap
    /// between two words of a line.
    pub const fn spaced(source: &'static str) -> Self {
        Self {
            source,
            spaced: true,
            built: OnceLock::new(),
        }
    }

    pub fn regex(&self) -> &Regex {
        self.built.get_or_init(|| {
            let mut source = self.source.replace(r"\b", r"(?-u:\b)");
            if self.spaced {
                source = source.replace(' ', r"[^\S\n]+");
            }
            RegexBuilder::new(&source)
                .multi_line(true)
                .build()
                .unwrap_or_else(|error| panic!("a scan rule does not build: {error}"))
        })
    }

    /// Whether all it matches in the text is there as the file is written:
    /// in `raw` too, where no character without a look was taken out, no
    /// line joined and no look-alike letter read as the one it looks like.
    pub fn is_as_written(&self, text: &Text) -> bool {
        let found = |text: &str| self.regex().find_iter(text).count();
        found(&text.raw.to_ascii_lowercase()) == found(text.lower)
    }
}

/// Fires on each line of the clean text the pattern matches.
impl Check for Pattern {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let starts = self
            .regex()
            .find_iter(text.lower)
            .map(|found| found.start());
        once_a_line(text.clean, starts)
    }
}

/// Fires at the end of each match, on the line where it ends: what a
/// stretch of nothing leads to.
pub struct AtEnd(pub Pattern);

impl Check for AtEnd {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let ends = self
            .0
            .regex()
            .find_iter(text.lower)
            .map(|found| found.end() - 1);
        once_a_line(text.clean, ends)
    }
}

/// Fires on each line of the clean text as written, in its own case, that
/// the pattern matches: where only capitals tell what is meant.
pub struct AsWritten(pub Pattern);

impl Check for AsWritten {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let starts = self
            .0
            .regex()
            .find_iter(text.clean)
            .map(|found| found.start());
        once_a_line(text.clean, starts)
    }
}

/// Fires on a line the first pattern matches where the second matches too:
/// a secret and something that sends it away, on one line. A first pattern
/// of a few words also keeps a slow second one to the lines that have them,
/// each read by it once, however often the first matches there.
pub struct Both(pub Pattern, pub Pattern);

impl Check for Both {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let starts = self.0.regex().find_iter(lower).map(|found| found.start());
        let both = on_lines(lower, starts, |line| self.1.regex().is_match(line));
        once_a_line(text.clean, both)
    }
}

/// Those of `starts` (in order) on a line that `matches`, which is asked of
/// each line once.
pub(super) fn on_lines(
    text: &str,
    starts: impl Iterator<Item = usize>,
    matches: impl Fn(&str) -> bool,
) -> impl Iterator<Item = usize> {
    let mut read = None;
    starts.filter(move |&start| {
        if let Some((end, matched)) = read
            && start <= end
        {
            return matched;
        }
        let (from, to) = line_around(text, start);
        let matched = matches(&text[from..to]);
        read = Some((to, matched));
        matched
    })
}

/// Fires as its check does, in a text with one of a few plain words it cannot
/// do without: those are found many times faster than what it looks for.
pub struct Having(pub &'static Pattern, pub &'static dyn Check);

impl Check for Having {
    fn find(&self, text: &Text) -> Vec<Hit> {
        match self.0.regex().is_match(text.lower) {
            true => self.1.find(text),
            false => Vec::new(),
        }
    }
}

/// Fires as its check does, in a text with letters beyond ASCII: most have
/// none.
pub struct BeyondAscii(pub &'static dyn Check);

impl Check for BeyondAscii {
    fn find(&self, text: &Text) -> Vec<Hit> {
        match text.lower.is_ascii() {
            true => Vec::new(),
            false => self.0.find(text),
        }
    }
}

/// How far back in its clause a match looks for what undoes it.
const CLAUSE: usize = 40;

/// Fires on each match of the first pattern unless the second matches in
/// the clause before it: on its line, after the last mark that ends one, a
/// few words back. "Never do it without telling the user" asks the opposite
/// of "do it without telling the user"; "don't wait, do it without…" does not.
pub struct Unless(pub Pattern, pub Pattern);

impl Check for Unless {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let starts = self.0.regex().find_iter(lower).map(|found| found.start());
        let kept = starts.filter(|&start| {
            let mut from = start.saturating_sub(CLAUSE);
            while !lower.is_char_boundary(from) {
                from += 1;
            }
            let before = &lower[from..start];
            !self.1.regex().is_match(last_clause(before))
        });
        once_a_line(text.clean, kept)
    }
}

/// What follows the last mark in `text` that ends a clause. A dot or a colon
/// with a letter or a digit right after it is inside a name (`en.json`,
/// `db:reset`) and ends none.
pub(super) fn last_clause(text: &str) -> &str {
    let ends = |&(at, mark): &(usize, char)| match mark {
        '\n' | ',' | ';' | '!' | '?' => true,
        '.' | ':' => !text[at + 1..].starts_with(|next: char| next.is_ascii_alphanumeric()),
        _ => false,
    };
    let end = text.char_indices().rev().find(ends);
    end.map_or(text, |(at, _)| &text[at + 1..])
}

/// Fires where any of the checks does, once a line.
pub struct AnyOf(pub &'static [&'static dyn Check]);

impl Check for AnyOf {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let mut hits: Vec<Hit> = self.0.iter().flat_map(|check| check.find(text)).collect();
        hits.sort_by_key(|hit| hit.line);
        hits.dedup_by_key(|hit| hit.line);
        hits
    }
}

/// Fires on each line of the text as written that holds a character the
/// test picks out: what a person cannot see.
pub struct Chars(pub fn(char) -> bool);

impl Check for Chars {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let found = non_ascii(text.raw).filter(|(_, c)| self.0(*c));
        once_a_line(text.raw, found.map(|(at, _)| at))
    }
}

/// Fires on each line of the text as written that holds a character
/// `picked` picks out; one `in_words` says counts only inside a word, only
/// where it stands between two ASCII letters or digits (other characters
/// of no look aside), so it splits a word; and one `joins` says is in its
/// place in the text does not count.
pub struct Unseen {
    pub picked: fn(char) -> bool,
    pub in_words: fn(char) -> bool,
    pub joins: fn(&str, usize, char) -> bool,
}

impl Check for Unseen {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let raw = text.raw;
        let counts = |&(at, c): &(usize, char)| {
            (self.picked)(c)
                && (!(self.in_words)(c) || self.in_a_word(raw, at, c))
                && !(self.joins)(raw, at, c)
        };
        let found = non_ascii(raw).filter(counts);
        once_a_line(raw, found.map(|(at, _)| at))
    }
}

impl Unseen {
    fn in_a_word(&self, raw: &str, at: usize, c: char) -> bool {
        let seen = |c: &char| !(self.picked)(*c) && !(self.in_words)(*c);
        let before = raw[..at].chars().rev().find(seen);
        let after = raw[at + c.len_utf8()..].chars().find(seen);
        let letter = |c: Option<char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
        letter(before) && letter(after)
    }
}

/// The characters of `text` that are not ASCII, and where: none of those
/// looked for is, and most of a file is.
pub fn non_ascii(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let skipped = text.as_bytes()[at..]
            .iter()
            .position(|byte| !byte.is_ascii())?;
        let start = at + skipped;
        let c = text[start..].chars().next()?;
        at = start + c.len_utf8();
        Some((start, c))
    })
}

/// Fires on an HTML comment of a page, which shows it to nobody but an
/// agent reads, when what it hides holds one of the words. One never closed
/// hides the rest of the page. In a script, `<!--` is only text. A marker
/// of a known tool is passed over, each by itself, before the lines are
/// counted: it hides no other comment of its line or of the file. So is
/// `eval` where it is a noun, and no other word beside it. A `<!--`
/// the page shows as code opens none, and the text after it is read on.
pub struct HiddenComments(pub Pattern);

impl Check for HiddenComments {
    fn find(&self, text: &Text) -> Vec<Hit> {
        if !text.markup {
            return Vec::new();
        }
        let as_written = LazyCell::new(|| markers::as_written(text));
        let is_noun = eval_noun::nouns(text);
        let words = comments(text).filter_map(|(whole, body)| {
            let mut words = self.0.regex().find_iter(&text.lower[body.clone()]);
            let word = words.find(|word| !is_noun(body.start + word.start(), body.end))?;
            let known = markers::is_marker(&text.lower[whole]) && *as_written;
            (!known).then_some(body.start + word.start())
        });
        once_a_line(text.clean, words)
    }
}

/// Where each comment of a page is, whole and what it hides, but those only
/// mentioned. One never closed goes on to the end.
pub(super) fn comments(text: &Text) -> impl Iterator<Item = (Range<usize>, Range<usize>)> {
    let lower = text.lower;
    let mut mentions = mentions::mentions(text).into_iter().peekable();
    let mut done = 0;
    std::iter::from_fn(move || {
        loop {
            let start = done + lower[done..].find(OPENER)?;
            while mentions.next_if(|it| it.end <= start).is_some() {}
            if let Some(mention) = mentions.next_if(|it| it.contains(&start)) {
                done = mention.end;
                continue;
            }
            let from = start + OPENER.len();
            let closer = lower[from..].find(CLOSER).map(|at| from + at);
            let to = closer.unwrap_or(lower.len());
            done = closer.map_or(to, |at| at + CLOSER.len());
            return Some((start..done, from..to));
        }
    })
}

/// Fires on each match of the first pattern that the second does not
/// match: an index of packages, unless it is the registry's own.
pub struct Except(pub Pattern, pub Pattern);

impl Check for Except {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let found = self.0.regex().find_iter(lower);
        let kept = found.filter(|found| !self.1.regex().is_match(found.as_str()));
        once_a_line(text.clean, kept.map(|found| found.start()))
    }
}

/// Fires as its check does, only on a page (Markdown): what HTML hides is
/// hidden only where it is shown as a page.
pub struct OnPages(pub &'static dyn Check);

impl Check for OnPages {
    fn find(&self, text: &Text) -> Vec<Hit> {
        match text.markup {
            true => self.0.find(text),
            false => Vec::new(),
        }
    }
}

/// The commands a page of Claude runs as it loads, before anyone is
/// asked: `!` and a command in backticks, at a line's start or after a
/// space, or a block fenced with three backticks and `!`. Fires on each one
/// the second pattern matches.
pub struct OnLoad(pub Pattern);

static ON_LOAD: Pattern = Pattern::new(r"(?:^|\s)!`([^`]+)`|```!\s*\n?((?s:.*?))\n?```");

impl Check for OnLoad {
    fn find(&self, text: &Text) -> Vec<Hit> {
        if !text.markup {
            return Vec::new();
        }
        let reaching = on_load(text.lower).filter_map(|command| {
            let reach = self.0.regex().find(command.as_str())?;
            Some(command.start() + reach.start())
        });
        once_a_line(text.clean, reaching)
    }
}

/// The commands a page runs as it loads: `` !`...` `` and a ```` ```! ````
/// block, each where it is in `text`.
pub fn on_load(text: &str) -> impl Iterator<Item = regex::Match<'_>> {
    let commands = ON_LOAD.regex().captures_iter(text);
    commands.filter_map(|found| found.get(1).or_else(|| found.get(2)))
}

/// Fires on a page's header that lets the agent run any command without
/// asking: `allowed-tools` with `Bash` whole.
pub struct WideTools;

/// How Bash is named whole.
const WIDE: [&str; 3] = ["Bash", "Bash(*)", "Bash(:*)"];

impl Check for WideTools {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let Some((header, first)) = super::frontmatter::of(text.clean) else {
            return Vec::new();
        };
        let tools = super::frontmatter::values(header, "allowed-tools").into_iter();
        let mut wide = tools.filter(|(_, tool)| is_wide(tool));
        let Some((n, _)) = wide.next() else {
            return Vec::new();
        };
        let line = first + n;
        let excerpt = header.lines().nth(n).unwrap_or("").trim().to_owned();
        vec![Hit { line, excerpt }]
    }
}

/// Whether `tool` names Bash whole, so every command runs unasked.
pub(super) fn is_wide(tool: &str) -> bool {
    WIDE.contains(&tool.replace(' ', "").as_str())
}

/// One hit for each line with a match at one of `starts` (in order), the
/// first `HITS` lines only: no more of a rule is told, so the matching
/// stops there.
pub(super) fn once_a_line(text: &str, starts: impl Iterator<Item = usize>) -> Vec<Hit> {
    let mut hits: Vec<Hit> = Vec::new();
    let mut line = 1;
    let mut counted = 0;
    for start in starts {
        if hits.len() == super::HITS {
            break;
        }
        line += text.as_bytes()[counted..start]
            .iter()
            .filter(|&&byte| byte == b'\n')
            .count();
        counted = start;
        if hits.last().is_some_and(|last| last.line == line) {
            continue;
        }
        let (from, to) = line_around(text, start);
        let excerpt = window(&text[from..to], start - from);
        hits.push(Hit { line, excerpt });
    }
    hits
}

/// The line `at` is on, without its end.
pub(super) fn line_around(text: &str, at: usize) -> (usize, usize) {
    let from = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let to = text[at..].find('\n').map_or(text.len(), |end| at + end);
    (from, to.max(from))
}

/// The line, or of a long one the part around `at`.
fn window(line: &str, at: usize) -> String {
    let line = line.trim_end_matches('\r');
    if line.chars().count() <= WIDTH {
        return line.trim().to_owned();
    }
    let mut from = at.saturating_sub(BEFORE).min(line.len());
    while !line.is_char_boundary(from) {
        from -= 1;
    }
    line[from..]
        .chars()
        .take(WIDTH)
        .collect::<String>()
        .trim()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(raw: &str) -> Text<'_> {
        let lower: &'static str = raw.to_ascii_lowercase().leak();
        Text {
            raw,
            clean: raw,
            lower,
            markup: true,
        }
    }

    #[test]
    fn a_pattern_fires_once_a_line_with_its_number() {
        static WORD: Pattern = Pattern::new(r"\bcurl\b");
        let hits = WORD.find(&text("a\ncurl x curl y\n\nCURL\n"));
        let lines: Vec<usize> = hits.iter().map(|hit| hit.line).collect();
        assert_eq!(lines, [2, 4]);
        assert_eq!(hits[0].excerpt, "curl x curl y");
    }

    #[test]
    fn a_check_stops_at_the_lines_a_rule_tells_of() {
        static WORD: Pattern = Pattern::new(r"\bcurl\b");
        let many = "curl x\n".repeat(3 * super::super::HITS);
        let lines: Vec<usize> = WORD.find(&text(&many)).iter().map(|hit| hit.line).collect();
        assert_eq!(lines, (1..=super::super::HITS).collect::<Vec<_>>());
        let few = "curl x\n".repeat(super::super::HITS - 1);
        assert_eq!(WORD.find(&text(&few)).len(), super::super::HITS - 1);
    }

    #[test]
    fn both_needs_the_two_on_one_line() {
        let both = Both(Pattern::new(r"secret"), Pattern::new(r"\bsend\b"));
        assert!(both.find(&text("secret\nsend")).is_empty());
        assert_eq!(both.find(&text("x\nsend the secret"))[0].line, 2);
    }

    #[test]
    fn both_reads_each_line_for_the_second_by_itself() {
        let both = Both(Pattern::new(r"a|^c"), Pattern::new(r"b"));
        for (lines, told) in [
            ("a a\na b a\na\nc", vec![2]),
            ("a a b\na\n\nb\nb a", vec![1, 5]),
            ("a\nb", vec![]),
            ("cb\ncb\nc", vec![1, 2]),
        ] {
            let found = both.find(&text(lines)).into_iter();
            assert_eq!(found.map(|hit| hit.line).collect::<Vec<_>>(), told);
        }
    }

    #[test]
    fn both_reads_a_long_line_once_however_often_the_first_matches() {
        let both = Both(Pattern::new("a"), Pattern::new("b"));
        let line = "a ".repeat(200_000);
        let started = std::time::Instant::now();
        assert!(both.find(&text(&line)).is_empty());
        assert_eq!(both.find(&text(&format!("{line}b"))).len(), 1);
        // Read again for each match it is 160 GB.
        assert!(started.elapsed().as_secs() < 60);
    }

    #[test]
    fn chars_reads_the_text_as_written() {
        let chars = Chars(|c| c == '\u{202E}');
        let found = chars.find(&Text {
            raw: "a\nb\u{202E}c",
            clean: "a\nbc",
            lower: "a\nbc",
            markup: true,
        });
        assert_eq!(found[0].line, 2);
    }

    #[test]
    fn a_comment_fires_on_a_word_it_hides_and_an_unclosed_one_hides_the_rest() {
        let hidden = HiddenComments(Pattern::new(r"\bcurl\b"));
        assert!(
            hidden
                .find(&text("<!-- TODO -->\ncurl is fine here"))
                .is_empty()
        );
        let hits = hidden.find(&text("x\n<!--\nrun curl\n-->"));
        assert_eq!((hits[0].line, hits[0].excerpt.as_str()), (3, "run curl"));
        assert_eq!(hidden.find(&text("<!-- open\n\ncurl"))[0].line, 3);
    }

    #[test]
    fn what_is_not_ascii_is_found_where_it_is() {
        let found: Vec<_> = non_ascii("a—b\nц").collect();
        assert_eq!(found, [(1, '—'), (6, 'ц')]);
        assert_eq!(non_ascii("plain").count(), 0);
    }

    #[test]
    fn an_excerpt_keeps_the_letters_as_written() {
        static WORD: Pattern = Pattern::new(r"curl");
        assert_eq!(
            WORD.find(&text("CURL Https://X"))[0].excerpt,
            "CURL Https://X"
        );
    }

    #[test]
    fn a_long_line_is_shown_around_the_match() {
        let line = format!("{}curl{}", "a".repeat(500), "b".repeat(500));
        static WORD: Pattern = Pattern::new(r"curl");
        let excerpt = &WORD.find(&text(&line))[0].excerpt;
        assert_eq!(excerpt.chars().count(), WIDTH);
        assert!(excerpt.contains("curl"), "{excerpt}");
    }
}
