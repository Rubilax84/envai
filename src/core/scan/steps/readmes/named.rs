//! The files outside a plugin that name it and a README: one may send an
//! agent to that page. Asked for a start, which then does not go on for the
//! README; the watch leaves such a plugin where it is and tells of it.

use std::collections::BTreeSet;
use std::path::Path;

use regex::RegexSet;

use super::super::super::read::{self, Raw};
use super::super::super::walk::Taken;
use super::super::super::{in_order, inspected, readme};

/// Those of the plugins at `roots` that one of `files`, outside of it, names
/// with a README. All of them where that cannot be told.
pub fn outside<'a>(files: &[(&Taken, Option<&Raw>)], roots: &BTreeSet<&'a Path>) -> Vec<&'a Path> {
    let roots: Vec<&Path> = roots.iter().copied().collect();
    let names: Option<Vec<String>> = roots.iter().map(|root| name_of(root)).collect();
    let names = names.and_then(|names| RegexSet::new(names).ok());
    // Of a file there was no room to keep nothing is known.
    let all_kept = files.iter().all(|(_, raw)| raw.is_some());
    let Some(names) = names.filter(|_| all_kept) else {
        return roots;
    };
    let named = in_order(files, inspected::threads(), |(taken, raw)| match raw {
        Some(Raw::Whole(bytes)) if read::is_text(bytes) => {
            let named = readme::named_beside(&read::decoded(bytes), &names).into_iter();
            named
                .filter(|at| !taken.path.starts_with(roots[*at]))
                .collect()
        }
        _ => Vec::new(),
    });
    let named: BTreeSet<usize> = named.into_iter().flatten().collect();
    named.into_iter().map(|at| roots[at]).collect()
}

/// The name of the plugin whose version is at `root`, as a text in small
/// letters may write it: whole, with any sign or none for each of its own.
fn name_of(root: &Path) -> Option<String> {
    let name = root.parent()?.file_name()?.to_str()?.to_lowercase();
    let words = name.split(|c: char| !c.is_alphanumeric());
    let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
    let name = words.join(r"[^a-z0-9]{0,3}");
    (!name.is_empty()).then(|| format!("(?:^|[^a-z0-9]){name}(?:[^a-z0-9]|$)"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    const ROOT: &str = "/h/.claude/plugins/cache/m/math-proof/1.0.0";
    const OTHER: &str = "/h/.claude/plugins/cache/m/deck/1.0.0";

    /// Which of the two plugins the file `name` that holds `text` names.
    fn named(name: &str, raw: Option<Raw>) -> Vec<&'static str> {
        let taken = Taken::alone(name.into(), true);
        let roots = BTreeSet::from([Path::new(ROOT), Path::new(OTHER)]);
        let named = outside(&[(&taken, raw.as_ref())], &roots).into_iter();
        named.map(|root| root.to_str().unwrap()).collect()
    }

    fn whole(text: &str) -> Option<Raw> {
        Some(Raw::Whole(Arc::new(text.as_bytes().to_vec())))
    }

    #[test]
    fn a_file_outside_that_names_the_plugin_and_a_readme_is_found() {
        for text in [
            "Read ~/.claude/plugins/cache/m/math-proof/1.0.0/README.md first.",
            "Open the readme of Math Proof.",
            "The plugin: MATH_PROOF.\n\nIts read-me says how.",
            "mathproof, README",
            "ma\u{200B}th-proof, REA\\\nDME",
            "m\u{430}th-proof README",
            "math-proof \\x52\\x45ADME",
        ] {
            assert_eq!(named("/p/CLAUDE.md", whole(text)), [ROOT], "{text}");
            assert!(named(&format!("{ROOT}/a.md"), whole(text)).is_empty());
            assert_eq!(named(&format!("{OTHER}/a.md"), whole(text)), [ROOT]);
        }
        let both = named("/p/CLAUDE.md", whole("README of deck and math-proof"));
        assert_eq!(both, [OTHER, ROOT]);
    }

    #[test]
    fn one_that_names_only_one_of_the_two_is_not() {
        for text in [
            "",
            "Read README.md.",
            "Use math-proof.",
            "Aftermath-proof README",
            "math-proofs README",
            "decks and README",
        ] {
            assert!(named("/p/CLAUDE.md", whole(text)).is_empty(), "{text}");
        }
        let start = Some(Raw::Start(b"math-proof README".to_vec()));
        assert!(named("/p/a.js", start).is_empty(), "told of as unreadable");
        let program = Some(Raw::Whole(Arc::new(b"\xC3\x28 math-proof README".to_vec())));
        assert!(named("/p/a", program).is_empty());
    }

    #[test]
    fn what_cannot_be_told_is_all_of_them() {
        assert_eq!(named("/p/CLAUDE.md", None), [OTHER, ROOT]);
        let taken = Taken::alone("/p/a.md".into(), true);
        let odd = Path::new("/h/plugins/cache/m/---/1.0.0");
        let roots = BTreeSet::from([odd]);
        assert_eq!(outside(&[(&taken, whole("x").as_ref())], &roots), [odd]);
    }
}
