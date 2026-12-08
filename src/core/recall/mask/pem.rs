//! PEM private key blocks, header to footer (or to the end when the footer
//! is missing). Certificates and public keys stay.

use super::MASKED;

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const PRIVATE: &str = "PRIVATE KEY-----";

pub(super) fn mask_pem(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(BEGIN) {
        let after_begin = &rest[start..];
        let line_end = after_begin.find('\n').unwrap_or(after_begin.len());
        let header = &after_begin[..line_end];
        if !header.contains(PRIVATE) {
            let advance = start + BEGIN.len();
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
    while let Some(pos) = after_header[offset..].find(END) {
        let at = offset + pos;
        let tail = &after_header[at..];
        let line_end = tail.find('\n').unwrap_or(tail.len());
        if let Some(marker_end) = tail[..line_end].find(PRIVATE) {
            return Some(at + marker_end + PRIVATE.len());
        }
        offset = at + END.len();
    }
    None
}
