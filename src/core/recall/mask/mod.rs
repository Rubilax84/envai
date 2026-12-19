//! Masks secrets before text is tokenized, cached, or printed. No regex:
//! linear-time scanning in four steps, once the characters that show
//! nothing are taken out (`invisible`). PEM and PGP private key blocks
//! (`pem`); a markdown table's or a CSV's column under a secret's header
//! (`table`, `csv`); then the named forms, tried at every position: known
//! token shapes and Bearer values (`tokens`, `prefixes`), credentials a URL
//! or an address carries (`url`), HTTP credentials and cookies (`headers`),
//! a long flag that names a secret and a user flag's password (`flags`), a
//! program's password switch (`switches`), and a secret's name in prose or
//! code, after which the rest of its line is masked unless it is a code
//! reference (`line`, `names`, `follow`, `source`, `code`, `next_line`,
//! `fence`, `yaml`, `fold`);
//! last the backstop, any piece that reads as random (`entropy`,
//! `random`), whatever introduces it.
//!
//! Linear time is kept by every matcher: what it scans at a position is
//! either consumed when it matches or bounded by a constant (a name by
//! `MAX_NAME_LEN`), so text built to fail at every position costs no more
//! than any other.

mod code;
mod csv;
mod entropy;
mod fence;
mod flags;
mod fold;
mod follow;
mod headers;
mod invisible;
mod line;
mod names;
mod next_line;
mod pairs;
mod pem;
mod prefixes;
mod quote;
mod random;
mod reference;
mod shape;
mod source;
mod switches;
mod table;
mod tokens;
mod url;
mod value;
mod yaml;

pub const MASKED: &str = "[masked]";
/// Bump on any change to what is masked: caches built under an older
/// version are deleted (`stale`), since they may hold what it let through.
pub const MASK_VERSION: u32 = 11;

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

/// Tried in order at every position, then the rule for a secret's name,
/// then `AFTER_NAMES`; the first to match wins.
const MATCHERS: &[Matcher] = &[
    tokens::try_bearer,
    tokens::try_prefix_token,
    tokens::try_jwt,
    url::try_userinfo,
    url::try_webhook,
    url::try_bot_token,
    headers::try_authorization,
    headers::try_cookie,
    flags::try_long_flag,
    flags::try_user_flag,
    switches::try_program_switch,
];

/// After a secret's name, which masks all its line holds.
const AFTER_NAMES: Matcher = url::try_bare_userinfo;

const MAX_PASSES: usize = 4;

/// Replaces secrets in `text` with `[masked]`. A mask can bring more into a
/// step's reach (the backstop takes the word a rule's value was glued to, a
/// rule reads what the backstop left), so the steps run again until nothing
/// changes. Text the first pass leaves alone is done; every pass that
/// changes something masks more of it, and `MAX_PASSES` bounds the work on
/// text built to keep it going.
pub fn mask(text: &str) -> String {
    mask_by(text, line::try_named)
}

/// The same for what people and agents say to each other, where a secret's
/// name is mostly a word of the argument ("the token goes to the server"):
/// it masks the rest of its line only as a label (`token: x`, `TOKEN=x`).
/// The known shapes and what reads as random are masked as ever.
pub fn mask_discussion(text: &str) -> String {
    mask_by(text, line::try_labelled)
}

fn mask_by(text: &str, named: Matcher) -> String {
    let text = invisible::strip(text);
    let text = text.as_ref();
    let mut masked = mask_once(text, named);
    let mut passes = 1;
    while passes < MAX_PASSES && masked != text {
        let again = mask_once(&masked, named);
        if again == masked {
            break;
        }
        masked = again;
        passes += 1;
    }
    masked
}

fn mask_once(text: &str, named: Matcher) -> String {
    let without_pem = pem::mask_pem(text);
    let columns = csv::mask_columns(&table::mask_columns(&without_pem));
    entropy::mask_random(&mask_inline(&columns, named))
}

fn mask_inline(text: &str, named: Matcher) -> String {
    let matchers = || MATCHERS.iter().copied().chain([named, AFTER_NAMES]);
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        if let Some((emit, next)) = matchers().find_map(|matcher| matcher(text, i, &out)) {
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
    let mut end = pos;
    while end < limit && pred(bytes[end]) {
        end += 1;
    }
    (end - pos <= MAX_NAME_LEN).then_some(end)
}

/// Whether the text at `pos` is already a mask: what `[masked]` replaced
/// is not masked again, so masking twice changes nothing.
fn masked_at(text: &str, pos: usize) -> bool {
    text.as_bytes()[pos..].starts_with(MASKED.as_bytes())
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
