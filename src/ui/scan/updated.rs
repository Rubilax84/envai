//! What a person is told of an update of a plugin before they trust it again.

use std::path::{Path, PathBuf};

use crate::core::fsutil::tilde;
use crate::core::scan::{Update, escaped};
use crate::ui::theme::accent;

/// How many of the changed files that no agent takes up by itself are named.
const NAMED: usize = 8;
/// The files an agent takes up by their name alone.
const READ: [&str; 9] = [
    "SKILL.md",
    "CLAUDE.md",
    "AGENTS.md",
    "GEMINI.md",
    "hooks.json",
    "plugin.json",
    "mcp_config.json",
    ".mcp.json",
    ".lsp.json",
];
/// The folders whose files it takes up, or is sent to from there.
const FOLDERS: [&str; 7] = [
    ".claude-plugin",
    "agents",
    "commands",
    "hooks",
    "output-styles",
    "rules",
    "skills",
];

/// What is new in the version of a plugin at `root` since another was
/// trusted. The files that are as they were are only counted.
pub fn updated(root: &Path, update: &Update, home: &Path) -> String {
    let since = escaped(&update.since);
    let same = match update.same.len() {
        1 => "1 trusted file is as it was".into(),
        files => format!("{files} trusted files are as they were"),
    };
    let place = accent(escaped(&tilde(root, home)));
    let mut lines = vec![format!("{place}: {same} in {since}")];
    for (file, by) in &update.used {
        let by: Vec<String> = by.iter().map(|it| escaped(it)).collect();
        let (file, by) = (inside(root, file), by.join(", "));
        lines.push(format!("  {} {file} is now used by {by}", accent("!")));
    }
    if !update.changed.is_empty() {
        lines.push(format!(
            "  {} changed, new or gone, and may tell an agent to use them: {}",
            accent("!"),
            changed(root, update)
        ));
    }
    if update.is_unsure {
        lines.push(format!("  {} not all of it could be compared", accent("!")));
    }
    lines.join("\n")
}

/// The changed files: each an agent takes up by itself, first and however
/// many, so that no others can push one out of sight; a few of the rest.
fn changed(root: &Path, update: &Update) -> String {
    let (read, rest): (Vec<&PathBuf>, Vec<&PathBuf>) =
        update.changed.iter().partition(|file| is_read(root, file));
    let named = read.iter().chain(rest.iter().take(NAMED));
    let named: Vec<String> = named.map(|file| inside(root, file)).collect();
    let more = match rest.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    named.join(", ") + &more
}

fn is_read(root: &Path, file: &Path) -> bool {
    let file = file.strip_prefix(root).unwrap_or(file);
    let is_one = |of: &[&str], name: &std::ffi::OsStr| of.iter().any(|it| name == *it);
    file.file_name().is_some_and(|name| is_one(&READ, name))
        || file.iter().any(|folder| is_one(&FOLDERS, folder))
}

/// The files a yes trusts again that nothing more is shown of: what was
/// found in them was shown when they were trusted before.
pub fn covered<'a>(files: impl IntoIterator<Item = &'a PathBuf>, home: &Path) -> String {
    let files = files.into_iter().map(|file| escaped(&tilde(file, home)));
    let files: Vec<String> = files.collect();
    format!("Trusted before, and again with a yes: {}", files.join(", "))
}

fn inside(root: &Path, file: &Path) -> String {
    escaped(&file.strip_prefix(root).unwrap_or(file).to_string_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(changed: impl IntoIterator<Item = String>) -> String {
        let update = Update {
            since: "1.0.0".into(),
            changed: changed
                .into_iter()
                .map(|it| Path::new("/p").join(it))
                .collect(),
            ..Update::default()
        };
        updated(Path::new("/p"), &update, Path::new("/h"))
    }

    fn notes(count: usize) -> impl Iterator<Item = String> {
        (1..=count).map(|n| format!("CHANGES-{n:02}.md"))
    }

    #[test]
    fn what_an_agent_takes_up_is_named_before_and_beside_any_number_of_others() {
        let read = [
            "SKILL.md",
            "a/hooks.json",
            "commands/z.md",
            "skills/x/deep/note.txt",
            ".claude-plugin/marketplace.json",
        ];
        for file in read {
            let said = told(notes(9).chain([file.to_owned()]));
            let list = said.split_once("use them: ").unwrap().1;
            assert!(
                list.starts_with(&format!("{file}, CHANGES-01.md")),
                "{said}"
            );
            assert!(list.ends_with("CHANGES-08.md and 1 more"), "{said}");
        }
        let many = told((0..40).map(|n| format!("commands/{n}.md")));
        assert_eq!(many.matches("commands/").count(), 40, "{many}");
    }

    #[test]
    fn a_few_others_are_all_named_and_more_are_counted() {
        assert!(told(notes(8)).ends_with("CHANGES-08.md"));
        assert!(told(notes(10)).ends_with("CHANGES-08.md and 2 more"));
        assert!(!told([]).contains("use them"));
    }

    #[test]
    fn the_files_a_yes_covers_unseen_are_named_safe_to_print() {
        let files = [
            PathBuf::from("/h/p/run.sh"),
            PathBuf::from("/h/p/\u{1b}[2J"),
        ];
        let said = covered(&files, Path::new("/h"));
        assert!(
            said.contains("~/p/run.sh, ~/p/") && !said.contains('\u{1b}'),
            "{said}"
        );
    }
}
