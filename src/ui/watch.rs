//! What `envai watch` says: what a run would move and what it only tells
//! of, the watch's state, what is in the quarantine, and the one notice and
//! log line of a run. Everything taken from a file is already safe to
//! print; paths are made so here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::core::fsutil::tilde;
use crate::core::scan::escaped;
use crate::core::watch::binary::Started;
use crate::core::watch::quarantine::{Manifest, Noted};
use crate::core::watch::sweep::{Done, Survey};

use super::theme::{bad, dim, good};

/// Why an agent asking to change the watch is refused.
pub const NOT_A_PERSON: &str = "the watch is turned on and off, and what it moved is put back, by a person at the \
     terminal; an agent cannot do it. Run it in your own terminal";

/// Said before an agent starts where the watch was changed without envai.
pub const TAMPERED: &str = "envai: the watch was turned off or changed outside envai: run `envai watch on` in your terminal";

pub const QUESTION: &str =
    "Turn the watch on? What is listed to be moved is moved at its first run";
pub const NOTHING_INSTALLED: &str = "The watch was not turned on: nothing was installed";
pub const OFF: &str = "The watch is off: nothing reads the agents' instructions until they start";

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

/// Said once the watch is on.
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

pub fn on(places: usize) -> String {
    format!(
        "{} The watch is on: {places} places are read whenever they change, and all of them every hour",
        good("✓")
    )
}

pub fn left_lines(left: &[(PathBuf, String)], home: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    if !left.is_empty() {
        lines.push("Left in place last run:".into());
        for (unit, why) in left {
            lines.push(format!("  {} ({})", shown(unit, home), escaped(why)));
        }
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
        let found = manifest
            .findings
            .first()
            .map_or("", |noted| noted.rule.as_str());
        lines.push(format!(
            "  {id}  {}  {found}",
            shown(&manifest.original, home)
        ));
    }
    if !kept.is_empty() {
        lines.push(dim(
            "  put one back with: envai watch restore <id>, or delete it with: envai watch forget <id>",
        ));
    }
    lines.join("\n")
}

/// What was found in what was moved.
pub fn manifest(manifest: &Manifest, home: &Path) -> String {
    let mut lines = vec![format!(
        "{} was moved at {} for:",
        shown(&manifest.original, home),
        escaped(&manifest.moved_at())
    )];
    lines.extend(findings(&manifest.findings, home));
    lines.join("\n")
}

pub fn restore_question(original: &Path, home: &Path) -> String {
    format!("Put {} back, and trust it as it is?", shown(original, home))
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

pub fn restored(original: &Path, home: &Path) -> String {
    format!(
        "{} {} is back and trusted as it is",
        good("✓"),
        shown(original, home)
    )
}

pub fn untouched(home: &Path, original: &Path) -> String {
    format!("{} stays in the quarantine", shown(original, home))
}

/// The one notice of a run; none where it found nothing.
pub fn notice(survey: &Survey, done: &Done, home: &Path) -> Option<String> {
    let mut parts = Vec::new();
    if let Some((_, first)) = done.moved.first() {
        let more = done.moved.len() - 1;
        let name = shown(first, home);
        parts.push(match more {
            0 => format!("moved {name} to the quarantine"),
            _ => format!("moved {name} and {more} more to the quarantine"),
        });
    }
    let told = survey.told.len() + done.failed.len();
    if told > 0 {
        parts.push(format!("{told} dangerous files left in place"));
        if let Some(why) = survey.held.values().next() {
            parts.push(why.clone());
        }
    }
    match parts.is_empty() {
        true => None,
        false => Some(format!("{}: envai watch", parts.join("; "))),
    }
}

/// The log's line for a run.
pub fn logged(survey: &Survey, done: &Done, home: &Path) -> String {
    let mut line = format!(
        "moved {}, told of {}, could not move {}, cautions {}",
        done.moved.len(),
        survey.told.len(),
        done.failed.len(),
        survey.cautions
    );
    for (id, unit) in &done.moved {
        line.push_str(&format!("; {id} {}", shown(unit, home)));
    }
    for (unit, why) in &done.failed {
        line.push_str(&format!("; not moved {}: {why}", shown(unit, home)));
    }
    for (unit, why) in &survey.held {
        line.push_str(&format!("; left {}: {why}", shown(unit, home)));
    }
    if let Some(why) = super::scan::rules_only(survey.unjudged) {
        line.push_str(&format!("; {why}"));
    }
    line
}

pub const BUSY: &str = "another run was going: this one left";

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
    fn a_time_a_note_holds_is_shown_on_the_clock_or_escaped() {
        let manifest = Manifest {
            original: "/h/.claude/skills/x".into(),
            time: "soon\u{1b}[2J".into(),
            files: BTreeMap::new(),
            findings: Vec::new(),
        };
        let said = super::manifest(&manifest, Path::new("/h"));
        assert_eq!(
            said,
            "~/.claude/skills/x was moved at soon\\u{001B}[2J for:"
        );
    }

    #[test]
    fn a_unit_held_back_is_listed_and_logged_with_why() {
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
        survey
            .held
            .insert(unit, "the folder skills above it is a link".into());
        let plan = plan(&survey, home);
        assert!(
            plan.contains("  ~/.claude/skills/x (not moved: the folder skills above it is a link)"),
            "{plan}"
        );
        let line = logged(&survey, &Done::default(), home);
        assert!(
            line.ends_with("; left ~/.claude/skills/x: the folder skills above it is a link"),
            "{line}"
        );
        survey.held.clear();
        assert!(!plan_of(&survey).contains("not moved"));
    }

    #[test]
    fn a_run_whose_files_the_judge_did_not_all_see_logs_so() {
        let home = Path::new("/h");
        let mut survey = Survey::default();
        let line = logged(&survey, &Done::default(), home);
        assert!(!line.contains("rules only"), "{line}");
        survey.unjudged = 5;
        let line = logged(&survey, &Done::default(), home);
        assert!(
            line.ends_with("; checked by rules only: 5 files the judge did not see"),
            "{line}"
        );
    }

    fn plan_of(survey: &Survey) -> String {
        plan(survey, Path::new("/h"))
    }
}
