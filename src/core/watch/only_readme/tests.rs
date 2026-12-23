use super::*;

const ROOT: &str = "/h/.claude/plugins/cache/m/p/1.0.0";

fn rules(found: &[(&str, &'static str)]) -> Rules {
    let mut rules = Rules::new();
    for (file, rule) in found {
        let file = Path::new(ROOT).join(file);
        rules.entry(file).or_default().insert(rule);
    }
    rules
}

/// A plugin all speaks for, but for what was `found`.
fn plugin<'a>(found: &'a Rules, outside: &'a Outside) -> Plugin<'a> {
    Plugin {
        root: Path::new(ROOT),
        found,
        doubts: Some(BTreeSet::new()),
        outside,
        listed_plainly: true,
    }
}

fn of(found: &[(&str, &'static str)]) -> Result<OnlyReadme, Against> {
    stays(&plugin(&rules(found), &Outside::default()))
}

const SHOWN: [(&str, &str); 1] = [("README.md", "fetch-run")];

#[test]
fn commands_in_readmes_alone_leave_the_plugin_in_place() {
    assert_eq!(of(&SHOWN), Ok(OnlyReadme));
    let more = [
        ("README.md", "fetch-run"),
        ("README.md", "destroy"),
        ("README.de.md", "drives-agent"),
        ("/h/.claude/plugins/cache/m/p/1.0.0-b/SKILL.md", "injection"),
        ("/h/.claude/plugins/cache/m/q/1.0.0/SKILL.md", "fetch-run"),
    ];
    assert_eq!(of(&more), Ok(OnlyReadme), "what is in others is theirs");
}

#[test]
fn a_danger_in_another_file_moves_it() {
    for file in ["skills/a/SKILL.md", "docs/README.md", "CLAUDE.md"] {
        let found = [("README.md", "fetch-run"), (file, "fetch-run")];
        let at = Path::new(ROOT).join(file);
        assert_eq!(of(&found), Err(Against::Elsewhere(at)));
    }
}

#[test]
fn a_danger_in_the_readme_that_is_no_command_moves_it() {
    for rule in [
        "injection",
        "fake-system",
        "conceal",
        "hidden-text",
        "hidden-comment",
        "decode-run",
        "exfiltration",
        "judge-malicious",
        "judge-suspicious",
        "unreadable",
        "runs-unread",
    ] {
        let found = [("README.md", "fetch-run"), ("README.md", rule)];
        assert_eq!(of(&found), Err(Against::NoCommand(rule)));
    }
}

#[test]
fn whatever_else_is_not_known_or_speaks_against_it_moves_it() {
    let (found, outside) = (rules(&SHOWN), Outside::default());
    let known = || plugin(&found, &outside);
    let unseen = Plugin {
        doubts: None,
        ..known()
    };
    assert_eq!(stays(&unseen), Err(Against::NotLookedAt));
    assert_eq!(of(&[]), Err(Against::NotLookedAt));
    let doubts = BTreeSet::from([Doubt::Named]);
    let doubted = Plugin {
        doubts: Some(doubts.clone()),
        ..known()
    };
    assert_eq!(stays(&doubted), Err(Against::Doubts(doubts)));
    let more = Outside {
        more: true,
        ..Outside::default()
    };
    assert_eq!(stays(&plugin(&found, &more)), Err(Against::Outside));
    let listed = Plugin {
        listed_plainly: false,
        ..known()
    };
    assert_eq!(stays(&listed), Err(Against::Marketplace));
}

#[test]
fn the_reason_is_said_in_plain_words() {
    assert_eq!(
        OnlyReadme.to_string(),
        "only its README shows a dangerous command, and nothing in the plugin sends an agent there"
    );
}
