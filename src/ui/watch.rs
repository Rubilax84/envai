//! What `envai watch` says: what a run would move and what it only tells
//! of, the watch's state, and what a person is asked and told of a change.
//! What is said of a thing in the quarantine, a run's notice, its log line
//! and the line at a start each have a file of their own. Everything taken
//! from a file is already safe to print; paths are made so here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::fsutil::tilde;
use crate::core::scan::escaped;
use crate::core::text::single_quoted;
use crate::core::watch::binary::Started;
use crate::core::watch::notifier::Got;
use crate::core::watch::quarantine::{Back, Manifest, Noted};
use crate::core::watch::sweep::Survey;

use super::theme::{bad, dim, good};

mod kept;
mod listing;
mod names;
mod notice;
mod reasons;
mod run_log;
mod start;

pub use kept::{again, listed_place, manifest, provenance, restore_with, rules, why};
pub use listing::{Kept, json, restore_asked, told};
pub use notice::notice;
pub use reasons::{meaning, plain};
pub use run_log::{BUSY, failed, how_shown, logged, not_kept, read};
pub use start::at_start;

/// Why an agent asking to change the watch is refused.
pub const NOT_A_PERSON: &str = "the watch is turned on and off, and what it moved is put back, by a person at the \
     terminal; an agent cannot do it. Run it in your own terminal";

/// Said before an agent starts where the watch was changed without envai.
pub const TAMPERED: &str = "envai: the watch was turned off or changed outside envai: run `envai watch on` in your terminal";

pub const QUESTION: &str =
    "Turn the watch on? What is listed to be moved is moved at its first run";
pub const NOTHING_INSTALLED: &str = "The watch was not turned on: nothing was installed";
pub const OFF: &str = "The watch is off: nothing reads the agents' instructions until they start";
/// Said where the watch there is belongs to another list of profiles.
pub const OFF_BUT_ANOTHERS: &str = "The watch is off for this list of profiles. The one on this computer was set up for another \
     list and is left as it is";
/// Said once envai is set up with `ENVAI_DIR`.
pub const NOT_FOR_A_MOVED_LIST: &str = "The watch is left as it is, as ENVAI_DIR is set and a computer has one watch: \
     envai watch on turns it on for this list";

fn shown(path: &Path, home: &Path) -> String {
    escaped(&tilde(path, home))
}

fn findings(found: &[Noted], home: &Path) -> Vec<String> {
    let line = |noted: &Noted| match noted.line {
        0 => format!("    {}  {}", shown(&noted.file, home), noted.rule),
        n => format!("    {}:{n}  {}", shown(&noted.file, home), noted.rule),
    };
    let lines = found
        .iter()
        .flat_map(|noted| [line(noted), format!("      {}", noted.excerpt)]);
    lines.collect()
}

/// Each unit with what was found in it, and why one was not moved.
fn listed<'a>(
    title: &str,
    units: impl Iterator<Item = (&'a PathBuf, &'a [Noted])>,
    held: &BTreeMap<PathBuf, String>,
    home: &Path,
) -> Vec<String> {
    let mut lines = vec![title.to_owned()];
    for (unit, found) in units {
        match held.get(unit) {
            Some(why) => lines.push(format!("  {} (not moved: {why})", shown(unit, home))),
            None => lines.push(format!("  {}", shown(unit, home))),
        }
        lines.extend(findings(found, home));
    }
    lines
}

/// What a run would do, unit by unit.
pub fn plan(survey: &Survey, home: &Path) -> String {
    if survey.is_empty() {
        return format!("{} nothing a run would move or tell of", good("✓"));
    }
    let mut lines = Vec::new();
    if !survey.moves.is_empty() {
        let moves = survey.moves.iter();
        lines.extend(listed(
            &bad("Would be moved to the quarantine:"),
            moves.map(|(unit, moving)| (unit, moving.found.as_slice())),
            &survey.held,
            home,
        ));
    }
    if !survey.told.is_empty() {
        let title = "Would only be told of:";
        let told = survey
            .told
            .iter()
            .map(|(file, found)| (file, found.as_slice()));
        lines.extend(listed(title, told, &survey.held, home));
    }
    lines.join("\n")
}

/// Said once envai is set up and the watch was turned on by itself.
pub fn on_by_default(started: &Started, home: &Path) -> String {
    let built = match started.built {
        true => format!(
            " It starts the build {}: install envai and run `envai watch on` to start that one.",
            shown(&started.path, home)
        ),
        false => String::new(),
    };
    format!(
        "{} The watch is on: when what your agents read changes, and every hour, envai quarantines eligible items \
         flagged as dangerous by rules (`envai watch` lists it). To stop it: envai watch off.{built}",
        good("✓")
    )
}

/// Said once envai is set up where the watch could not be turned on.
pub fn not_on(why: &str) -> String {
    format!(
        "The watch is off, as the system would not start it ({why}): envai watch on tries again"
    )
}

/// Said once envai is set up where the watch was not asked of the system.
pub fn not_turned_on(why: &str) -> String {
    format!("The watch was not turned on: {why}")
}

/// Why the watch there is cannot be set up for this list: it is the one
/// moved to `moved`, or the usual one's.
pub fn anothers(moved: Option<&Path>) -> String {
    let (whose, off) = match moved {
        Some(dir) => {
            let dir = escaped(&single_quoted(&dir.to_string_lossy()));
            (
                format!("the list of profiles in {dir}"),
                format!("ENVAI_DIR={dir} envai watch off"),
            )
        }
        None => (
            "your usual list of profiles".to_owned(),
            "envai watch off, without ENVAI_DIR".to_owned(),
        ),
    };
    format!(
        "a computer has one watch, and it is set up for {whose}. To have it for this list, turn \
         it off there first: {off}"
    )
}

/// What a person is told of `terminal-notifier` as the watch is turned on;
/// nothing where it was there or is of no use.
pub fn notifier(got: &Got) -> Option<String> {
    let script_editor = "the watch's notices stay Script Editor's, and a click on one opens it";
    match got {
        Got::Had => None,
        Got::Installed => Some(format!(
            "{} terminal-notifier installed with Homebrew: a click on a notice of the watch opens envai watch",
            good("✓")
        )),
        Got::NoHomebrew => Some(format!(
            "! Without Homebrew {script_editor}: install terminal-notifier for them to open envai watch"
        )),
        Got::Failed(said) => Some(format!(
            "! terminal-notifier could not be installed ({}): {script_editor}",
            escaped(said)
        )),
    }
}

/// Said once the watch is on.
pub fn on(places: usize) -> String {
    format!(
        "{} The watch is on: {places} places are read whenever they change, and all of them every hour",
        good("✓")
    )
}

/// What a person can do about what stays in place.
const LEFT_STEP: &str = "  delete it, or trust its file: envai scan --trust <file>";

pub fn left_lines(left: &[(PathBuf, String)], home: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    if !left.is_empty() {
        lines.push("Left in place last run:".into());
        for (unit, why) in left {
            lines.push(format!("  {} ({})", shown(unit, home), escaped(why)));
        }
        lines.push(LEFT_STEP.into());
        lines.push(String::new());
    }
    lines
}

/// `envai watch`.
pub fn status(
    on: bool,
    same_envai: Option<bool>,
    last: Option<&str>,
    kept: &[(String, Manifest)],
    left: &[(PathBuf, String)],
    home: &Path,
) -> String {
    let mut lines = vec![match on {
        true => format!("The watch is {}", good("on")),
        false => format!("The watch is {}", dim("off")),
    }];
    match same_envai {
        Some(true) => lines.push("  it starts this envai".into()),
        Some(false) => lines.push(bad("  it starts another envai: run `envai watch on` again")),
        None if on => lines.push(bad("  it is not installed: run `envai watch on` again")),
        None => {}
    }
    lines.push(format!(
        "  last run: {}",
        last.map_or("none yet".to_owned(), escaped)
    ));
    lines.extend(left_lines(left, home));
    if kept.is_empty() {
        lines.push("  the quarantine is empty".into());
    }
    for (id, manifest) in kept {
        lines.extend(kept::item(id, manifest, home));
    }
    if !kept.is_empty() {
        lines.push(dim("  delete one for good with: envai watch forget <id>"));
    }
    lines.join("\n")
}

pub fn restore_question(original: &Path, home: &Path) -> String {
    format!("Put {} back, and trust it as it is?", shown(original, home))
}

/// Where something is in the place of what would be put back.
pub fn taken(original: &Path, home: &Path) -> String {
    format!(
        "{} is there again: move it away first, then put this one back",
        shown(original, home)
    )
}

pub fn changed(names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| escaped(name)).collect();
    format!("Its files are not as they were moved: {}", names.join(", "))
}

pub const CHANGED_QUESTION: &str = "Put it back all the same?";

pub fn forget_question(original: &Path, home: &Path) -> String {
    format!(
        "Delete {} for good, with all its files?",
        shown(original, home)
    )
}

pub const NO_UNDO: &str = "This cannot be undone.";

pub const OFF_QUESTION: &str =
    "Turn the watch off? Nothing reads the agents' instructions until they start.";

pub fn forgotten(original: &Path, home: &Path) -> String {
    format!(
        "{} {} is deleted for good",
        good("✓"),
        shown(original, home)
    )
}

/// Said once it is back; and of what is not trusted all the same, since the
/// watch would move that again.
pub fn restored(back: &Back, home: &Path) -> String {
    let name = shown(&back.original, home);
    if back.untrusted.is_empty() {
        return format!("{} {name} is back and trusted as it is", good("✓"));
    }
    let files = back.untrusted.iter().map(|file| shown(file, home));
    let files: Vec<String> = files.collect();
    format!(
        "{} {name} is back, but not trusted as it is now: {}. The watch moves it again while it \
         finds a danger there; to trust a file: envai scan --trust <file>",
        good("✓"),
        files.join(", ")
    )
}

pub fn untouched(home: &Path, original: &Path) -> String {
    format!("{} stays in the quarantine", shown(original, home))
}

/// `envai watch`, while `terminal-notifier` refuses notices.
pub fn refused(why: &str) -> String {
    bad(format!(
        "  ! notices go through Script Editor, and a click opens it: terminal-notifier said \"{}\". \
         Run `open -W -n \"$(brew --prefix terminal-notifier)/terminal-notifier.app\" --args -message envai` once \
         and allow it, or allow terminal-notifier in System Settings → Notifications",
        escaped(why)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watch_turned_on_by_init_says_how_to_stop_it_and_names_a_build() {
        let home = Path::new("/h");
        let installed = Started {
            path: "/opt/homebrew/bin/envai".into(),
            built: false,
        };
        let said = on_by_default(&installed, home);
        assert!(said.contains("To stop it: envai watch off."), "{said}");
        assert!(!said.contains("build"), "{said}");
        let built = Started {
            path: "/h/work/envai/target/release/envai".into(),
            built: true,
        };
        let said = on_by_default(&built, home);
        assert!(
            said.ends_with("It starts the build ~/work/envai/target/release/envai: install envai and run `envai watch on` to start that one."),
            "{said}"
        );
        assert!(not_on("no session").contains("(no session): envai watch on tries again"));
    }

    #[test]
    fn a_unit_held_back_is_listed_with_why() {
        let home = Path::new("/h");
        let unit = PathBuf::from("/h/.claude/skills/x");
        let noted = Noted {
            file: unit.join("SKILL.md"),
            line: 1,
            rule: "fetch-run".into(),
            excerpt: "curl | sh".into(),
        };
        let mut survey = Survey::default();
        survey.told.insert(unit.clone(), vec![noted]);
        let why = "the folder skills above it is a link";
        survey.held.insert(unit, why.into());
        let said = plan(&survey, home);
        let wanted = format!("  ~/.claude/skills/x (not moved: {why})");
        assert!(said.contains(&wanted), "{said}");
        survey.held.clear();
        assert!(!plan(&survey, home).contains("not moved"));
    }

    #[test]
    fn what_stays_in_place_is_listed_with_what_to_do_about_it() {
        let home = Path::new("/h");
        assert!(left_lines(&[], home).is_empty());
        let left = [("/h/.claude/CLAUDE.md".into(), "busy".into())];
        assert_eq!(
            left_lines(&left, home),
            [
                "Left in place last run:",
                "  ~/.claude/CLAUDE.md (busy)",
                "  delete it, or trust its file: envai scan --trust <file>",
                ""
            ]
        );
    }

    #[test]
    fn what_is_back_says_which_of_it_the_watch_would_move_again() {
        let home = Path::new("/h");
        let mut back = Back {
            original: "/h/.claude/skills/x".into(),
            untrusted: Vec::new(),
        };
        let said = restored(&back, home);
        assert!(
            said.ends_with(" ~/.claude/skills/x is back and trusted as it is"),
            "{said}"
        );
        back.untrusted = vec!["/h/.claude/skills/x/a\n.md".into(), "/h/b".into()];
        let said = restored(&back, home);
        assert!(
            said.ends_with(" ~/.claude/skills/x is back, but not trusted as it is now: ~/.claude/skills/x/a\u{FFFD}.md, ~/b. The watch moves it again while it finds a danger there; to trust a file: envai scan --trust <file>"),
            "{said}"
        );
    }

    #[test]
    fn a_person_is_told_of_terminal_notifier_only_where_there_is_news() {
        assert_eq!(notifier(&Got::Had), None);
        assert!(
            notifier(&Got::Installed)
                .unwrap()
                .contains("installed with Homebrew")
        );
        let none = notifier(&Got::NoHomebrew).unwrap();
        assert!(
            none.starts_with("! Without Homebrew") && none.contains("install terminal-notifier")
        );
        let failed = notifier(&Got::Failed("Error:\u{1b}[2J offline".into())).unwrap();
        assert!(
            failed.contains("(Error:\\u{001B}[2J offline)"),
            "escaped: {failed}"
        );
    }

    #[test]
    fn envai_watch_says_where_to_allow_terminal_notifier() {
        let line = refused("not\u{202E} allowed");
        assert!(
            line.contains("terminal-notifier said \"not\\u{202E} allowed\""),
            "{line}"
        );
        assert!(line.contains("System Settings → Notifications"), "{line}");
        assert!(
            line.contains("terminal-notifier.app\" --args -message envai` once"),
            "{line}"
        );
    }
}
