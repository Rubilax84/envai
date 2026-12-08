//! What an unquoted value under a secret's name may be and stay readable
//! when it is written with blanks around its separator (`api_key = x`,
//! `password: x`, `the password is x`). Any other value is masked: a
//! password is any string at all, so a value is kept only when it is
//! clearly not one, never because it does not look like one. The list is
//! short on purpose:
//!
//! - code that reads the secret from somewhere: a path of two names or
//!   more (`process.env.API_KEY`, `settings.API_KEY`, `std::env::var`), or
//!   a name or a path followed by a call, an index or a type's parameters
//!   (`getpass("Password: ")`, `os.environ["API_KEY"]`, `Option<String>`),
//!   `.name`, `?` and `!` allowed after them, standing whole: nothing but a
//!   blank, `,`, `;`, a closing bracket or a quote may follow it, so
//!   `Pass(word)2024` is no call. `await`, `new` or a borrow (`&`, `&'a`,
//!   `&mut`) may stand before it;
//! - a type a field is declared with (`password: string`, `&str`);
//! - a template's expression (`{{ secrets.X }}`, `${{ secrets.X }}`);
//! - a placeholder (`<your-password>`, `***`, `xxx`, `YOUR_API_KEY`) or a
//!   query's parameter (`$1`, `?`, `%s`);
//! - a word of grammar in prose (`my token is in the env file`).
//!
//! A single word is not code: `postgres`, `hunter2` and `SecretString` are
//! all masked. A shell reference (`$TOKEN`) is `reference`'s, a literal or a
//! path `shape::is_kept`'s.

use super::shape::is_placeholder;
use super::value::is_unquoted_value_char;

/// How far code is read: the bound keeps every attempt constant.
const MAX_CODE_LEN: usize = 128;

/// Types a field holding a secret is declared with.
const TYPES: &[&str] = &[
    "str", "string", "String", "number", "bool", "boolean", "bytes", "any",
];

/// Words that may stand before code and keep it code.
const CODE_PREFIXES: &[&str] = &["await ", "new "];

/// What opens a template's expression.
const TEMPLATES: &[&str] = &["{{", "${{"];

/// Words of grammar that follow `is` in prose and are no value.
const GRAMMAR_WORDS: &[&str] = &[
    "a", "an", "the", "not", "no", "in", "on", "at", "of", "to", "for", "from", "with", "by",
    "now", "still", "also", "only", "never", "being", "been", "too",
];

/// A query's parameters that stand for no value of their own.
const PARAMETERS: &[&str] = &["?", "%s"];

/// Brackets code may hold: a call, an index, a type's parameters.
const BRACKETS: &[(u8, u8)] = &[(b'(', b')'), (b'[', b']'), (b'<', b'>')];

/// Whether the unquoted `value` at `pos` only says where the secret comes
/// from (see the module's text).
pub(super) fn names_a_source(text: &str, pos: usize, value: &str) -> bool {
    TYPES.contains(&value)
        || is_placeholder(value)
        || is_placeholder_word(value)
        || GRAMMAR_WORDS.iter().any(|w| value.eq_ignore_ascii_case(w))
        || TEMPLATES.iter().any(|open| text[pos..].starts_with(open))
        || is_code(text.as_bytes(), pos)
}

/// `xxx`, `YOUR_API_KEY`, `your-token-here`: what a sample writes in place
/// of a secret; `$1`, `?`, `%s`: what a query binds it to.
fn is_placeholder_word(value: &str) -> bool {
    let crosses = value.len() >= 3 && value.bytes().all(|b| b.eq_ignore_ascii_case(&b'x'));
    let parameter = PARAMETERS.contains(&value)
        || value
            .strip_prefix('$')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let yours = value.get(..5).is_some_and(|head| {
        head.eq_ignore_ascii_case("your_") || head.eq_ignore_ascii_case("your-")
    });
    crosses || yours || parameter
}

/// Whether code standing whole starts at `pos` (see the module's text).
fn is_code(bytes: &[u8], pos: usize) -> bool {
    let limit = bytes.len().min(pos + MAX_CODE_LEN);
    let (start, led) = match borrow_end(bytes, pos, limit) {
        Some(end) => (end, true),
        None => match CODE_PREFIXES
            .iter()
            .find(|p| bytes[pos..].starts_with(p.as_bytes()))
        {
            Some(prefix) => (pos + prefix.len(), true),
            None => (pos, false),
        },
    };
    let Some(read) = read_code(bytes, start, limit) else {
        return false;
    };
    let whole = ends_here(bytes, read.end);
    let single = &bytes[start..read.end];
    let a_type = led && TYPES.iter().any(|t| t.as_bytes() == single);
    whole && (read.names > 1 || read.brackets > 0 || a_type)
}

/// Whether nothing of the value follows `pos`: its end, a blank, a closing
/// bracket or a quote, or the full stop that ends a sentence.
fn ends_here(bytes: &[u8], pos: usize) -> bool {
    let after = |at: usize| bytes.get(at).is_none_or(|&b| !is_unquoted_value_char(b));
    after(pos) || (bytes[pos] == b'.' && after(pos + 1))
}

/// Past a borrow at `pos`: `&`, a lifetime and a blank (`&'a `), `mut `.
fn borrow_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    if bytes.get(pos) != Some(&b'&') {
        return None;
    }
    let mut at = pos + 1;
    if bytes.get(at) == Some(&b'\'') {
        at = name_end(bytes, at + 1, limit)?;
        if bytes.get(at) != Some(&b' ') {
            return None;
        }
        at += 1;
    }
    if bytes[at..].starts_with(b"mut ") {
        at += 4;
    }
    Some(at)
}

/// What `read_code` read: where it ended, how many names and brackets.
struct Read {
    end: usize,
    names: usize,
    brackets: usize,
}

/// A path of names joined by `.`, `?.` or `::`, with brackets, `?` and `!`
/// after any name, from `pos`; none past `limit` or for no name at all.
fn read_code(bytes: &[u8], pos: usize, limit: usize) -> Option<Read> {
    let mut read = Read {
        end: name_end(bytes, pos, limit)?,
        names: 1,
        brackets: 0,
    };
    loop {
        let at = read.end;
        let joint = [&b"?."[..], b"::", b"."]
            .into_iter()
            .find(|joint| bytes[at..].starts_with(joint));
        if let Some(joint) = joint
            && let Some(end) = name_end(bytes, at + joint.len(), limit)
        {
            read.end = end;
            read.names += 1;
        } else if let Some(&(open, close)) = BRACKETS.iter().find(|(o, _)| bytes.get(at) == Some(o))
        {
            read.end = bracket_end(bytes, at, limit, open, close)?;
            read.brackets += 1;
        } else if matches!(bytes.get(at), Some(b'?' | b'!')) && at < limit {
            read.end += 1;
        } else {
            return Some(read);
        }
    }
}

/// The end of a name (letters, digits, `_`, not a digit first) at `pos`.
fn name_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    let first = *bytes.get(pos).filter(|_| pos < limit)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let len = bytes[pos..limit]
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_')
        .count();
    Some(pos + len)
}

/// Past the bracket `close` that matches the `open` at `pos`, on the same
/// line and before `limit`. Quoted text inside a call or an index is
/// passed over; a type's parameters hold names, `&`, `'`, `,`, `:` and
/// blanks only, a name first (`Option<&'a str>`, never `<2024>`).
fn bracket_end(bytes: &[u8], pos: usize, limit: usize, open: u8, close: u8) -> Option<usize> {
    let generic = open == b'<';
    if generic
        && !bytes
            .get(pos + 1)
            .is_some_and(|&b| b.is_ascii_alphabetic() || b == b'&')
    {
        return None;
    }
    let mut depth = 0usize;
    let mut at = pos;
    while at < limit {
        let b = bytes[at];
        match b {
            b'\n' | b'\r' => return None,
            b'"' | b'\'' if !generic => at = quoted_end(bytes, at, limit)?,
            _ if b == open => depth += 1,
            _ if b == close => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ if generic && !(b.is_ascii_alphanumeric() || b"_&', :".contains(&b)) => return None,
            _ => {}
        }
        at += 1;
    }
    None
}

/// The closing quote of the string the quote at `pos` opens, on its line.
fn quoted_end(bytes: &[u8], pos: usize, limit: usize) -> Option<usize> {
    let mark = bytes[pos];
    let mut at = pos + 1;
    while at < limit {
        match bytes[at] {
            b'\\' => at += 1,
            b'\n' | b'\r' => return None,
            b if b == mark => return Some(at),
            _ => {}
        }
        at += 1;
    }
    None
}
