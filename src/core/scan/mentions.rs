//! Where a page only writes of a comment: `<!--` inside a code span, which
//! the page shows with all that comes after it. Whether a backtick opens a
//! span depends on what stands before it, and in raw HTML it opens none, so
//! a span counts only where nothing before it in its block leaves a doubt.
//! In doubt it is no mention, and the comment is one like any other.

use std::ops::Range;

use super::checks::{Pattern, Text};

/// What opens a comment of a page.
pub const OPENER: &str = "<!--";
/// What closes it.
pub const CLOSER: &str = "-->";

/// What opens raw HTML that goes on past a blank line. Nothing after the
/// first of these is a mention.
pub(super) static RAW_HTML: Pattern =
    Pattern::new(r"<(?:pre|script|style|textarea|\?|!\[cdata\[|![a-z])");

/// The mentions of a comment in one block of a page.
struct Block<'a> {
    text: &'a str,
    spans: Vec<Range<usize>>,
}

/// The code spans of the page that hold a `<!--`, in order. None where the
/// blocks they are in are not in the file as it is written: a character
/// without a look or a look-alike letter may have made the span up.
pub fn mentions(text: &Text) -> Vec<Range<usize>> {
    let found = blocks(text.lower);
    if found.is_empty() {
        return Vec::new();
    }
    let raw = text.raw.to_ascii_lowercase();
    let written = blocks(&raw);
    let same = found
        .iter()
        .map(|it| it.text)
        .eq(written.iter().map(|it| it.text));
    match same {
        true => found.into_iter().flat_map(|it| it.spans).collect(),
        false => Vec::new(),
    }
}

/// Each run of lines without a blank one between that holds a mention.
fn blocks(text: &str) -> Vec<Block<'_>> {
    let end = RAW_HTML
        .regex()
        .find(text)
        .map_or(text.len(), |it| it.start());
    let text = &text[..end];
    let mut found = Vec::new();
    let mut add = |range: Range<usize>| {
        let start = range.start;
        let text = &text[range];
        let spans: Vec<_> = spans(text)
            .into_iter()
            .map(|span| start + span.start..start + span.end)
            .collect();
        if !spans.is_empty() {
            found.push(Block { text, spans });
        }
    };
    let (mut start, mut at) = (0, 0);
    for line in text.split_inclusive('\n') {
        if line.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
            add(start..at);
            start = at + line.len();
        }
        at += line.len();
    }
    add(start..at);
    found
}

/// The code spans of a block that hold a `<!--`, up to the first doubt: a
/// tag, an escape, the end of a comment, a backtick its line does not close,
/// or a `|` in a span, which in a table ends the cell and the span with it.
fn spans(block: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    // A lone `\r` ends a line for a page, and not here.
    if block.replace("\r\n", "\n").contains('\r') {
        return found;
    }
    let mut done = 0;
    while let Some(next) = block[done..].find(['`', '<', '\\']) {
        let open = done + next;
        let ticks = run(&block[open..]);
        if ticks == 0 || block[done..open].contains(CLOSER) {
            break;
        }
        let inside = open + ticks;
        let Some(length) = closed(&block[inside..], ticks) else {
            break;
        };
        let code = &block[inside..inside + length];
        if code.contains('|') {
            break;
        }
        done = inside + length + ticks;
        if code.contains(OPENER) {
            found.push(open..done);
        }
    }
    found
}

/// How many backticks `text` starts with.
fn run(text: &str) -> usize {
    text.bytes().take_while(|byte| *byte == b'`').count()
}

/// How far into its line `text` is closed by a run of exactly `ticks`.
fn closed(text: &str, ticks: usize) -> Option<usize> {
    let line = text.split('\n').next()?;
    let mut at = 0;
    while let Some(next) = line[at..].find('`') {
        at += next;
        match run(&line[at..]) {
            same if same == ticks => return Some(at),
            other => at += other,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(raw: &str, lower: &str) -> Vec<String> {
        let text = Text {
            raw,
            clean: lower,
            lower,
            markup: true,
        };
        let spans = mentions(&text).into_iter();
        spans.map(|span| lower[span].to_owned()).collect()
    }

    #[test]
    fn an_opener_in_a_closed_code_span_is_a_mention() {
        for (page, spans) in [
            ("a `<!-- x` b", vec!["`<!-- x`"]),
            ("`<!--` and `<!-- y -->`", vec!["`<!--`", "`<!-- y -->`"]),
            ("``a ` <!-- b``", vec!["``a ` <!-- b``"]),
            ("- `<a>` one\r\n- `<!--` two\r\n", vec!["`<!--`"]),
            ("| a | `<!--` |", vec!["`<!--`"]),
            // A blank line ends what was in doubt before it.
            ("<div>\n\n`<!--`", vec!["`<!--`"]),
            ("a ` b\n \t\n`<!--`", vec!["`<!--`"]),
            ("`<!--` then <b>", vec!["`<!--`"]),
        ] {
            assert_eq!(found(page, page), spans, "{page:?}");
        }
    }

    #[test]
    fn in_doubt_it_is_no_mention() {
        for page in [
            "",
            "no code",
            "`code` only",
            "<!-- x",
            "`a` <!-- x",
            "`<!-- x",
            "`<!-- x\ny`",
            "``<!-- x`",
            "`<!-- x``",
            "a ` b\n`<!-- x`",
            "\\`<!-- x`",
            "<div>\n`<!-- x`",
            "<a title=\"`\"> <!-- x `",
            "--> `<!-- x`",
            "| `x | y` `<!-- z` |",
            "| `a | <!-- z` |",
            "a\r`<!-- x`",
            "<pre>\n\n`<!-- x`",
            "<script>\n\n`<!-- x`",
            "<?x\n\n`<!-- x`",
            "<!doctype\n\n`<!-- x`",
            "<![cdata[\n\n`<!-- x`",
        ] {
            assert!(found(page, page).is_empty(), "{page:?}");
        }
    }

    #[test]
    fn a_mention_made_up_by_what_was_taken_out_is_none() {
        assert_eq!(found("A `<!-- X`", "a `<!-- x`"), ["`<!-- x`"]);
        assert!(found("`\u{200B}`<!-- x``", "``<!-- x``").is_empty());
        // What was taken out of another block does not matter.
        let (raw, lower) = ("a\u{200B}b\n\n`<!--`", "ab\n\n`<!--`");
        assert_eq!(found(raw, lower), ["`<!--`"]);
    }
}
