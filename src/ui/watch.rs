//! What `envai watch` says: what a run would move and what it only tells
//! of, the watch's state, what is in the quarantine, and the one notice and
//! log line of a run. Everything taken from a file is already safe to
//! print; paths are made so here.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::core::fsutil::tilde;
use crate::core::scan::escaped;
use crate::core::text::single_quoted;
use crate::core::watch::binary::Started;
use crate::core::watch::notifier::Got;
use crate::core::watch::notify::Shown;
use crate::core::watch::quarantine::{Manifest, Noted};
use crate::core::watch::sweep::{Done, Survey};

use super::ago;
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
        let mut line = format!(
            "  {id}  {}  {}",
            shown(&manifest.original, home),
            escaped(&rules(manifest))
        );
        if let Some(from) = provenance(manifest, home) {
            line.push_str(&format!("  ({from})"));
        }
        lines.push(line);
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
    lines.extend(provenance(manifest, home).map(|from| format!("It was {from}")));
    lines.join("\n")
}

/// The rules that moved it, each once, in the order found.
pub fn rules(manifest: &Manifest) -> String {
    let mut rules: Vec<&str> = Vec::new();
    for noted in &manifest.findings {
        if !rules.contains(&noted.rule.as_str()) {
            rules.push(&noted.rule);
        }
    }
    rules.join(", ")
}

/// The profile it was read in and the envai that moved it, as far as its
/// note tells: none of an older envai's note.
pub fn provenance(manifest: &Manifest, home: &Path) -> Option<String> {
    let profile = manifest.profile.as_deref().map(|it| shown(it, home));
    let envai = manifest.envai.as_deref().map(escaped);
    match (profile, envai) {
        (Some(profile), Some(envai)) => Some(format!("read in {profile} by envai {envai}")),
        (Some(profile), None) => Some(format!("read in {profile}")),
        (None, Some(envai)) => Some(format!("moved by envai {envai}")),
        (None, None) => None,
    }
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

/// The one notice of a run; none where it found nothing `new` (a unit left
/// in place is told of once, until what is found in it changes).
pub fn notice(
    survey: &Survey,
    done: &Done,
    home: &Path,
    new: impl Fn(&Path) -> bool,
) -> Option<String> {
    let mut parts = Vec::new();
    if let Some((_, first)) = done.moved.first() {
        let more = done.moved.len() - 1;
        let name = shown(first, home);
        parts.push(match more {
            0 => format!("moved {name} to the quarantine"),
            _ => format!("moved {name} and {more} more to the quarantine"),
        });
    }
    let held = survey.told.keys().map(|unit| (unit, survey.held.get(unit)));
    let failed = done.failed.iter().map(|(unit, why)| (unit, Some(why)));
    let mut left = held.chain(failed).filter(|(unit, _)| new(unit));
    if let Some((first, why)) = left.next() {
        let name = shown(first, home);
        parts.push(match left.count() {
            0 => format!("left {name} in place, dangerous"),
            more => format!("left {name} and {more} more in place, dangerous"),
        });
        parts.extend(why.cloned());
    }
    match parts.is_empty() {
        true => None,
        false => Some(format!("{}: envai watch", parts.join("; "))),
    }
}

/// The log's line for a run that took `took`: shown as the last run, by
/// `envai watch` and the dashboard, after the time it was written at.
pub fn logged(survey: &Survey, done: &Done, home: &Path, took: Duration) -> String {
    let mut line = format!(
        "moved {}, told of {}, could not move {}, cautions {}, took {}",
        done.moved.len(),
        survey.told.len(),
        done.failed.len(),
        survey.cautions,
        ago::took(took)
    );
    for (id, unit) in &done.moved {
        line.push_str(&format!("; {id} {}", shown(unit, home)));
    }
    for (unit, why) in &done.failed {
        line.push_str(&format!("; not moved {}: {why}", shown(unit, home)));
    }
    for unit in &done.harmless {
        line.push_str(&format!(
            "; {} changed meanwhile, no danger in it now",
            shown(unit, home)
        ));
    }
    for (unit, why) in &survey.held {
        line.push_str(&format!("; left {}: {why}", shown(unit, home)));
    }
    if let Some(why) = super::scan::rules_only(survey.unjudged) {
        line.push_str(&format!("; {why}"));
    }
    line
}

/// What the log says of how a run's notice went; nothing where
/// `terminal-notifier`, or the system's command where it is not there,
/// showed it.
pub fn how_shown(shown: &Shown) -> Option<String> {
    let refused = shown.refused.as_deref().map(escaped);
    match (shown.shown, refused) {
        (true, None) => None,
        (true, Some(why)) => Some(format!(
            "the notice went through Script Editor, as terminal-notifier failed: {why}"
        )),
        (false, None) => Some("no notice could be shown".into()),
        (false, Some(why)) => Some(format!(
            "no notice could be shown; terminal-notifier failed: {why}"
        )),
    }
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

pub const BUSY: &str = "another run was going: this one left";

/// The log's line for a run that ended before it moved anything.
pub fn failed(why: &anyhow::Error) -> String {
    format!("failed, nothing was moved: {why:#}")
}

/// What the log says after a run's own words when it could not write down
/// what the next run and `envai watch` go by.
pub fn not_kept(why: &anyhow::Error) -> String {
    format!("could not keep what it found: {why:#}")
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
    fn a_time_a_note_holds_is_shown_on_the_clock_or_escaped() {
        let manifest = Manifest {
            original: "/h/.claude/skills/x".into(),
            time: "soon\u{1b}[2J".into(),
            files: BTreeMap::new(),
            findings: Vec::new(),
            profile: None,
            envai: None,
        };
        let said = super::manifest(&manifest, Path::new("/h"));
        assert_eq!(
            said,
            "~/.claude/skills/x was moved at soon\\u{001B}[2J for:"
        );
    }

    #[test]
    fn what_was_moved_says_whose_profile_it_was_read_in_by_which_envai_and_why() {
        let home = Path::new("/h");
        let noted = |rule: &str| Noted {
            file: "/h/.claude/skills/x/SKILL.md".into(),
            line: 1,
            rule: rule.into(),
            excerpt: "curl | sh".into(),
        };
        let mut manifest = Manifest {
            original: "/h/.claude/skills/x".into(),
            time: "soon".into(),
            files: BTreeMap::new(),
            findings: vec![
                noted("fetch-run"),
                noted("exfiltration"),
                noted("fetch-run"),
            ],
            profile: Some("/h/.claude".into()),
            envai: Some("1.2.3".into()),
        };
        assert_eq!(rules(&manifest), "fetch-run, exfiltration");
        let said = super::manifest(&manifest, home);
        assert!(
            said.ends_with("\nIt was read in ~/.claude by envai 1.2.3"),
            "{said}"
        );
        let kept = [("id-1".to_owned(), manifest.clone())];
        let listed = status(true, Some(true), None, &kept, &[], home);
        assert!(
            listed.contains("  id-1  ~/.claude/skills/x  fetch-run, exfiltration  (read in ~/.claude by envai 1.2.3)"),
            "{listed}"
        );
        manifest.envai = None;
        assert_eq!(
            provenance(&manifest, home).as_deref(),
            Some("read in ~/.claude")
        );
        manifest.profile = None;
        manifest.envai = Some("1.2.3".into());
        assert_eq!(
            provenance(&manifest, home).as_deref(),
            Some("moved by envai 1.2.3")
        );
        manifest.envai = None;
        assert_eq!(provenance(&manifest, home), None, "an older envai's note");
        assert!(!super::manifest(&manifest, home).contains("It was"));
        let kept = [("id-1".to_owned(), manifest)];
        let listed = status(true, Some(true), None, &kept, &[], home);
        assert!(
            listed.contains("  id-1  ~/.claude/skills/x  fetch-run, exfiltration\n"),
            "{listed}"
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
        let line = logged(&survey, &Done::default(), home, Duration::ZERO);
        assert!(
            line.ends_with("; left ~/.claude/skills/x: the folder skills above it is a link"),
            "{line}"
        );
        survey.held.clear();
        assert!(!plan_of(&survey).contains("not moved"));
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
    fn a_notice_names_what_it_left_with_why_and_counts_the_rest() {
        let all = |_: &Path| true;
        let home = Path::new("/h");
        let unit = |name: &str| PathBuf::from(format!("/h/.claude/skills/{name}"));
        let mut survey = Survey::default();
        let done = Done::default();
        assert_eq!(notice(&survey, &done, home, all), None, "nothing found");
        survey.told.insert(unit("a"), Vec::new());
        survey
            .held
            .insert(unit("a"), "its real path lies outside".into());
        assert_eq!(
            notice(&survey, &done, home, all).unwrap(),
            "left ~/.claude/skills/a in place, dangerous; its real path lies outside: envai watch"
        );
        survey.told.insert(unit("b"), Vec::new());
        let failed = Done {
            moved: vec![("1".into(), unit("m"))],
            failed: vec![(unit("c"), "busy".into())],
            ..Done::default()
        };
        assert_eq!(
            notice(&survey, &failed, home, all).unwrap(),
            "moved ~/.claude/skills/m to the quarantine; left ~/.claude/skills/a and 2 more in place, dangerous; its real path lies outside: envai watch"
        );
        let only_failed = Done {
            moved: Vec::new(),
            failed: vec![(unit("c"), "busy".into())],
            ..Done::default()
        };
        assert_eq!(
            notice(&Survey::default(), &only_failed, home, all).unwrap(),
            "left ~/.claude/skills/c in place, dangerous; busy: envai watch"
        );
        let old = |unit: &Path| unit != Path::new("/h/.claude/skills/a");
        assert_eq!(
            notice(&survey, &failed, home, old).unwrap(),
            "moved ~/.claude/skills/m to the quarantine; left ~/.claude/skills/b and 1 more in place, dangerous: envai watch",
            "what was told of before is left out"
        );
        assert_eq!(notice(&survey, &done, home, |_| false), None, "nothing new");
        let mut without_why = Survey::default();
        without_why.told.insert(unit("d"), Vec::new());
        assert_eq!(
            notice(&without_why, &done, home, all).unwrap(),
            "left ~/.claude/skills/d in place, dangerous: envai watch"
        );
    }

    #[test]
    fn a_unit_repaired_during_the_run_is_in_the_log_and_in_no_notice() {
        let home = Path::new("/h");
        let done = Done {
            harmless: vec!["/h/.claude/skills/a".into()],
            ..Done::default()
        };
        let line = logged(&Survey::default(), &done, home, Duration::ZERO);
        assert!(line.starts_with("moved 0, told of 0, could not move 0,"));
        assert!(
            line.ends_with("; ~/.claude/skills/a changed meanwhile, no danger in it now"),
            "{line}"
        );
        assert_eq!(notice(&Survey::default(), &done, home, |_| true), None);
    }

    #[test]
    fn a_run_whose_files_the_judge_did_not_all_see_logs_so() {
        let home = Path::new("/h");
        let mut survey = Survey::default();
        let took = Duration::from_millis(2400);
        let line = logged(&survey, &Done::default(), home, took);
        assert_eq!(
            line, "moved 0, told of 0, could not move 0, cautions 0, took 2.4 s",
            "what it did and how long it took"
        );
        survey.unjudged = 5;
        let line = logged(&survey, &Done::default(), home, took);
        assert!(
            line.ends_with("; checked by rules only: 5 files the judge did not see"),
            "{line}"
        );
    }

    #[test]
    fn the_log_says_how_a_notice_went_only_where_it_went_wrong() {
        let shown = |shown, refused: Option<&str>| {
            how_shown(&Shown {
                shown,
                refused: refused.map(str::to_owned),
            })
        };
        assert_eq!(shown(true, None), None, "its own, or the system's on Linux");
        assert_eq!(
            shown(true, Some("not allowed")).as_deref(),
            Some("the notice went through Script Editor, as terminal-notifier failed: not allowed")
        );
        assert_eq!(
            shown(false, None).as_deref(),
            Some("no notice could be shown")
        );
        assert_eq!(
            shown(false, Some("not allowed")).as_deref(),
            Some("no notice could be shown; terminal-notifier failed: not allowed")
        );
        let hidden = shown(true, Some("a\u{202E}b")).unwrap();
        assert!(hidden.ends_with("a\\u{202E}b"), "{hidden}");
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

    fn plan_of(survey: &Survey) -> String {
        plan(survey, Path::new("/h"))
    }
}
