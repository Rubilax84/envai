//! PEM private key blocks, header to footer (or to the end when the footer
//! is missing). Certificates and public keys stay.

use super::MASKED;

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
/// How a private key's label ends: `-----BEGIN RSA PRIVATE KEY-----`, and
/// OpenPGP's armour, `-----BEGIN PGP PRIVATE KEY BLOCK-----`.
const PRIVATE_LABELS: &[&str] = &["PRIVATE KEY", "PRIVATE KEY BLOCK"];
const DASHES: &str = "-----";

/// A PEM label line is short (`-----BEGIN ENCRYPTED PRIVATE KEY-----`):
/// a private label is looked for this far past `BEGIN` or `END` only, so
/// a line of thousands of markers is not read again from each.
const LABEL_MAX: usize = 64;

pub(super) fn mask_pem(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(BEGIN) {
        let after_begin = &rest[start..];
        let Some(label_end) = private_label_end(after_begin) else {
            let advance = start + BEGIN.len();
            out.push_str(&rest[..advance]);
            rest = &rest[advance..];
            continue;
        };
        out.push_str(&rest[..start]);
        out.push_str(MASKED);
        rest = match find_pem_end(&after_begin[label_end..]) {
            Some(end) => &after_begin[label_end + end..],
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
        if let Some(label_end) = private_label_end(&after_header[at..]) {
            return Some(at + label_end);
        }
        offset = at + END.len();
    }
    None
}

/// Where a private key's label ends on the marker line `line` starts
/// (`-----BEGIN ` or `-----END `), when its label is one: capitals, digits
/// and spaces ending in a private label, within `LABEL_MAX` bytes. Text
/// that only holds one further on (`-----BEGIN x=[masked] PRIVATE
/// KEY-----`) is no label: masking it would depend on what an earlier pass
/// shortened.
fn private_label_end(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let label_start = bytes.iter().position(|&b| b == b' ')? + 1;
    let limit = bytes.len().min(label_start + LABEL_MAX);
    let label_end = label_start
        + bytes[label_start..limit]
            .iter()
            .take_while(|&&b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b' ')
            .count();
    let label = &line[label_start..label_end];
    let private = PRIVATE_LABELS.iter().any(|name| label.ends_with(name));
    (private && line[label_end..].starts_with(DASHES)).then_some(label_end + DASHES.len())
}
