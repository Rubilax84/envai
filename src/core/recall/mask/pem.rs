//! PEM private key blocks, header to footer (or to the end when the footer
//! is missing). Certificates and public keys stay.

use super::MASKED;

const BEGIN: &str = "-----BEGIN ";
const END: &str = "-----END ";
const PRIVATE: &str = "PRIVATE KEY-----";

/// A PEM label line is short (`-----BEGIN ENCRYPTED PRIVATE KEY-----`):
/// `PRIVATE KEY-----` is looked for this far past `BEGIN` or `END` only, so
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

/// Where `PRIVATE KEY-----` ends on the marker line `line` starts, when it
/// is there within `LABEL_MAX` bytes.
fn private_label_end(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let label = &bytes[..bytes.len().min(LABEL_MAX)];
    let label = &label[..label
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(label.len())];
    let at = label
        .windows(PRIVATE.len())
        .position(|window| window == PRIVATE.as_bytes())?;
    Some(at + PRIVATE.len())
}
