//! What was moved or left, named for a person: `skill "demo"`. A name is its
//! author's, so it is made safe and shortened by itself, and stands in
//! quotes it cannot close: it can neither push out what envai says nor pose
//! as it.

use std::path::{Component, Path};

use crate::core::scan::escaped;

/// The folders of an agent's that hold what can be moved, and what one thing
/// in each is called.
const KINDS: [(&str, &str); 6] = [
    ("skills", "skill"),
    ("plugins", "plugin"),
    ("commands", "command"),
    ("agents", "agent"),
    ("rules", "rule"),
    ("prompts", "prompt"),
];
/// Where a plugin's name is, below `plugins/cache/<marketplace>`; its
/// version, the folder that is moved, says little.
const PLUGIN: usize = 2;

/// A unit by its kind and its name.
#[derive(Debug, PartialEq, Eq)]
pub struct Named {
    kind: &'static str,
    name: String,
}

impl Named {
    pub fn of(unit: &Path, home: &Path) -> Self {
        let below = unit.strip_prefix(home).unwrap_or(unit);
        let parts: Vec<String> = below
            .components()
            .filter_map(|part| match part {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        let found = parts.iter().enumerate().find_map(|(at, part)| {
            let (_, kind) = KINDS.iter().find(|(folder, _)| folder == part)?;
            Some((at, *kind))
        });
        let last = parts.last().cloned().unwrap_or_default();
        let (kind, name) = match found {
            Some((at, kind @ "plugin")) => {
                let named = parts.get(at + 1 + PLUGIN).cloned();
                (kind, named.unwrap_or(last))
            }
            Some((_, kind)) => (kind, last),
            None => ("file", last),
        };
        Self { kind, name }
    }

    /// With at most `most` characters of its name.
    pub fn shown(&self, most: usize) -> String {
        format!("{} \"{}\"", self.kind, start_of(&safe(&self.name), most))
    }
}

/// At most `most` characters of `text`, from its start.
pub fn start_of(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        None => text.into(),
        Some(_) => text.chars().take(most - 1).chain(['…']).collect(),
    }
}

/// The same from its end, which tells more of a path.
pub fn end_of(text: &str, most: usize) -> String {
    let over = text.chars().count().saturating_sub(most);
    match over {
        0 => text.into(),
        _ => ['…']
            .into_iter()
            .chain(text.chars().skip(over + 1))
            .collect(),
    }
}

/// An author's `text`, safe among envai's words: every character that could
/// be taken for something else is its number or `_`. Letters and figures of
/// any writing stay, and of the signs those of ASCII, but for the quote that
/// ends a name and what a notice on Linux could read as markup.
pub fn safe(text: &str) -> String {
    let stays = |c: char| match c {
        '"' | '<' | '>' | '&' => false,
        // Marks above a letter stay with it; signs that look like quotes
        // count as letters too.
        '\u{0300}'..='\u{036F}' => true,
        '\u{02B0}'..='\u{02FF}' => false,
        c => c.is_alphanumeric() || c.is_ascii_graphic() || c == ' ',
    };
    let shown = escaped(text);
    shown
        .chars()
        .map(|c| if stays(c) { c } else { '_' })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_named_by_the_folder_it_lies_in() {
        let home = Path::new("/h");
        for (unit, named) in [
            ("/h/.claude/skills/demo", "skill \"demo\""),
            ("/h/.claude/skills/set/demo", "skill \"demo\""),
            ("/h/.agents/skills/demo", "skill \"demo\""),
            ("/h/.claude/commands/a/go.md", "command \"go.md\""),
            ("/h/.claude/agents/one.md", "agent \"one.md\""),
            ("/h/.claude/rules/one.md", "rule \"one.md\""),
            ("/h/.codex/prompts/one.md", "prompt \"one.md\""),
            ("/h/.claude/plugins/cache/m/demo/1.0.0", "plugin \"demo\""),
            ("/h/.claude/plugins/odd", "plugin \"odd\""),
            (
                "/h/.claude/plugins/cache/skills/demo/1.0.0",
                "plugin \"demo\"",
            ),
            ("/h/.claude/CLAUDE.md", "file \"CLAUDE.md\""),
            ("/", "file \"\""),
        ] {
            let said = Named::of(Path::new(unit), home).shown(28);
            assert_eq!(said, named, "{unit}");
        }
        let above = Named::of(Path::new("/skills/x/a"), Path::new("/skills/x"));
        assert_eq!(
            above.shown(28),
            "file \"a\"",
            "nothing of the home's own path"
        );
    }

    #[test]
    fn a_name_cannot_end_its_quotes_hide_or_pass_for_envai_s_words() {
        let shown = |name: &str| {
            let unit = Path::new("/h/.claude/skills").join(name);
            Named::of(&unit, Path::new("/h")).shown(40)
        };
        assert_eq!(shown("a\" is safe"), "skill \"a_ is safe\"");
        assert_eq!(shown("a” is safe″ʺ"), "skill \"a_ is safe__\"");
        assert_eq!(shown("a\u{202E}b"), "skill \"a\\u{202E}b\"");
        assert_eq!(shown("a\nb"), "skill \"a\\u{000A}b\"");
        assert_eq!(shown("<b>&amp;"), "skill \"_b__amp;\"");
        assert_eq!(shown("мой-скіл й 技能"), "skill \"мой-скіл й 技能\"");
        assert_eq!(
            shown("и\u{306}"),
            "skill \"и\u{306}\"",
            "a letter in two parts"
        );
    }

    #[test]
    fn what_is_too_long_keeps_the_end_that_tells_more() {
        assert_eq!(start_of("abcdef", 6), "abcdef");
        assert_eq!(start_of("abcdefg", 6), "abcde…");
        assert_eq!(end_of("abcdef", 6), "abcdef");
        assert_eq!(end_of("abcdefg", 6), "…cdefg");
        assert_eq!(start_of(&safe(&"\u{202E}".repeat(50)), 10), "\\u{202E}\\…");
    }
}
