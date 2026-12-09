//! A fenced block that holds a label's value on the lines below it
//! (`next_line`): `` ``` `` or `~~~` and an info string open it, the same
//! mark closes it. Its body is the value, read no further than
//! `MAX_BODY_LINES` lines and the line that crosses `MAX_BODY` bytes: a
//! block left open is masked to that bound.

use super::line::{line_end, near_line_end, next_line_start};

/// The marks that open and close a fenced block.
const FENCES: &[&str] = &["```", "~~~"];

/// How many lines of a body are read: a constant.
const MAX_BODY_LINES: usize = 16;

/// How many bytes of a body are read: a constant.
const MAX_BODY: usize = 1024;

/// A fenced block's body: where it starts and where its last line ends.
pub(super) struct Body {
    pub(super) start: usize,
    pub(super) end: usize,
}

/// The body of the fence that opens at `pos`, the first mark of its line;
/// none when no fence opens there or its line goes on past what is read.
pub(super) fn body_at(text: &str, pos: usize) -> Option<Body> {
    let mark = FENCES.iter().find(|mark| text[pos..].starts_with(*mark))?;
    let opener_end = near_line_end(text, pos)?;
    // `` ```x``` `` on one line is a code span, no fence.
    if text[pos + mark.len()..opener_end].contains(mark) {
        return None;
    }
    let start = next_line_start(text, opener_end);
    let mut end = start;
    let mut at = start;
    for _ in 0..MAX_BODY_LINES {
        if at >= text.len() || at - start > MAX_BODY {
            break;
        }
        let this_end = line_end(text, at);
        if text[at..this_end].trim_start().starts_with(mark) {
            break;
        }
        end = this_end;
        at = next_line_start(text, this_end);
    }
    Some(Body { start, end })
}
