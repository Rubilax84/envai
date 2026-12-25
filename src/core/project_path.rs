//! Whether a path someone else names (git, a record) may be a file of a
//! project, told by the name alone, before anything is opened there.

use std::ffi::OsStr;
use std::path::{Component, Path};

const GIT: &str = ".git";
/// Characters a disk of Apple's older kind (HFS+) leaves out of a name as
/// it compares two, as git counts them.
const NOT_COMPARED: [std::ops::RangeInclusive<char>; 4] = [
    '\u{200C}'..='\u{200F}',
    '\u{202A}'..='\u{202E}',
    '\u{206A}'..='\u{206F}',
    '\u{FEFF}'..='\u{FEFF}',
];

/// Whether `path` is one of the project's own: inside it, and no part of a
/// repository's `.git`, whose settings and hooks run by themselves. git
/// itself takes no file with such a part.
pub fn is_inside(path: &Path) -> bool {
    let mut parts = path.components();
    parts.clone().next().is_some()
        && parts.all(|part| match part {
            Component::Normal(name) => !is_git(name),
            _ => false,
        })
}

/// Whether some disk takes `name` for `.git`.
fn is_git(name: &OsStr) -> bool {
    if name.eq_ignore_ascii_case(GIT) {
        return true;
    }
    let Some(name) = name.to_str().filter(|name| !name.is_ascii()) else {
        return false;
    };
    let is_compared = |c: &char| !NOT_COMPARED.iter().any(|range| range.contains(c));
    let compared: String = name.chars().filter(is_compared).collect();
    compared.eq_ignore_ascii_case(GIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_way_down_past_no_git_is_inside() {
        let inside = [
            "a",
            "a/b.txt",
            "lib/own/",
            ".gitignore",
            ".github/x",
            "a.git",
            "\u{e9}/.gits",
            "\u{200d}",
            "..a",
        ];
        for path in inside {
            assert!(is_inside(Path::new(path)), "{path:?}");
        }
        let outside = [
            "",
            ".",
            "/",
            "/a",
            "..",
            "../a",
            "a/../../b",
            "a/..",
            ".git",
            ".git/config",
            "a/.git/hooks/x",
            ".GIT/config",
            ".Git",
            ".g\u{200c}it/config",
            "\u{feff}.GIT/a",
            ".git\u{202a}",
            ".gi\u{206f}t",
        ];
        for path in outside {
            assert!(!is_inside(Path::new(path)), "{path:?}");
        }
    }
}
