//! The head of a long text as `--show` prints it: masked whole first, then
//! its first `LINES` lines and at most `BYTES` of them, with a marker that
//! says what the cut left out. Masking before the cut keeps a secret from
//! being cut under the length its rule masks (`entry::masked_cut`); what is
//! masked is itself bounded to `READ_BYTES`, far past anything printed, so
//! a megabyte of output costs no more than its start.

use super::entry::cut_bytes;
use super::mask::mask;

const LINES: usize = 20;
const BYTES: usize = 2 * 1024;
const READ_BYTES: usize = 64 * 1024;

/// `text`'s head (see the module's text); blank text is none.
pub(super) fn head(text: &str) -> Option<String> {
    let text = text.trim_end();
    if text.trim().is_empty() {
        return None;
    }
    let masked = mask(cut_bytes(text, READ_BYTES));
    let joined = masked.lines().take(LINES).collect::<Vec<_>>().join("\n");
    let kept = cut_bytes(&joined, BYTES);
    let cut = text.len() > READ_BYTES || masked.lines().nth(LINES).is_some() || kept != joined;
    Some(match cut {
        true => format!(
            "{kept}\n[cut: {} of {} lines shown]",
            kept.lines().count(),
            text.lines().count()
        ),
        false => kept.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_text_is_whole_and_blank_text_is_none() {
        assert_eq!(head("one\ntwo\n").as_deref(), Some("one\ntwo"));
        assert_eq!(head(" \n\t\n"), None);
        assert_eq!(head(""), None);
    }

    #[test]
    fn a_long_text_is_cut_at_its_lines_and_says_so() {
        let text: Vec<String> = (1..=30).map(|n| format!("line {n}")).collect();
        let shown = head(&text.join("\n")).unwrap();
        let expected = format!("{}\n[cut: 20 of 30 lines shown]", text[..20].join("\n"));
        assert_eq!(shown, expected);
        let exactly: Vec<String> = (1..=LINES).map(|n| format!("l{n}")).collect();
        assert_eq!(head(&exactly.join("\n")).unwrap(), exactly.join("\n"));
    }

    #[test]
    fn a_wide_text_is_cut_at_its_bytes_and_says_so() {
        let wide = format!("{}\n{}", "é".repeat(BYTES), "next");
        let shown = head(&wide).unwrap();
        let (kept, marker) = shown.rsplit_once('\n').unwrap();
        assert_eq!(kept, "é".repeat(BYTES / 2));
        assert_eq!(marker, "[cut: 1 of 2 lines shown]");
    }

    #[test]
    fn a_secret_is_masked_before_the_cut() {
        let token = concat!("ghp_", "Ab1Cd2Ef3Gh4Ij5Kl6Mn7Op8Qr9St0Uv1Wx2");
        let text = format!("{}{token}", "a ".repeat(BYTES / 2 - 4));
        let shown = head(&text).unwrap();
        assert!(!shown.contains("ghp_"), "{shown}");
        assert!(!shown.contains("Ab1Cd2"), "{shown}");
    }

    #[test]
    fn a_text_past_what_is_read_says_it_was_cut_though_its_mask_is_short() {
        let key = format!(
            "{}\n{}\n{}\nafter",
            concat!("-----BEGIN ", "PRIVATE KEY-----"),
            "A".repeat(READ_BYTES),
            concat!("-----END ", "PRIVATE KEY-----"),
        );
        assert_eq!(head(&key).unwrap(), "[masked]\n[cut: 1 of 4 lines shown]");
    }

    #[test]
    fn a_huge_text_is_read_only_as_far_as_its_head() {
        let huge = "x\n".repeat(READ_BYTES);
        let shown = head(&huge).unwrap();
        assert!(shown.ends_with(&format!("[cut: 20 of {READ_BYTES} lines shown]")));
    }
}
