//! The line a start says once for what the watch moved out of its profile.

use std::path::{Path, PathBuf};

use super::names::Named;

/// The most characters of a name in it.
const NAME: usize = 40;

/// None where nothing was `moved`.
pub fn at_start(moved: &[PathBuf], home: &Path) -> Option<String> {
    let (first, more) = moved.split_first()?;
    let name = Named::of(first, home).shown(NAME);
    Some(match more.len() {
        0 => format!(
            "envai: the watch moved {name} out of this profile to the quarantine: envai watch \
             shows why and puts it back"
        ),
        more => format!(
            "envai: the watch moved {name} and {more} more out of this profile to the quarantine: \
             envai watch shows why and puts them back"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_names_the_first_counts_the_rest_and_says_what_shows_them() {
        let home = Path::new("/h");
        let unit = |name: &str| home.join(".claude/skills").join(name);
        assert_eq!(at_start(&[], home), None);
        assert_eq!(
            at_start(&[unit("demo")], home).unwrap(),
            "envai: the watch moved skill \"demo\" out of this profile to the quarantine: envai watch shows why and puts it back"
        );
        assert_eq!(
            at_start(&[unit("demo"), unit("b"), unit("c")], home).unwrap(),
            "envai: the watch moved skill \"demo\" and 2 more out of this profile to the quarantine: envai watch shows why and puts them back"
        );
        let odd = at_start(&[unit(&format!("a\n\"{}", "x".repeat(200)))], home).unwrap();
        assert!(
            odd.contains("skill \"a\\u{000A}_xxx") && odd.contains("…\" out of"),
            "{odd}"
        );
        assert_eq!(odd.lines().count(), 1);
    }
}
