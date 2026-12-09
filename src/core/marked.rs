//! A block of text between two marker lines inside a file a person keeps:
//! put in, replaced in place or taken out, and nothing outside the markers
//! touched. Pure functions over the text; writing the file is the caller's.

/// The lines a block starts and ends with.
#[derive(Debug, Clone, Copy)]
pub struct Markers {
    pub begin: &'static str,
    pub end: &'static str,
}

/// Marker lines that do not make one block: a begin without its end, an
/// end before its begin, or more than one of either. Where the block lies
/// is unknown, so the text is left as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpaired;

const LF: &str = "\n";
const CRLF: &str = "\r\n";
/// What opens and closes a Markdown code block.
const FENCES: [&str; 2] = ["```", "~~~"];

impl Markers {
    /// Whether the text holds the whole block.
    pub fn has(&self, text: &str) -> Result<bool, Unpaired> {
        Ok(self.span(text)?.is_some())
    }

    /// The text with the block holding `body`: in place of the block there,
    /// else after the text and a blank line. Lines end as the text's do.
    pub fn with(&self, text: &str, body: &str) -> Result<String, Unpaired> {
        let nl = newline(text);
        let block = self.block(body, nl);
        Ok(match self.span(text)? {
            Some((start, end)) => format!("{}{block}{}", &text[..start], &text[end..]),
            None if text.is_empty() => format!("{block}{nl}"),
            None if text.ends_with('\n') => format!("{text}{nl}{block}{nl}"),
            None => format!("{text}{nl}{nl}{block}{nl}"),
        })
    }

    /// The text without the block, its line, and the blank line `with` put
    /// before it at the end of the text; unchanged where there is none.
    pub fn without(&self, text: &str) -> Result<String, Unpaired> {
        let Some((start, end)) = self.span(text)? else {
            return Ok(text.to_owned());
        };
        let nl = newline(text);
        let before = &text[..start];
        let after = &text[end..];
        let after = after
            .strip_prefix(CRLF)
            .or_else(|| after.strip_prefix(LF))
            .unwrap_or(after);
        let doubled = format!("{nl}{nl}");
        let before = match after.is_empty() && before.ends_with(&doubled) {
            true => &before[..before.len() - nl.len()],
            false => before,
        };
        Ok(format!("{before}{after}"))
    }

    /// Where the block lies, from the start of its begin line to the end of
    /// its end line, before the line break; none where neither is there. A
    /// marker counts only as a line of its own outside a code fence: one
    /// quoted in prose or in an example is text.
    fn span(&self, text: &str) -> Result<Option<(usize, usize)>, Unpaired> {
        let lines = unfenced_lines(text);
        let at = |marker: &str| -> Vec<(usize, usize)> {
            let found = lines.iter().filter(|(_, _, line)| line.trim() == marker);
            found.map(|(start, end, _)| (*start, *end)).collect()
        };
        match (at(self.begin).as_slice(), at(self.end).as_slice()) {
            ([], []) => Ok(None),
            ([(start, _)], [(end_start, end)]) if start < end_start => Ok(Some((*start, *end))),
            _ => Err(Unpaired),
        }
    }

    fn block(&self, body: &str, nl: &str) -> String {
        let lines = body.lines().collect::<Vec<_>>().join(nl);
        format!("{}{nl}{lines}{nl}{}", self.begin, self.end)
    }
}

/// Each line outside a Markdown code fence: its start, its end before the
/// line break, and its text.
fn unfenced_lines(text: &str) -> Vec<(usize, usize, &str)> {
    let mut start = 0;
    let mut fenced = false;
    let mut lines = Vec::new();
    for whole in text.split_inclusive('\n') {
        let line = whole.strip_suffix('\n').unwrap_or(whole);
        let line = line.strip_suffix('\r').unwrap_or(line);
        let fence = FENCES
            .iter()
            .any(|fence| line.trim_start().starts_with(fence));
        if fence {
            fenced = !fenced;
        } else if !fenced {
            lines.push((start, start + line.len(), line));
        }
        start += whole.len();
    }
    lines
}

/// The text's own line ending: CRLF where it has one, else LF.
fn newline(text: &str) -> &'static str {
    match text.contains(CRLF) {
        true => CRLF,
        false => LF,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: Markers = Markers {
        begin: "<!-- b -->",
        end: "<!-- e -->",
    };
    const BLOCK: &str = "<!-- b -->\none\ntwo\n<!-- e -->";

    #[test]
    fn an_empty_text_becomes_the_block() {
        assert_eq!(M.with("", "one\ntwo").unwrap(), format!("{BLOCK}\n"));
    }

    #[test]
    fn a_text_without_the_block_gets_it_after_a_blank_line() {
        assert_eq!(
            M.with("mine\n", "one\ntwo").unwrap(),
            format!("mine\n\n{BLOCK}\n")
        );
        assert_eq!(
            M.with("mine", "one\ntwo").unwrap(),
            format!("mine\n\n{BLOCK}\n"),
            "a last line without its newline"
        );
    }

    #[test]
    fn the_block_there_is_replaced_in_place() {
        let text = "top\n<!-- b -->\nold\n<!-- e -->\nbottom\n";
        assert_eq!(
            M.with(text, "one\ntwo").unwrap(),
            format!("top\n{BLOCK}\nbottom\n")
        );
    }

    #[test]
    fn the_same_block_again_is_the_same_text() {
        let text = format!("mine\n\n{BLOCK}\n");
        assert_eq!(M.with(&text, "one\ntwo").unwrap(), text);
        assert_eq!(M.has(&text), Ok(true));
    }

    #[test]
    fn a_begin_without_an_end_is_left_alone() {
        let text = "mine\n<!-- b -->\nhalf of it\n";
        assert_eq!(M.with(text, "one"), Err(Unpaired));
        assert_eq!(M.without(text), Err(Unpaired));
        assert_eq!(M.has(text), Err(Unpaired));
        assert_eq!(
            M.with("<!-- e -->\n<!-- b -->\n", "one"),
            Err(Unpaired),
            "an end before the begin does not close it"
        );
        assert_eq!(
            M.with("mine\n<!-- e -->\n", "one"),
            Err(Unpaired),
            "an end alone"
        );
    }

    #[test]
    fn a_marker_quoted_in_prose_is_text() {
        let text = format!("See <!-- b --> in the file.\nmine\n\n{BLOCK}\n");
        assert_eq!(
            M.with(&text, "one\ntwo").unwrap(),
            text,
            "nothing in between goes"
        );
        assert_eq!(
            M.without(&text).unwrap(),
            "See <!-- b --> in the file.\nmine\n"
        );
        let quoted = "write `<!-- b -->` and `<!-- e -->`\n";
        assert_eq!(M.has(quoted), Ok(false));
        assert_eq!(M.without(quoted).unwrap(), quoted);
    }

    #[test]
    fn a_marker_line_with_blank_space_around_it_still_counts() {
        let text = "  <!-- b -->  \r\nold\r\n\t<!-- e -->\r\nrest\r\n";
        assert_eq!(
            M.with(text, "one\ntwo").unwrap(),
            "<!-- b -->\r\none\r\ntwo\r\n<!-- e -->\r\nrest\r\n"
        );
    }

    #[test]
    fn markers_in_a_code_fence_are_an_example() {
        let fenced = "```md\n<!-- b -->\nexample\n<!-- e -->\n```\n";
        assert_eq!(M.has(fenced), Ok(false));
        assert_eq!(M.without(fenced).unwrap(), fenced, "the example stays");
        let text = format!("{fenced}\n{BLOCK}\n");
        assert_eq!(M.without(&text).unwrap(), fenced, "the block below goes");
        assert_eq!(
            M.with(&text, "x").unwrap(),
            format!("{fenced}\n<!-- b -->\nx\n<!-- e -->\n")
        );
        let tilde = "~~~\n<!-- b -->\n~~~\n";
        assert_eq!(M.has(tilde), Ok(false));
    }

    #[test]
    fn two_blocks_leave_the_file_alone() {
        let text = format!("{BLOCK}\nmine\n{BLOCK}\n");
        assert_eq!(M.with(&text, "x"), Err(Unpaired));
        assert_eq!(M.without(&text), Err(Unpaired));
        assert_eq!(M.has(&text), Err(Unpaired));
    }

    #[test]
    fn taking_it_out_leaves_the_rest_as_it_was() {
        assert_eq!(M.without(&format!("mine\n\n{BLOCK}\n")).unwrap(), "mine\n");
        assert_eq!(
            M.without(&format!("top\n{BLOCK}\nbottom\n")).unwrap(),
            "top\nbottom\n"
        );
        assert_eq!(
            M.without(&format!("top\n\n{BLOCK}\n\nbottom\n")).unwrap(),
            "top\n\n\nbottom\n",
            "blank lines between the person's own text stay"
        );
        assert_eq!(M.without("mine\n").unwrap(), "mine\n", "no block");
        assert_eq!(M.has("mine\n"), Ok(false));
    }

    #[test]
    fn taking_it_out_of_a_file_of_its_own_leaves_nothing() {
        let created = M.with("", "one\ntwo").unwrap();
        assert_eq!(M.without(&created).unwrap(), "");
        assert_eq!(M.without(&format!("\n\n{BLOCK}")).unwrap(), "\n");
    }

    #[test]
    fn a_crlf_text_keeps_its_line_endings() {
        let text = "mine\r\n";
        let with = M.with(text, "one\ntwo").unwrap();
        assert_eq!(
            with,
            "mine\r\n\r\n<!-- b -->\r\none\r\ntwo\r\n<!-- e -->\r\n"
        );
        assert_eq!(M.with(&with, "one\ntwo").unwrap(), with);
        assert_eq!(M.without(&with).unwrap(), text);
    }
}
