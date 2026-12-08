//! Masks secrets before text is tokenized, cached, or printed. No regex:
//! linear-time scanning, one kind of secret per module: PEM private key
//! blocks (`pem`), known token shapes and Bearer values (`tokens`), the
//! password of a URL (`url`), and values whose key names a secret
//! (`key_value`).

mod key_value;
mod pem;
mod tokens;
mod url;

pub const MASKED: &str = "[masked]";
/// Bump on any change to what is masked: caches built under an older
/// version are deleted (`stale`), since they may hold what it let through.
pub const MASK_VERSION: u32 = 2;

/// A token body shorter than this is left alone: too short to be a secret
/// and too likely to be an ordinary word.
const MIN_TOKEN_LEN: usize = 16;

/// What one matcher found at a position: the text to emit and where to go on.
type Found = Option<(String, usize)>;

/// Replaces secrets in `text` with `[masked]`.
pub fn mask(text: &str) -> String {
    let without_pem = pem::mask_pem(text);
    mask_inline(&without_pem)
}

fn mask_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let prev = text[..i].chars().next_back();
        if let Some((emit, next)) = tokens::try_bearer(text, i, prev)
            .or_else(|| tokens::try_prefix_token(text, i, prev))
            .or_else(|| tokens::try_jwt(text, i, prev))
            .or_else(|| url::try_userinfo(text, i, prev))
            .or_else(|| key_value::try_key_value(text, i, prev))
        {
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

fn is_word_boundary(prev: Option<char>) -> bool {
    prev.is_none_or(|c| !c.is_ascii_alphanumeric() && c != '_')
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

#[cfg(test)]
mod tests;
