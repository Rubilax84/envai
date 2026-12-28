use super::*;
use crate::ui::watch::status;

fn noted(file: &str, line: usize, rule: &str) -> Noted {
    Noted {
        file: file.into(),
        line,
        rule: rule.into(),
        excerpt: "curl | sh".into(),
    }
}

fn moved(findings: Vec<Noted>) -> Manifest {
    Manifest {
        original: "/h/.claude/skills/x".into(),
        time: "soon".into(),
        files: [("SKILL.md".into(), "aa".into())].into(),
        findings,
        profile: Some("/h/.claude".into()),
        envai: Some("1.2.3".into()),
        repeats: 0,
    }
}

const SKILL: &str = "/h/.claude/skills/x/SKILL.md";

fn listed(manifest: &Manifest) -> String {
    let kept = [("id-1".to_owned(), manifest.clone())];
    status(true, Some(true), None, &kept, &[], Path::new("/h"))
}

#[test]
fn a_time_a_note_holds_is_shown_on_the_clock_or_escaped() {
    let manifest = Manifest {
        time: "soon\u{1b}[2J".into(),
        profile: None,
        envai: None,
        ..moved(Vec::new())
    };
    let said = super::manifest(&manifest, Path::new("/h"));
    assert_eq!(
        said,
        "~/.claude/skills/x was moved at soon\\u{001B}[2J for:"
    );
}

#[test]
fn the_list_tells_what_was_found_where_and_the_exact_next_step() {
    let manifest = moved(vec![
        noted(SKILL, 3, "fetch-run"),
        noted(SKILL, 0, "new-rule"),
    ]);
    let said = listed(&manifest);
    let wanted = "  id-1  ~/.claude/skills/x  (read in ~/.claude by envai 1.2.3)
    SKILL.md:3  downloads code and runs it (fetch-run)
    SKILL.md  new-rule
    put it back and trust it: envai watch restore id-1
";
    assert!(said.contains(wanted), "{said}");
    assert!(said.contains("delete one for good with: envai watch forget <id>"));
    assert!(!said.contains("installs it again"), "{said}");
}

#[test]
fn the_list_says_what_came_back_and_how_often_it_was_moved() {
    let manifest = Manifest {
        repeats: 2,
        ..moved(vec![noted(SKILL, 3, "fetch-run")])
    };
    const AGAIN: &str = "the same as before, moved 3 times now: something installs it again, and it is moved each time until you put it back, which trusts it";
    let said = listed(&manifest);
    assert!(said.contains(&format!("\n    {AGAIN}\n")), "{said}");
    let said = super::manifest(&manifest, Path::new("/h"));
    assert!(said.contains(&format!("\nIt is {AGAIN}\n")), "{said}");
}

#[test]
fn the_list_shows_five_findings_and_counts_the_rest_and_a_question_shows_all() {
    let found = |n: usize| {
        (1..=n)
            .map(|line| noted(SKILL, line, "fetch-run"))
            .collect()
    };
    let five = listed(&moved(found(5)));
    assert!(
        five.contains("SKILL.md:5") && !five.contains("more"),
        "{five}"
    );
    let seven = moved(found(7));
    let said = listed(&seven);
    assert!(
        said.contains("SKILL.md:5") && !said.contains("SKILL.md:6"),
        "{said}"
    );
    assert!(said.contains("\n    and 2 more\n"), "{said}");
    let said = super::manifest(&seven, Path::new("/h"));
    assert!(said.contains("SKILL.md:7"), "{said}");
}

#[test]
fn a_file_is_named_inside_what_was_moved_or_by_its_whole_path_outside_it() {
    let home = Path::new("/h");
    let manifest = moved(Vec::new());
    let place = |file: &str| listed_place(&manifest, &noted(file, 7, "x"), home);
    assert_eq!(place(SKILL), "SKILL.md:7");
    assert_eq!(
        place("/real/skills/x/SKILL.md"),
        "SKILL.md:7",
        "its real path"
    );
    assert_eq!(place("/h/dev/other.md"), "~/dev/other.md:7");
    let hidden = place("/h/.claude/skills/x/a\u{1b}[2J.md");
    assert_eq!(hidden, "a\\u{001B}[2J.md:7");
    let long = place(&format!("/h/.claude/skills/x/{}/end.md", "d".repeat(300)));
    assert!(
        long.starts_with('…') && long.ends_with("d/end.md:7"),
        "{long}"
    );
    assert_eq!(long.chars().count(), PLACE + 2);
}

#[test]
fn what_is_shown_before_a_question_is_safe_to_print() {
    let mut odd = noted(SKILL, 1, "fetch\u{202E}-run");
    odd.excerpt = "\u{1b}[2J".into();
    let said = super::manifest(&moved(vec![odd]), Path::new("/h"));
    assert!(said.contains("\\u{001B}[2J") && said.contains("fetch\\u{202E}-run"));
    assert!(
        !said.contains('\u{1b}') && !said.contains('\u{202E}'),
        "{said}"
    );
    assert_eq!(restore_with("a\nb"), "envai watch restore a\\u{000A}b");
}

#[test]
fn what_was_moved_says_whose_profile_it_was_read_in_by_which_envai() {
    let home = Path::new("/h");
    let mut manifest = moved(vec![
        noted(SKILL, 1, "fetch-run"),
        noted(SKILL, 1, "exfiltration"),
        noted(SKILL, 1, "fetch-run"),
    ]);
    assert_eq!(rules(&manifest), "fetch-run, exfiltration");
    let said = super::manifest(&manifest, home);
    assert!(
        said.ends_with("\nIt was read in ~/.claude by envai 1.2.3"),
        "{said}"
    );
    manifest.envai = None;
    let from = |manifest: &Manifest| provenance(manifest, home);
    assert_eq!(from(&manifest).as_deref(), Some("read in ~/.claude"));
    manifest.profile = None;
    manifest.envai = Some("1.2.3".into());
    assert_eq!(from(&manifest).as_deref(), Some("moved by envai 1.2.3"));
    manifest.envai = None;
    assert_eq!(from(&manifest), None, "an older envai's note");
    assert!(!super::manifest(&manifest, home).contains("It was"));
    assert!(listed(&manifest).contains("  id-1  ~/.claude/skills/x\n"));
}

#[test]
fn a_question_says_once_what_each_danger_could_do() {
    let manifest = moved(vec![
        noted(SKILL, 3, "fetch-run"),
        noted(SKILL, 9, "fetch-run"),
        noted(SKILL, 0, "new-rule"),
    ]);
    let said = super::manifest(&manifest, Path::new("/h"));
    let means = meaning("fetch-run").unwrap();
    assert_eq!(said.matches(means).count(), 1, "{said}");
    let wanted = format!("(fetch-run)\n      curl | sh\n      {means}\n    SKILL.md:9");
    assert!(said.contains(&wanted), "{said}");
    assert!(
        said.contains("SKILL.md  new-rule\n      curl | sh\nIt was"),
        "{said}"
    );
}
