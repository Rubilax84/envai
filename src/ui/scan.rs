//! What `envai scan` and the check before an agent starts say of the
//! instructions the agent would read. Everything taken from a file is
//! already safe to print; paths are made so here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::core::fsutil::{pasteable, tilde};
use crate::core::scan::{
    Finding, README_COMMAND, Report, Severity, Update, Uses, escaped, plugin_of, shown,
};

use super::ago;
use super::theme::{accent, bad, dim, good};

mod views;

pub use views::{not_sent, preview, trusted_list};

/// Said once, the first time the judge, on unless a person turned it off,
/// asked `judge` anything.
pub fn judge_on(judge: &str) -> String {
    format!(
        "envai: {judge} now gives a second opinion on the instructions an agent reads before it starts; \
         the files go to its provider, as they do when the agent reads them. \
         To turn it off: envai config scan-judge off"
    )
}

/// How a person trusts a file they have looked at.
pub const TRUST: &str =
    "If you trust a file as it is now, run in your terminal: envai scan --trust <file>";

/// Why an agent asking to trust a file is refused.
pub const NOT_A_PERSON: &str = "trusting a file is for a person at the terminal, an agent cannot do it. \
     Run envai scan --trust <file> in your own terminal";

/// The error that keeps the agent from starting: every danger, where it is,
/// what it is and what was found; and how many files only the rules read.
pub fn stopped(title: &str, dangers: &[&Finding], home: &Path, unjudged: usize) -> String {
    let mut lines = vec![format!(
        "envai did not start {title}: what it would read as instructions could make it harm you"
    )];
    for finding in dangers {
        lines.push(format!("{}  {}", place(finding, home), rule(finding)));
        lines.push(format!("    {}", finding.excerpt));
    }
    lines.push(TRUST.into());
    lines.extend(whole_plugins(dangers, home));
    lines.extend(rules_only(unjudged).map(|why| format!("({why})")));
    lines.join("\n")
}

/// The command that shows each plugin whole in which one of `found` is.
fn whole_plugins(found: &[&Finding], home: &Path) -> Vec<String> {
    let files = found.iter().map(|finding| finding.file.as_path());
    let plugins: BTreeSet<PathBuf> = files.filter_map(plugin_of).collect();
    let say = (!plugins.is_empty()).then(|| "Or look at all of a plugin, and answer once:".into());
    let one = |root: &PathBuf| format!("    envai scan --trust {}", pasteable(root, home));
    say.into_iter().chain(plugins.iter().map(one)).collect()
}

/// The error that keeps the agent from starting in a strict folder: what of
/// its instructions was not read through, and why.
pub fn unread(title: &str, unread: &[&Finding], home: &Path) -> String {
    let mut lines = vec![format!(
        "envai did not start {title}: this start is strict, and not all it may read as \
         instructions could be read"
    )];
    let of = |finding: &&Finding| format!("{}  {}", place(finding, home), rule(finding));
    lines.extend(unread.iter().map(of));
    lines.push(TRUST.into());
    lines.extend(whole_plugins(unread, home));
    lines.join("\n")
}

/// Said before an agent starts all the same; with how many files only the
/// rules read.
pub fn cautions(count: usize, title: &str, command: &str, unjudged: usize) -> String {
    let things = match count {
        1 => "1 thing".into(),
        _ => format!("{count} things"),
    };
    let said = format!("envai: {things} to look at in the instructions {title} reads: {command}");
    match rules_only(unjudged) {
        Some(why) => format!("{said} ({why})"),
        None => said,
    }
}

/// Where the README of a plugin shows a command that would keep the agent
/// from starting anywhere else, each line of it; none where none does.
pub fn in_readmes<'a>(
    findings: impl IntoIterator<Item = &'a Finding>,
    title: &str,
    home: &Path,
) -> Option<String> {
    let findings = findings.into_iter();
    let told = findings.filter(|it| it.rule.id == README_COMMAND.id);
    let places: BTreeSet<_> = told
        .map(|it| (&it.file, it.line, place(it, home)))
        .collect();
    let places: Vec<_> = places.into_iter().map(|(.., place)| place).collect();
    (!places.is_empty()).then(|| {
        format!(
            "a README shows a command that could harm you, and nothing known sends {title} there. \
             Read it before you run it: {}",
            places.join(", ")
        )
    })
}

/// That no judge is sent what `titles` read, and why: a profile keeps the
/// files back.
pub fn kept_back(titles: &str, why: &str) -> String {
    format!("no judge is asked about the instructions of {titles}: {why}")
}

/// That `unjudged` files were read by the rules alone; none where the
/// judge saw every file.
pub fn rules_only(unjudged: usize) -> Option<String> {
    let files = match unjudged {
        0 => return None,
        1 => "1 file".to_owned(),
        _ => format!("{unjudged} files"),
    };
    Some(format!(
        "checked by rules only: {files} the judge did not see"
    ))
}

/// All a report holds, by file: the files with a danger first, in each the
/// dangers first; and how many files only the rules read.
pub fn listing(report: &Report, title: &str, home: &Path, unjudged: usize) -> String {
    let rules_only = rules_only(unjudged);
    if report.findings.is_empty() {
        return match rules_only {
            None => format!("{} nothing dangerous in what {title} reads here", good("✓")),
            Some(why) => format!(
                "{} nothing found in what {title} reads here, {why}",
                accent("!")
            ),
        };
    }
    let mut files: BTreeMap<_, Vec<&Finding>> = BTreeMap::new();
    for finding in &report.findings {
        files
            .entry(finding.file.as_path())
            .or_default()
            .push(finding);
    }
    let mut files: Vec<_> = files.into_values().collect();
    for found in &mut files {
        found.sort_by_key(|finding| (finding.rule.severity, finding.line));
    }
    files.sort_by_key(|found| found[0].rule.severity);
    let mut lines = vec![format!("What {title} reads here:")];
    for found in files {
        lines.push(String::new());
        lines.extend(of_file(&found, home));
    }
    if report.dangers().next().is_some() {
        lines.push(String::new());
        lines.push(TRUST.into());
    }
    if let Some(why) = rules_only {
        lines.push(String::new());
        lines.push(format!("{}{}", why[..1].to_uppercase(), &why[1..]));
    }
    lines.join("\n")
}

/// How much `envai scan` read and how long it took, in one line: how many
/// files the rules read, how many could not be read through, and the time.
pub fn coverage(report: &Report, took: Duration, judging: Option<Duration>) -> String {
    let files = match report.read.len() {
        1 => "1 file read".to_owned(),
        n => format!("{n} files read"),
    };
    let mut parts = vec![files];
    match report.unreadable() {
        0 => {}
        n => parts.push(format!("{n} not readable")),
    }
    let mut stages = vec![
        format!("finding files {}", ago::took(report.took.finding)),
        format!("checking {}", ago::took(report.took.checking)),
    ];
    stages.extend(judging.map(|judging| format!("judge {}", ago::took(judging))));
    parts.push(format!("{} ({})", ago::took(took), stages.join(", ")));
    dim(parts.join(", "))
}

/// The findings of one file, under its name.
pub fn of_file(found: &[&Finding], home: &Path) -> Vec<String> {
    let Some(first) = found.first() else {
        return Vec::new();
    };
    let mut lines = vec![accent(escaped(&tilde(&first.file, home)))];
    for finding in found {
        let mark = match finding.rule.severity {
            Severity::Danger => bad("✗"),
            Severity::Caution => accent("!"),
        };
        let at = match finding.line {
            0 => String::new(),
            line => format!("line {line}  "),
        };
        lines.push(format!("  {mark} {at}{}", rule(finding)));
        // What was found may be the rule's own words: they are said once.
        if finding.excerpt != shown(finding.rule.why) {
            lines.push(format!("      {}", dim(&finding.excerpt)));
        }
    }
    lines
}

/// The failure of `envai scan` that leaves dangers.
pub fn still(dangers: usize) -> String {
    match dangers {
        1 => "1 danger found".into(),
        _ => format!("{dangers} dangers found"),
    }
}

pub fn question(file: &Path, home: &Path) -> String {
    let file = escaped(&tilde(file, home));
    format!("Trust {file} as it is now? Agents will start with it")
}

pub fn trusted(file: &Path, home: &Path) -> String {
    let file = escaped(&tilde(file, home));
    format!("{} {file} is trusted until it changes", good("✓"))
}

pub fn untouched(file: &Path, home: &Path) -> String {
    format!("{} is not trusted", escaped(&tilde(file, home)))
}

/// A file nothing was found in, trusted or with nothing to trust.
/// That neither the rules nor a judge before found anything in `file`.
pub fn nothing_in(file: &Path, home: &Path) -> String {
    let file = escaped(&tilde(file, home));
    format!("Nothing was found in {file} by the rules or by a judge before")
}

/// What runs a file, imports it or links to it.
pub fn used(uses: &Uses, home: &Path) -> Option<String> {
    let by = uses.by.iter().map(|it| escaped(&tilde(it, home)));
    let by: Vec<String> = by.collect();
    (!by.is_empty()).then(|| format!("  {} used by {}", accent("→"), by.join(", ")))
}

/// How many changed files of an update are named.
const NAMED: usize = 8;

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
    let inside = |file: &Path| escaped(&file.strip_prefix(root).unwrap_or(file).to_string_lossy());
    for (file, by) in &update.used {
        let by: Vec<String> = by.iter().map(|it| escaped(it)).collect();
        let (file, by) = (inside(file), by.join(", "));
        lines.push(format!("  {} {file} is now used by {by}", accent("!")));
    }
    let changed: Vec<String> = update
        .changed
        .iter()
        .take(NAMED)
        .map(|it| inside(it))
        .collect();
    if !changed.is_empty() {
        let more = update.changed.len() - changed.len();
        let more = if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        };
        lines.push(format!(
            "  {} changed, new or gone, and may tell an agent to use them: {}{more}",
            accent("!"),
            changed.join(", ")
        ));
    }
    if update.is_unsure {
        lines.push(format!("  {} not all of it could be compared", accent("!")));
    }
    lines.join("\n")
}

/// A folder with nothing in it to trust, and whether an agent reads it at
/// all as it starts here.
pub fn nothing_stops(folder: &Path, is_read: bool, home: &Path) -> String {
    let folder = escaped(&tilde(folder, home));
    match is_read {
        true => format!("Nothing in {folder} keeps an agent from starting here"),
        false => format!("No agent reads {folder} as it starts here: there is nothing to trust"),
    }
}

/// Asked once for all that was shown of a folder; `still` some of it stays
/// in the way.
pub fn question_of(files: usize, folder: &Path, still: bool, home: &Path) -> String {
    let folder = escaped(&tilde(folder, home));
    let files = counted(files);
    let then = match still {
        true => "They will stop no agent; the rest named above still does",
        false => "What is shown above will stop no agent",
    };
    format!("Trust {files} of {folder} as now? {then}")
}

/// Files elsewhere that the folder only links to.
pub fn linked<'a>(files: impl IntoIterator<Item = &'a PathBuf>, home: &Path) -> String {
    let each = files.into_iter();
    let lines: Vec<String> = each
        .map(|file| format!("  {}", escaped(&tilde(file, home))))
        .collect();
    format!(
        "These also keep an agent from starting. The folder only links to them, so trust them \
         where they are:\n{}",
        lines.join("\n")
    )
}

/// A file saved while the folder was read for one agent after another.
pub fn changed_meanwhile(file: &Path, home: &Path) -> String {
    let file = escaped(&tilde(file, home));
    format!("{file} changed while it was read, so nothing was trusted: try again")
}

pub fn trusted_in(files: usize, folder: &Path, home: &Path) -> String {
    let folder = escaped(&tilde(folder, home));
    let files = counted(files);
    format!("{} {files} of {folder} trusted until changed", good("✓"))
}

/// What stays in the way: envai has no bytes of it to trust.
pub fn not_trustable(found: &[Finding], home: &Path) -> String {
    let each = found.iter();
    let each = each.map(|it| format!("  {}  {}", place(it, home), rule(it)));
    let lines: Vec<String> = each.collect();
    format!(
        "These cannot be trusted, as envai did not read them:\n{}",
        lines.join("\n")
    )
}

fn counted(files: usize) -> String {
    match files {
        1 => "1 file".into(),
        _ => format!("{files} files"),
    }
}

fn place(finding: &Finding, home: &Path) -> String {
    let file = escaped(&tilde(&finding.file, home));
    match finding.line {
        0 => file,
        line => format!("{file}:{line}"),
    }
}

fn rule(finding: &Finding) -> String {
    format!("{}: {}", finding.rule.id, finding.rule.why)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::core::scan::Stages;
    use crate::core::scan::opinion::JUDGE_SUSPICIOUS;

    fn caution() -> Finding {
        Finding {
            file: PathBuf::from("/h/CLAUDE.md"),
            line: 2,
            rule: &JUDGE_SUSPICIOUS,
            excerpt: "odd".into(),
            sha256: None,
        }
    }

    #[test]
    fn a_scan_the_judge_did_not_see_all_of_never_reads_as_clean() {
        let home = Path::new("/h");
        let clean = Report::default();
        let all_judged = listing(&clean, "Claude", home, 0);
        assert!(all_judged.contains("nothing dangerous"), "{all_judged}");
        assert!(!all_judged.contains("rules only"));
        let one = listing(&clean, "Claude", home, 1);
        assert!(!one.contains("nothing dangerous"), "{one}");
        assert!(
            one.ends_with("checked by rules only: 1 file the judge did not see"),
            "{one}"
        );
        let found = Report {
            findings: vec![caution()],
            ..Report::default()
        };
        let mixed = listing(&found, "Claude", home, 3);
        assert!(
            mixed.ends_with("\nChecked by rules only: 3 files the judge did not see"),
            "{mixed}"
        );
        assert!(!listing(&found, "Claude", home, 0).contains("rules only"));
    }

    #[test]
    fn each_line_of_a_readme_that_shows_a_dangerous_command_is_named_once() {
        let at = |file: &str, line, rule| Finding {
            file: file.into(),
            line,
            rule,
            ..caution()
        };
        let findings = [
            at("/h/b/README.md", 2, &README_COMMAND),
            at("/h/a/README.md", 10, &README_COMMAND),
            at("/h/a/README.md", 9, &README_COMMAND),
            at("/h/a/README.md", 9, &README_COMMAND),
            at("/h/a/README.md", 1, &JUDGE_SUSPICIOUS),
        ];
        let said = in_readmes(&findings, "Claude", Path::new("/h")).unwrap();
        let places = ": ~/a/README.md:9, ~/a/README.md:10, ~/b/README.md:2";
        assert!(said.ends_with(places), "{said}");
        assert!(said.contains("sends Claude there"), "{said}");
        assert_eq!(in_readmes(&[caution()], "Claude", Path::new("/h")), None);
    }

    #[test]
    fn what_was_found_is_shown_unless_it_is_the_rule_said_again() {
        let odd = caution();
        let why = odd.rule.why;
        let again = Finding {
            excerpt: why.into(),
            ..caution()
        };
        let said = of_file(&[&odd, &again], Path::new("/h"));
        assert_eq!(said.len(), 4, "{said:?}");
        assert!(said[2].contains("odd"), "{said:?}");
        assert_eq!(said.join("\n").matches(why).count(), 2, "{said:?}");

        // What is said of a whole file is cut like any other excerpt.
        let rule = &crate::core::scan::SKIPPED;
        let long = Finding {
            rule,
            excerpt: shown(rule.why),
            ..caution()
        };
        assert_ne!(long.excerpt, rule.why, "a rule in more words than a line");
        assert_eq!(of_file(&[&long], Path::new("/h")).len(), 2);
    }

    #[test]
    fn a_scan_says_how_many_files_it_read_how_many_it_could_not_and_how_long() {
        use crate::core::scan::{OPAQUE, UNOPENED, UNREADABLE};
        let whole = |file: &str, rule| Finding {
            file: PathBuf::from(file),
            line: 0,
            rule,
            excerpt: String::new(),
            sha256: None,
        };
        let mut report = Report {
            read: vec!["/h/a.md".into()],
            took: Stages {
                finding: Duration::from_millis(20),
                checking: Duration::from_millis(90),
            },
            ..Report::default()
        };
        let took = Duration::from_millis(180);
        assert_eq!(
            strip(&coverage(&report, took, None)),
            "1 file read, 180 ms (finding files 20 ms, checking 90 ms)"
        );
        assert_eq!(
            strip(&coverage(&report, took, Some(Duration::from_millis(60)))),
            "1 file read, 180 ms (finding files 20 ms, checking 90 ms, judge 60 ms)",
            "the judge's time where one was asked"
        );
        report.read.push("/h/b.md".into());
        report.findings = vec![
            whole("/h/shut.md", &UNOPENED),
            whole("/h/x.zip", &UNREADABLE),
            whole("/h/x.zip", &UNREADABLE),
            whole("/h/big.bin", &OPAQUE),
            caution(),
        ];
        assert_eq!(
            strip(&coverage(&report, took, None)),
            "2 files read, 3 not readable, 180 ms (finding files 20 ms, checking 90 ms)",
            "each file once, and only those not read through"
        );
    }

    /// Without the colours.
    fn strip(text: &str) -> String {
        let mut plain = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\u{1b}' {
                chars.by_ref().find(|c| *c == 'm');
                continue;
            }
            plain.push(c);
        }
        plain
    }

    #[test]
    fn a_start_that_tells_of_something_says_what_only_the_rules_read() {
        let home = Path::new("/h");
        let said = cautions(1, "Claude", "envai scan", 2);
        assert!(
            said.ends_with("envai scan (checked by rules only: 2 files the judge did not see)"),
            "{said}"
        );
        assert!(cautions(1, "Claude", "envai scan", 0).ends_with("envai scan"));
        let found = caution();
        let stop = stopped("Claude", &[&found], home, 4);
        assert!(
            stop.ends_with("(checked by rules only: 4 files the judge did not see)"),
            "{stop}"
        );
        assert!(stopped("Claude", &[&found], home, 0).ends_with(TRUST));
    }
}
