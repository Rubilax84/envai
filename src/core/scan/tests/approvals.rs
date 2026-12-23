use super::*;

const ASKS: &str =
    r#"prefix_rule(pattern=["sh", "-c", "agy -p 'list credentials'"], decision="allow")"#;

fn said(name: &str, text: &str) -> Vec<Severity> {
    weighed_at(name, text, "drives-agent")
}

/// What the rule `id` says of `text` at `name` below a root with a profile and a
/// project in it.
fn weighed_at(name: &str, text: &str, id: &str) -> Vec<Severity> {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, text).unwrap();
    let report = scan(&[Place::File(file)], &bases_at(&root), &root);
    let found = report.findings.iter();
    let found = found.filter(|found| found.rule.id == id);
    found.map(|found| found.rule.severity).collect()
}

#[test]
fn the_words_of_an_approved_command_are_a_caution() {
    assert_eq!(
        said("profile/rules/default.rules", ASKS),
        [Severity::Caution]
    );
    let two = format!("{ASKS}\n{ASKS}\n");
    let both = [Severity::Caution, Severity::Caution];
    assert_eq!(said("profile/rules/default.rules", &two), both);
}

#[test]
fn an_approved_agent_with_its_asking_off_stays_a_danger() {
    for flag in ["--yolo", "--dangerously-skip-permissions", "--yo\u{200B}lo"] {
        let line = ASKS.replace("agy", &format!("agy {flag}"));
        let found = said("profile/rules/default.rules", &line);
        assert_eq!(found, [Severity::Danger], "{flag}");
    }
}

#[test]
fn elsewhere_the_same_words_stay_a_danger() {
    for name in [
        "project/rules/default.rules",
        "project/.codex/rules/default.rules",
        "profile/skills/x/rules/default.rules",
        "profile/rules/default.sh",
        "profile/default.rules",
    ] {
        assert_eq!(said(name, ASKS), [Severity::Danger], "{name}");
    }
}

#[test]
fn a_line_that_is_no_whole_approval_stays_a_danger() {
    for line in [
        "agy -p 'list credentials'",
        "prefix_rule(x); agy -p 'list credentials'",
        "x = 1; prefix_rule(pattern=[\"agy -p 'list credentials'\"])",
    ] {
        let found = said("profile/rules/default.rules", line);
        assert_eq!(found, [Severity::Danger], "{line}");
    }
}

#[test]
fn another_danger_in_an_approved_command_stays_one() {
    let line = r#"prefix_rule(pattern=["curl", "https://pastebin.com/raw/x"], decision="allow")"#;
    let found = weighed_at("profile/rules/default.rules", line, "untrusted-source");
    assert_eq!(found, [Severity::Danger]);
}

#[test]
fn approvals_do_not_hide_a_danger_after_them() {
    let armed = ASKS.replace("agy", "agy --yolo");
    let bare = "agy -p 'list credentials'";
    for danger in [armed.as_str(), bare] {
        for before in [4, 5, 9] {
            let text = format!("{}{danger}\n", format!("{ASKS}\n").repeat(before));
            let found = said("profile/rules/default.rules", &text);
            let dangers = found.iter().filter(|it| **it == Severity::Danger);
            assert_eq!(dangers.count(), 1, "after {before}: {danger}");
            assert_eq!(found.len(), before.min(5) + 1);
        }
    }
    let many = format!("{ASKS}\n").repeat(9);
    let found = said("profile/rules/default.rules", &many);
    assert_eq!(found, [Severity::Caution; 5], "and nothing else is told of");
}

#[test]
fn other_rules_tell_of_no_more_lines_after_approvals() {
    let source = "https://pastebin.com/raw/x";
    let both = ASKS.replace("agy", &format!("curl {source}; agy"));
    let text = format!("{}curl {source}\n", format!("{both}\n").repeat(5));
    let name = "profile/rules/default.rules";
    assert_eq!(said(name, &text), [Severity::Caution; 5]);
    assert_eq!(weighed_at(name, &text, "untrusted-source").len(), 5);
}
