//! A block of text between two marker lines inside a file a person keeps:
//! put in, replaced in place or taken out, and nothing outside the markers
//! touched. Pure functions over the text; writing the file is the caller's.

/// The lines a block starts and ends with.
#[derive(Debug, Clone, Copy)]
pub struct Markers {
    pub begin: &'static str,
    pub end: &'static str,
}

/// A begin marker with no end marker after it: where the block stops is
/// unknown, so the text is left as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unclosed;

const LF: &str = "\n";
const CRLF: &str = "\r\n";

impl Markers {
    /// Whether the text holds the whole block.
    pub fn has(&self, text: &str) -> bool {
        matches!(self.span(text), Ok(Some(_)))
    }

    /// The text with the block holding `body`: in place of the block there,
    /// else after the text and a blank line. Lines end as the text's do.
    pub fn with(&self, text: &str, body: &str) -> Result<String, Unclosed> {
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
    pub fn without(&self, text: &str) -> Result<String, Unclosed> {
        let Some((start, end)) = self.span(text)? else {
            return Ok(text.to_owned());
        };
        let nl = newline(text);
        let before = &text[..start];
        let after = &text[end..];
        let after = after.strip_prefix(nl).unwrap_or(after);
        let doubled = format!("{nl}{nl}");
        let before = match after.is_empty() && before.ends_with(&doubled) {
            true => &before[..before.len() - nl.len()],
            false => before,
        };
        Ok(format!("{before}{after}"))
    }

    /// Where the block lies, from its begin marker to the end of its end
    /// marker; none where there is no begin marker.
    fn span(&self, text: &str) -> Result<Option<(usize, usize)>, Unclosed> {
        let Some(start) = text.find(self.begin) else {
            return Ok(None);
        };
        let from = start + self.begin.len();
        let end = text[from..].find(self.end).ok_or(Unclosed)?;
        Ok(Some((start, from + end + self.end.len())))
    }

    fn block(&self, body: &str, nl: &str) -> String {
        let lines = body.lines().collect::<Vec<_>>().join(nl);
        format!("{}{nl}{lines}{nl}{}", self.begin, self.end)
    }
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
        assert!(M.has(&text));
    }

    #[test]
    fn a_begin_without_an_end_is_left_alone() {
        let text = "mine\n<!-- b -->\nhalf of it\n";
        assert_eq!(M.with(text, "one"), Err(Unclosed));
        assert_eq!(M.without(text), Err(Unclosed));
        assert!(!M.has(text));
        assert_eq!(
            M.with("<!-- e -->\n<!-- b -->\n", "one"),
            Err(Unclosed),
            "an end before the begin does not close it"
        );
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
        assert!(!M.has("mine\n"));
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
