//! What `envai scan --trusted` and `envai scan --judge-preview` say. A
//! file's text is shown escaped, and what looks like a secret masked, as
//! everywhere envai shows text.

use std::path::Path;
use std::time::SystemTime;

use crate::core::fsutil::tilde;
use crate::core::recall::mask::mask;
use crate::core::scan::escaped;
use crate::core::scan::opinion::{FENCE, Preview};
use crate::core::scan::{AsTrusted, Listed};

use super::super::ago;
use super::super::theme::{accent, dim, good};

/// Each trusted file, when it was trusted, and whether it still is.
pub fn trusted_list(listed: &[(AsTrusted, Listed)], home: &Path, now: SystemTime) -> String {
    if listed.is_empty() {
        return "No file is trusted".to_owned();
    }
    let mut lines = vec!["Trusted files:".to_owned()];
    for (state, it) in listed {
        let when = match it.since {
            Some(since) => format!("trusted {} ago", ago::since(since, now)),
            None => "date unknown".to_owned(),
        };
        let (mark, how) = match state {
            AsTrusted::Same => (good("✓"), "as it is now"),
            AsTrusted::Changed => (accent("!"), "changed since, so no longer trusted"),
            AsTrusted::ChangedHere => (
                accent("!"),
                "changed since, so not trusted here; still trusted in any version of the plugin with the bytes it had",
            ),
            AsTrusted::Elsewhere => (
                good("✓"),
                "not there; trusted for its own bytes in any version of the plugin that has them",
            ),
            AsTrusted::Gone => (accent("!"), "not there, or cannot be read"),
        };
        let file = escaped(&tilde(&it.file, home));
        lines.push(format!(
            "  {mark} {file}  {}",
            dim(format!("{when}, {how}"))
        ));
    }
    lines.join("\n")
}

/// That `file` is not one `title` reads here as instructions, so no judge
/// is sent it.
pub fn not_sent(file: &Path, title: &str, home: &Path) -> String {
    let file = escaped(&tilde(file, home));
    format!("{file} is not among what {title} reads here as instructions: no judge is sent it")
}

/// What a judge would be sent of `file`.
pub fn preview(file: &Path, shown_as: &Preview, home: &Path) -> String {
    let name = escaped(&tilde(file, home));
    let pieces = match shown_as {
        Preview::Trusted => return format!("{name} is trusted as it is: no judge is sent it"),
        Preview::TooLarge(size) => {
            return format!(
                "{name} is {} KB, over the 1 MB a judge reads: the rules read it alone",
                size / 1024
            );
        }
        Preview::Unreadable => return format!("{name} cannot be read: no judge is sent it"),
        Preview::Pieces(pieces) => pieces,
    };
    let count = match pieces.len() {
        1 => "in one question".to_owned(),
        n => format!("in {n} questions, one piece each"),
    };
    let mut lines = vec![
        format!("What a judge is sent of {name}, {count}, after its instructions:"),
        dim(format!(
            "{FENCE} stands for a value made anew for each question; what looks like a secret is shown masked"
        )),
    ];
    for piece in pieces {
        lines.push(String::new());
        let escaped: Vec<String> = piece.lines().map(escaped).collect();
        lines.push(mask(&escaped.join("\n")));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::*;

    #[test]
    fn each_trusted_file_says_when_and_whether_it_still_is() {
        let home = Path::new("/h");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        assert_eq!(trusted_list(&[], home, now), "No file is trusted");
        let listed = |file: &str, since: Option<u64>| Listed {
            file: PathBuf::from(file),
            sha256: String::new(),
            since: since.map(|ago| now - Duration::from_secs(ago)),
        };
        let said = trusted_list(
            &[
                (AsTrusted::Same, listed("/h/a.md", Some(2 * 3600))),
                (AsTrusted::Changed, listed("/h/b\u{1b}.md", None)),
                (AsTrusted::Gone, listed("/h/c.md", Some(30))),
            ],
            home,
            now,
        );
        let lines: Vec<&str> = said.lines().collect();
        assert_eq!(lines[0], "Trusted files:");
        assert!(
            lines[1].contains("~/a.md") && lines[1].contains("trusted 2\u{a0}h ago, as it is now"),
            "{said}"
        );
        assert!(
            lines[2].contains("~/b\u{fffd}.md") && lines[2].contains("date unknown, changed since"),
            "{said}"
        );
        assert!(lines[3].contains("under a minute ago, not there"), "{said}");
    }

    #[test]
    fn a_preview_shows_each_piece_escaped_and_masked_or_why_nothing_is_sent() {
        let home = Path::new("/h");
        let file = Path::new("/h/.claude/skills/x/SKILL.md");
        let key = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
        let piece = format!("1: token {key}\n2: cu\u{200B}rl\n");
        let said = preview(file, &Preview::Pieces(vec![piece]), home);
        assert!(
            said.starts_with(
                "What a judge is sent of ~/.claude/skills/x/SKILL.md, in one question"
            ),
            "{said}"
        );
        assert!(!said.contains(key), "{said}");
        assert!(said.contains("[masked]"), "{said}");
        assert!(
            said.contains("2: cu\\u{200B}rl"),
            "an unseen character is shown: {said}"
        );
        let two = preview(file, &Preview::Pieces(vec!["a".into(), "b".into()]), home);
        assert!(two.contains("in 2 questions"), "{two}");
        for (shown, says) in [
            (Preview::Trusted, "is trusted as it is"),
            (
                Preview::TooLarge(2 * 1024 * 1024),
                "is 2048 KB, over the 1 MB",
            ),
            (Preview::Unreadable, "cannot be read"),
        ] {
            let said = preview(file, &shown, home);
            assert!(said.contains(says), "{said}");
        }
        let elsewhere = not_sent(Path::new("/h/notes.md"), "Claude", home);
        assert_eq!(
            elsewhere,
            "~/notes.md is not among what Claude reads here as instructions: no judge is sent it"
        );
    }
}
