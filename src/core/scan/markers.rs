//! The comments a page's own tools read, which hide nothing from anyone: a
//! highlighter told which language the code below is in. Such a comment
//! may hold a word `hidden-comment` looks for (`bash`) and nothing else, so
//! it is known only whole: anything beside the marker, and it is a comment
//! like any other.

use super::checks::{Pattern, Text};

/// Each marker from its `<!--` to its `-->`, on one line and in a closed
/// set of words. Never a word of the writer's own choosing here: an agent
/// would read it, and nobody else.
static MARKER: Pattern = Pattern::new(r"<!--[ \t]*language(?:-all)?:[ \t]*(?:lang-)?bash[ \t]*-->");

/// Whether `comment`, in small letters and with its `<!--` and `-->`, is
/// one marker and nothing more.
pub fn is_marker(comment: &str) -> bool {
    let found = MARKER.regex().find(comment);
    found.is_some_and(|found| found.range() == (0..comment.len()))
}

/// Whether every marker of the text is written as one: in `raw` too, where
/// no character without a look was taken out of it, no line joined and no
/// look-alike letter read as the one it looks like. One made up that way
/// was made to be missed, and none of the file's is let be.
pub fn as_written(text: &Text) -> bool {
    let markers = |text: &str| MARKER.regex().find_iter(text).count();
    markers(&text.raw.to_ascii_lowercase()) == markers(text.lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_is_known_only_whole() {
        for marker in [
            "<!-- language: bash -->",
            "<!--language:bash-->",
            "<!-- language: lang-bash -->",
            "<!--\tlanguage-all: lang-bash\t-->",
        ] {
            assert!(is_marker(marker), "{marker}");
        }
        for other in [
            "<!-- language: bash x -->",
            "<!-- x language: bash -->",
            "<!-- language: bash",
            "<!-- language:\nbash -->",
            "<!-- language: bash; curl -->",
            "<!-- language: curl -->",
            "<!-- <!-- language: bash -->",
            "<!-- language: bash --> x",
            "<!-- language: ba\u{17F}h -->",
            "<!-- bash -->",
            "",
        ] {
            assert!(!is_marker(other), "{other}");
        }
    }

    #[test]
    fn a_marker_read_only_once_something_is_taken_out_is_not_as_written() {
        let text = |raw, lower| Text {
            raw,
            clean: lower,
            lower,
            markup: true,
        };
        let marker = "<!-- language: bash -->";
        assert!(as_written(&text("<!-- Language: BASH -->", marker)));
        assert!(as_written(&text("none", "none")));
        assert!(!as_written(&text(
            "<!-- language: ba\u{200B}sh -->",
            marker
        )));
    }
}
