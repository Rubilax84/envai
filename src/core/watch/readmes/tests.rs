use super::*;
use crate::core::scan::opinion::JUDGE_MALICIOUS;
use crate::core::scan::{STOPPED, UNOPENED};

const ROOT: &str = "/h/.claude/plugins/cache/m/p/1.0.0";

#[test]
fn a_danger_and_what_a_judge_thinks_odd_are_noted_and_a_caution_is_not() {
    let mut rules = Rules::new();
    let found = |file: &str, rule| Finding {
        file: file.into(),
        line: 0,
        rule,
        excerpt: String::new(),
        sha256: None,
    };
    let findings = [
        found("/a", &STOPPED),
        found("/a", &JUDGE_SUSPICIOUS),
        found("/b", &UNOPENED),
        found("/c", &JUDGE_MALICIOUS),
    ];
    note(&mut rules, &findings);
    let expected: Rules = [
        ("/a".into(), [STOPPED.id, JUDGE_SUSPICIOUS.id].into()),
        ("/c".into(), [JUDGE_MALICIOUS.id].into()),
    ]
    .into();
    assert_eq!(rules, expected);
}

#[test]
fn a_plugin_whose_readme_was_not_looked_at_does_not_stay() {
    let root = Path::new(ROOT);
    let found: Rules = [(root.join("README.md"), ["fetch-run"].into())].into();
    let mut ties = Ties::default();
    let asked = |ties: &Ties| stays(root, &found, ties, &["/h/.claude".into()]);
    assert_eq!(asked(&ties), Err(Against::NotLookedAt));
    ties.readmes.note(root);
    assert_eq!(asked(&ties), Err(Against::Marketplace));
}
