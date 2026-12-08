//! Masks secrets before text is tokenized, cached, or printed. No regex:
//! linear-time scanning, one kind of secret per module: PEM private key
//! blocks (`pem`), known token shapes and Bearer values (`tokens`), what a
//! URL carries (`url`), credentials and cookies in HTTP headers
//! (`headers`), a secret passed on a command line (`flags`, `switches`),
//! the password of a connection string (`connection`), and values whose
//! key names a secret (`key_value`).
//!
//! Linear time is kept by every matcher: what it scans at a position is
//! either consumed when it matches or bounded by a constant (a name by
//! `MAX_NAME_LEN`), so text built to fail at every position costs no more
//! than any other.

mod block;
mod connection;
mod flags;
mod headers;
mod key_value;
mod pem;
mod quote;
mod reference;
mod shape;
mod switches;
mod tokens;
mod url;

pub const MASKED: &str = "[masked]";
/// Bump on any change to what is masked: caches built under an older
/// version are deleted (`stale`), since they may hold what it let through.
pub const MASK_VERSION: u32 = 4;

/// A token body shorter than this is left alone: too short to be a secret
/// and too likely to be an ordinary word.
const MIN_TOKEN_LEN: usize = 16;

/// A name longer than this is not a key or a flag: it bounds the scan a
/// failed match costs at each position.
const MAX_NAME_LEN: usize = 64;

/// What one matcher found at a position: the text to emit and where to go on.
type Found = Option<(String, usize)>;

/// A matcher reads the text at a position, given what was written before
/// it. What it reads behind is that output, never the text: a second pass
/// reads behind each position exactly what the first wrote there, which
/// is what keeps masking twice from changing anything.
type Matcher = fn(&str, usize, &str) -> Found;

/// Tried in order at every position; the first to match wins.
const MATCHERS: &[Matcher] = &[
    tokens::try_bearer,
    tokens::try_prefix_token,
    tokens::try_jwt,
    url::try_userinfo,
    url::try_webhook,
    headers::try_authorization,
    headers::try_cookie,
    flags::try_long_flag,
    switches::try_switch,
    connection::try_pwd,
    key_value::try_key_value,
];

/// Whether a key or field called `name` holds a secret (`api_key`,
/// `DB_PASSWORD`), for a reader that renders structured input and can hide
/// such a value whole.
pub fn names_secret(name: &str) -> bool {
    key_value::names_secret(name)
}

/// Replaces secrets in `text` with `[masked]`.
pub fn mask(text: &str) -> String {
    let without_pem = pem::mask_pem(text);
    mask_inline(&without_pem)
}

fn mask_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some((emit, next)) = MATCHERS.iter().find_map(|matcher| matcher(text, i, &out)) {
            out.push_str(&emit);
            i = next;
            continue;
        }
        let ch = text[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn last_char(before: &str) -> Option<char> {
    before.chars().next_back()
}

fn is_word_boundary(before: &str) -> bool {
    last_char(before).is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn scan_while(text: &str, mut pos: usize, pred: impl Fn(u8) -> bool) -> usize {
    let bytes = text.as_bytes();
    while pos < bytes.len() && pred(bytes[pos]) {
        pos += 1;
    }
    pos
}

/// The end of a name of token characters starting at `pos`; none when it
/// runs past `MAX_NAME_LEN`.
fn scan_name(text: &str, pos: usize) -> Option<usize> {
    scan_capped(text, pos, is_token_char)
}

/// Like `scan_while`, but none when the run goes past `MAX_NAME_LEN`.
fn scan_capped(text: &str, pos: usize, pred: impl Fn(u8) -> bool) -> Option<usize> {
    let bytes = text.as_bytes();
    let limit = bytes.len().min(pos + MAX_NAME_LEN + 1);
    let end = pos + bytes[pos..limit].iter().take_while(|&&b| pred(b)).count();
    (end - pos <= MAX_NAME_LEN).then_some(end)
}

/// Whether the text at `pos` is already a mask: what `[masked]` replaced
/// is not masked again, so masking twice changes nothing.
fn masked_at(text: &str, pos: usize) -> bool {
    text[pos..].starts_with(MASKED)
}

/// The mask at `pos`, kept, after the text from `from`. A matcher whose
/// value is masked already passes over it as it did when it masked it:
/// declined, what the first pass consumed would be read by the other
/// matchers on the second.
fn keep_masked(text: &str, from: usize, pos: usize) -> Found {
    let end = pos + MASKED.len();
    masked_at(text, pos).then(|| (text[from..end].to_owned(), end))
}

/// Past the spaces and tabs at `pos`.
fn skip_blanks(bytes: &[u8], pos: usize) -> usize {
    pos + bytes[pos..]
        .iter()
        .take_while(|&&b| b == b' ' || b == b'\t')
        .count()
}

#[cfg(test)]
mod tests;
