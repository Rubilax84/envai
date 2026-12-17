//! What `envai scan` and the check before an agent starts say of the
//! instructions the agent would read. Everything taken from a file is
//! already safe to print; paths are made so here.

use std::collections::BTreeMap;
use std::path::Path;

use crate::core::fsutil::tilde;
use crate::core::scan::{Finding, Report, Severity, escaped};

use super::theme::{accent, bad, dim, good};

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
    lines.extend(rules_only(unjudged).map(|why| format!("({why})")));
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
        lines.push(format!("      {}", dim(&finding.excerpt)));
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
