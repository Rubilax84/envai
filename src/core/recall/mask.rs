//! Masks secrets before text is tokenized, cached, or printed. No regex:
//! linear-time scanning for known token prefixes, Bearer tokens, PEM private
//! key blocks, and sensitive key=value / key: value / "key": "value" pairs.

pub const MASKED: &str = "[masked]";
/// Bump on any change to what is masked so cached vectors are rebuilt.
pub const MASK_VERSION: u32 = 1;

const MIN_TOKEN_LEN: usize = 16;

/// Order matters: `sk-ant-` must be checked before `sk-`.
const TOKEN_PREFIXES: &[&str] = &[
    "sk-ant-",
    "sk-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "ghr_",
    "github_pat_",
    "glpat-",
    "xoxb-",
    "xoxp-",
    "AIza",
];

const KEY_SUFFIXES: &[&str] = &[
    "password",
    "passwd",
    "secret",
    "token",
    "api_key",
    "apikey",
    "access_key",
];

/// Replaces secrets in `text` with `[masked]`.
pub fn mask(text: &str) -> String {
    let without_pem = mask_pem(text);
    mask_inline(&without_pem)
}

fn mask_pem(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("-----BEGIN ") {
        let after_begin = &rest[start..];
        let line_end = after_begin.find('\n').unwrap_or(after_begin.len());
        let header = &after_begin[..line_end];
        if !header.contains("PRIVATE KEY-----") {
            let advance = start + "-----BEGIN ".len();
            out.push_str(&rest[..advance]);
            rest = &rest[advance..];
            continue;
        }
        out.push_str(&rest[..start]);
        out.push_str(MASKED);
        rest = match find_pem_end(&after_begin[line_end..]) {
            Some(end) => &after_begin[line_end + end..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

fn find_pem_end(after_header: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(pos) = after_header[offset..].find("-----END ") {
        let at = offset + pos;
        let tail = &after_header[at..];
        let line_end = tail.find('\n').unwrap_or(tail.len());
        if let Some(marker_end) = tail[..line_end].find("PRIVATE KEY-----") {
            return Some(at + marker_end + "PRIVATE KEY-----".len());
        }
        offset = at + "-----END ".len();
    }
    None
}

fn mask_inline(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        let prev = text[..i].chars().next_back();
        if let Some((emit, next)) = try_bearer(text, i, prev)
            .or_else(|| try_prefix_token(text, i, prev))
            .or_else(|| try_key_value(text, i, prev))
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

fn try_bearer(text: &str, i: usize, prev: Option<char>) -> Option<(String, usize)> {
    if !is_word_boundary(prev) || !text[i..].starts_with("Bearer ") {
        return None;
    }
    let val_start = i + "Bearer ".len();
    let val_end = scan_while(text, val_start, |b| {
        !b.is_ascii_whitespace() && b != b'"' && b != b'\''
    });
    if val_end - val_start < MIN_TOKEN_LEN {
        return None;
    }
    Some((format!("Bearer {MASKED}"), val_end))
}

fn try_prefix_token(text: &str, i: usize, prev: Option<char>) -> Option<(String, usize)> {
    if !is_word_boundary(prev) {
        return None;
    }
    let rest = &text[i..];
    if rest.starts_with("AKIA") {
        let body_start = i + 4;
        let body_end = scan_while(text, body_start, |b| {
            b.is_ascii_uppercase() || b.is_ascii_digit()
        });
        if body_end - body_start >= MIN_TOKEN_LEN {
            return Some((MASKED.to_owned(), body_end));
        }
        return None;
    }
    for prefix in TOKEN_PREFIXES {
        if rest.starts_with(prefix) {
            let body_start = i + prefix.len();
            let body_end = scan_while(text, body_start, is_token_char);
            if body_end - body_start >= MIN_TOKEN_LEN {
                return Some((MASKED.to_owned(), body_end));
            }
            return None;
        }
    }
    None
}

fn try_key_value(text: &str, i: usize, prev: Option<char>) -> Option<(String, usize)> {
    if !is_word_boundary(prev) {
        return None;
    }
    let bytes = text.as_bytes();
    let quote = match bytes[i] {
        b'"' | b'\'' => Some(bytes[i]),
        _ => None,
    };
    let name_start = if quote.is_some() { i + 1 } else { i };
    let name_end = scan_while(text, name_start, is_token_char);
    if name_end == name_start {
        return None;
    }
    let name = &text[name_start..name_end];
    let lower = name.to_ascii_lowercase();
    if !KEY_SUFFIXES.iter().any(|suffix| lower.ends_with(suffix)) {
        return None;
    }
    let mut pos = name_end;
    if let Some(q) = quote {
        if bytes.get(pos) != Some(&q) {
            return None;
        }
        pos += 1;
    }
    let sep = *bytes.get(pos)?;
    if sep != b'=' && sep != b':' {
        return None;
    }
    pos += 1;
    pos = scan_while(text, pos, |b| b == b' ' || b == b'\t');
    let first = *bytes.get(pos)?;
    if first == b'\n' || first == b'\r' {
        return None;
    }
    let prefix = &text[i..pos];
    if first == b'"' || first == b'\'' {
        let val_start = pos + 1;
        let val_end = scan_quoted(bytes, val_start, first);
        if val_end == val_start || &text[val_start..val_end] == MASKED {
            return None;
        }
        let close = bytes.get(val_end) == Some(&first);
        let q = first as char;
        let next = if close { val_end + 1 } else { val_end };
        let emitted = if close {
            format!("{prefix}{q}{MASKED}{q}")
        } else {
            format!("{prefix}{q}{MASKED}")
        };
        return Some((emitted, next));
    }
    let val_end = scan_while(text, pos, is_unquoted_value_char);
    if val_end == pos || &text[pos..val_end] == MASKED {
        return None;
    }
    Some((format!("{prefix}{MASKED}"), val_end))
}

fn is_unquoted_value_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'')
}

fn scan_while(text: &str, mut pos: usize, pred: impl Fn(u8) -> bool) -> usize {
    let bytes = text.as_bytes();
    while pos < bytes.len() && pred(bytes[pos]) {
        pos += 1;
    }
    pos
}

fn scan_quoted(bytes: &[u8], mut pos: usize, quote: u8) -> usize {
    while pos < bytes.len() {
        let b = bytes[pos];
        if b == b'\n' || b == b'\r' {
            break;
        }
        if b == b'\\' && pos + 1 < bytes.len() {
            pos += 2;
            continue;
        }
        if b == quote {
            break;
        }
        pos += 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_every_known_prefix_and_leaves_short_tokens() {
        let tail = "0123456789abcdef";
        let prefixes = [
            "sk-ant-",
            "sk-",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "glpat-",
            "xoxb-",
            "xoxp-",
            "AIza",
        ];
        for prefix in prefixes {
            let token = format!("{prefix}{tail}");
            assert_eq!(mask(&format!("key {token} end")), "key [masked] end");
        }
        assert_eq!(mask("AKIAIOSFODNN7EXAMPLE"), "[masked]");
        assert_eq!(mask("AKIAlowercase12345678"), "AKIAlowercase12345678");
        assert_eq!(mask("sk-x"), "sk-x");
        assert_eq!(mask("sk-123456789012345"), "sk-123456789012345");
        assert_eq!(mask("task-0123456789abcdef"), "task-0123456789abcdef");
    }

    #[test]
    fn masks_bearer_tokens_only_when_long_enough() {
        assert_eq!(
            mask("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abc"),
            "Authorization: Bearer [masked]"
        );
        assert_eq!(
            mask(r#"{"auth": "Bearer 0123456789abcdef"}"#),
            r#"{"auth": "Bearer [masked]"}"#
        );
        assert_eq!(mask("Bearer short"), "Bearer short");
    }

    #[test]
    fn masks_pem_private_key_blocks_and_leaves_public_certs() {
        let pem = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAK\n-----END RSA PRIVATE KEY-----\nafter";
        assert_eq!(mask(pem), "before\n[masked]\nafter");
        let truncated = "-----BEGIN PRIVATE KEY-----\nMIIEowIBAAK";
        assert_eq!(mask(truncated), "[masked]");
        let cert = "-----BEGIN CERTIFICATE-----\nABC\n-----END CERTIFICATE-----";
        assert_eq!(mask(cert), cert);
    }

    #[test]
    fn masks_key_value_forms_case_insensitively() {
        assert_eq!(mask("DB_PASSWORD=hunter2"), "DB_PASSWORD=[masked]");
        assert_eq!(mask("passwd: mypass"), "passwd: [masked]");
        assert_eq!(
            mask(r#""api_key": "secret123""#),
            r#""api_key": "[masked]""#
        );
        assert_eq!(mask(r#""apiKey": "s""#), r#""apiKey": "[masked]""#);
        assert_eq!(mask("access_key='xyz'"), "access_key='[masked]'");
        assert_eq!(mask("CLIENT_SECRET=abc, ok"), "CLIENT_SECRET=[masked], ok");
        assert_eq!(mask("auth_token: tok123"), "auth_token: [masked]");
        assert_eq!(mask("password:\nnext"), "password:\nnext");
        assert_eq!(mask(r#""password": """#), r#""password": """#);
    }
}
