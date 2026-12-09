//! Whether what follows a secret's name on its line only says where the
//! secret comes from, so the line stays readable. A password is any string
//! at all, so the rest of a line is kept only when it is clearly code,
//! never because it does not look like a secret. Every piece of it must be
//! one of a short list, operators (`=`, `|`, `??`, `as`, an HTTP scheme)
//! and closing marks between them:
//!
//! - code that reads the secret from somewhere (`code`): a path of two
//!   names or more (`process.env.API_KEY`, `std::env::var`), or a name or
//!   a path followed by a call, an index or a type's parameters
//!   (`getpass("Password: ")`, `os.environ["API_KEY"]`, `Option<String>`),
//!   standing whole, `await`, `new` or a borrow (`&`, `&'a`, `&mut`) before
//!   it;
//! - a type a field is declared with (`string`, `&str`), a literal
//!   (`null`, `true`), a path to a file (`~/.ssh/id_rsa.pub`), or a name
//!   that is the key's own or names a secret in snake case (`password =
//!   password`, `token: Token`, `key = api_key`);
//! - a template's expression (`{{ secrets.X }}`, `${{ secrets.X }}`), a
//!   placeholder that names a secret (`<your-password>`, `%PASSWORD%`,
//!   `***`, `xxx`, `YOUR_API_KEY`), a query's parameter (`$1`, `?`, `%s`);
//! - a shell reference whose name is in one case (`$API_KEY`, `${token}`;
//!   `$Winter2024` is a password) or a command's output (`$(gh auth
//!   token)`), whose command is read on as any other text;
//! - a quoted string holding one of these, or nothing; never the key's
//!   own name, which may be the password (`"password": "Password"`).
//!
//! What is longer than `MAX_CODE_LEN` is no reference: it is masked.

use super::code::{borrow_end, read_code};
use super::names::names_secret;
use super::quote::Quote;
use super::reference::{backtick_runs_a_command, plain_reference_end};
use super::shape::{is_kept, is_placeholder};

/// How far code is read: the bound keeps every attempt constant.
const MAX_CODE_LEN: usize = 128;

/// Types a field holding a secret is declared with.
const TYPES: &[&str] = &[
    "str", "string", "String", "number", "bool", "boolean", "bytes", "any",
];

/// Words that may stand before code and keep it code.
const CODE_PREFIXES: &[&str] = &["await ", "new "];

/// What opens a template's expression, and what closes it.
const TEMPLATES: &[&str] = &["{{", "${{"];
const TEMPLATE_END: &str = "}}";

/// What opens a command whose output stands for the value.
const COMMAND: &str = "$(";

/// A query's parameters that stand for no value of their own.
const PARAMETERS: &[&str] = &["?", "%s"];

/// Join pieces of code, longest first.
const OPERATORS: &[&str] = &[
    "===", "!==", "==", "!=", ":=", "=>", "->", "||", "??", "&&", "=", "|", ":",
];

/// Words that join pieces, in any case: a cast, and the schemes of an
/// `Authorization` header (`Bearer $TOKEN`).
const OPERATOR_WORDS: &[&str] = &["as", "basic", "bearer", "token"];

/// YAML's block scalars: the value is on the lines below.
const BLOCK_MARKS: &[&str] = &["|", "|-", "|+", ">", ">-", ">+"];

/// What may close what a piece is in, or end a statement or a sentence.
pub(super) const CLOSERS: &[u8] = b"\"'`)]}>|,;.*_~";

/// Closing marks between pieces; emphasis is not among them, `***` is a
/// placeholder.
const FILLER: &[u8] = b"\"'`)]}>|,;.";

/// What the rest of a line after a secret's name is.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Rest {
    /// Nothing but blanks and closing marks.
    Nothing,
    /// Only where the secret comes from (see the module's text).
    Source,
    /// Anything else, a secret maybe.
    Value,
}

/// What `text[start..end]` is, after the name `name`.
pub(super) fn judge(text: &str, start: usize, end: usize, name: &str) -> Rest {
    let region = text[start..end].trim();
    if region.is_empty() || BLOCK_MARKS.contains(&region) {
        return Rest::Nothing;
    }
    if end - start > MAX_CODE_LEN {
        return Rest::Value;
    }
    let bytes = text.as_bytes();
    let mut pos = start;
    let mut pieces = 0;
    loop {
        pos = skip_filler(text, pos, end);
        if pos >= end {
            break;
        }
        if let Some(next) = operator_end(text, pos, end, pieces) {
            pos = next;
            continue;
        }
        match piece_end(text, pos, end, name, pieces) {
            Some(next) if next >= end || at_boundary(bytes, next, end) => {
                // A query's parameter first: what follows is the query.
                if pieces == 0 && is_parameter(&text[pos..next]) {
                    return Rest::Source;
                }
                pos = next;
            }
            _ => return Rest::Value,
        }
        pieces += 1;
    }
    if pieces == 0 {
        Rest::Nothing
    } else {
        Rest::Source
    }
}

/// Past blanks and closing marks, but a quote that opens a string.
fn skip_filler(text: &str, mut pos: usize, end: usize) -> usize {
    let bytes = text.as_bytes();
    while pos < end {
        let b = bytes[pos];
        let opens = (matches!(b, b'"' | b'\'' | b'`')
            && closed_string_end(text, pos, end).is_some())
            || (b == b'`' && backtick_runs_a_command(text, pos));
        if !(b == b' ' || b == b'\t' || (FILLER.contains(&b) && !opens)) {
            break;
        }
        pos += 1;
    }
    pos
}

/// Past an operator at `pos`; a word one only with a piece after it.
fn operator_end(text: &str, pos: usize, end: usize, pieces: usize) -> Option<usize> {
    let rest = &text[pos..end];
    if let Some(op) = OPERATORS.iter().find(|op| rest.starts_with(**op)) {
        return Some(pos + op.len());
    }
    let word = OPERATOR_WORDS.iter().find(|word| {
        rest.get(..word.len())
            .is_some_and(|said| said.eq_ignore_ascii_case(word))
            && rest[word.len()..].starts_with([' ', '\t'])
    })?;
    let more = !rest[word.len()..].trim().is_empty();
    // `as` casts what stands before it.
    (more && (pieces > 0 || *word != "as")).then_some(pos + word.len())
}

/// Past the piece at `pos` when it only says where the secret comes from.
fn piece_end(text: &str, pos: usize, end: usize, name: &str, pieces: usize) -> Option<usize> {
    let rest = &text[pos..end];
    if rest.starts_with(COMMAND) || (rest.starts_with('`') && backtick_runs_a_command(text, pos)) {
        return Some(end);
    }
    if let Some(open) = TEMPLATES.iter().find(|open| rest.starts_with(**open)) {
        let close = rest[open.len()..].find(TEMPLATE_END)?;
        return Some(pos + open.len() + close + TEMPLATE_END.len());
    }
    if let Some(close) = closed_string_end(text, pos, end) {
        let quote = Quote::value_at(text, pos)?;
        let content = &text[pos + quote.len()..close];
        let readable = content.is_empty() || judge(content, 0, content.len(), "") == Rest::Source;
        return readable.then_some(close + quote.len());
    }
    if let Some(next) = code_end(text, pos, end) {
        return Some(next);
    }
    let stop = |c: char| c.is_ascii_whitespace() || "\"'`)]},;".contains(c);
    let word_end = pos + rest.find(stop).unwrap_or(rest.len());
    let word = &text[pos..word_end];
    let key = pieces > 0
        && word.len() > 1
        && word.ends_with(':')
        && is_identifier(&word[..word.len() - 1]);
    let plain = word.trim_end_matches(['?', '!']).trim_end_matches("[]");
    let readable = key
        || TYPES.contains(&plain)
        || is_kept(word)
        || is_placeholder(word)
        || is_placeholder_word(word)
        || plain_reference_end(text, pos)
            .is_some_and(|ref_end| ref_end == word_end && in_one_case(word))
        || names_the_same(plain, name);
    readable.then_some(word_end)
}

/// Past code standing at `pos`: a path, a call, an index or a type's
/// parameters, a borrow, `await` or `new` before it.
fn code_end(text: &str, pos: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (start, led) = match borrow_end(bytes, pos, end) {
        Some(at) => (at, true),
        None => match CODE_PREFIXES
            .iter()
            .find(|p| text[pos..end].starts_with(**p))
        {
            Some(prefix) => (pos + prefix.len(), true),
            None => (pos, false),
        },
    };
    let read = read_code(bytes, start, end)?;
    let single = &text[start..read.end];
    let a_type = led && TYPES.contains(&single);
    (read.names > 1 || read.brackets > 0 || a_type).then_some(read.end)
}

/// Whether nothing of a piece follows `pos`: a blank, a closing mark that
/// ends it, an operator.
fn at_boundary(bytes: &[u8], pos: usize, end: usize) -> bool {
    let b = bytes[pos];
    let sentence_end = b == b'.' && (pos + 1 >= end || bytes[pos + 1].is_ascii_whitespace());
    b.is_ascii_whitespace()
        || (CLOSERS.contains(&b) && b != b'.' && b != b'_')
        || sentence_end
        || matches!(b, b'=' | b'!' | b'?' | b'&')
}

/// The closing quote of a string the quote at `pos` opens, before `end`.
fn closed_string_end(text: &str, pos: usize, end: usize) -> Option<usize> {
    let quote = Quote::value_at(text, pos)?;
    quote.line_close(text.as_bytes(), pos + quote.len(), end)
}

/// `xxx`, `YOUR_API_KEY`, `your-token-here`: what a sample writes in place
/// of a secret; `$1`, `?`, `%s`: what a query binds it to.
pub(super) fn is_placeholder_word(value: &str) -> bool {
    let crosses = value.len() >= 3 && value.bytes().all(|b| b.eq_ignore_ascii_case(&b'x'));
    let yours = value.get(..5).is_some_and(|head| {
        head.eq_ignore_ascii_case("your_")
            || head.eq_ignore_ascii_case("your-")
            || head.eq_ignore_ascii_case("your ")
    });
    crosses || yours || is_parameter(value)
}

fn is_parameter(value: &str) -> bool {
    PARAMETERS.contains(&value)
        || value
            .strip_prefix('$')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A shell reference whose name is all in one case: `$API_KEY`, `$token`.
fn in_one_case(reference: &str) -> bool {
    let letters = reference.bytes().filter(u8::is_ascii_alphabetic);
    let (upper, lower): (Vec<u8>, Vec<u8>) = letters.partition(u8::is_ascii_uppercase);
    upper.is_empty() || lower.is_empty()
}

/// A name in code that is the key's own (`token: Token`) or one that names
/// a secret in snake case (`key = api_key`): a variable, not its value.
fn names_the_same(word: &str, name: &str) -> bool {
    is_identifier(word)
        && (word.eq_ignore_ascii_case(name) || (word.contains('_') && names_secret(word)))
}

fn is_identifier(word: &str) -> bool {
    word.bytes()
        .next()
        .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
