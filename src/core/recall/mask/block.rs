//! A YAML block scalar under a secret's name: `password: |` or `>` ends
//! its line (a chomping or indentation indicator may follow, `|-`, `>2`),
//! and the value is the lines indented deeper than the key, each masked to
//! its indentation. Blank lines inside the block stay as they are.

use super::{Found, MASKED, skip_blanks};

/// After `|` or `>`: `-`, `+` and a digit, at most one of each kind.
const INDICATORS_MAX: usize = 2;

/// The block whose indicator is at `pos`, its key starting at `key_start`
/// after what was written `before` it.
pub(super) fn try_block(text: &str, key_start: usize, pos: usize, before: &str) -> Found {
    let bytes = text.as_bytes();
    if !matches!(bytes.get(pos), Some(b'|' | b'>')) {
        return None;
    }
    let indicators = bytes[pos + 1..]
        .iter()
        .take(INDICATORS_MAX)
        .take_while(|&&b| matches!(b, b'-' | b'+') || b.is_ascii_digit())
        .count();
    let line_end = skip_blanks(bytes, pos + 1 + indicators);
    let first_line = match &bytes[line_end..] {
        [b'\n', ..] => line_end + 1,
        [b'\r', b'\n', ..] => line_end + 2,
        _ => return None,
    };
    // Only a line that ends at its indicator is read back for its column,
    // and the block it opens is consumed: the look back stays linear.
    let column = before.len() - before.rfind('\n').map_or(0, |at| at + 1);
    let mut out = String::from(&text[key_start..first_line]);
    let mut at = first_line;
    let mut masked = false;
    while at < bytes.len() {
        let end = text[at..].find('\n').map_or(bytes.len(), |n| at + n + 1);
        let line = &text[at..end];
        let indent = line.bytes().take_while(|&b| b == b' ').count();
        if line.trim().is_empty() {
            out.push_str(line);
        } else if indent > column {
            out.push_str(&line[..indent]);
            out.push_str(MASKED);
            out.push_str(&line[line.trim_end_matches(['\n', '\r']).len()..]);
            masked = true;
        } else {
            break;
        }
        at = end;
    }
    masked.then_some((out, at))
}
