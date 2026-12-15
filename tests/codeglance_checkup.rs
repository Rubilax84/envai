//! What `envai doctor` says of codeglance: each finding and what to do
//! about it, and nothing at all where codeglance is off.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use envai::core::codeglance::checkup::{Glanced, examine, is_on};
use envai::core::codeglance::hooks;
use envai::core::doctor::{Finding, Verdict};
use envai::core::os::THIS_COMPUTER;
use support::*;

struct Case {
    world: World,
    settings: String,
    listed: bool,
    program: Option<PathBuf>,
    copies: Vec<PathBuf>,
    model: Result<PathBuf, PathBuf>,
    getting: envai::core::programs::Getting,
}

impl Case {
    /// Set up whole: the entries, the server, a codeglance that answers and
    /// a model.
    fn whole() -> Self {
        let world = World::new();
        let program = world.write(
            ".cargo/bin/codeglance",
            "#!/bin/sh\necho codeglance 0.2.6\n",
        );
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        let model = world
            .home
            .join(".cache/codeglance/coreml/CodeRankEmbed.mlpackage");
        let settings = hooks::CLAUDE
            .with("{}", &program.to_string_lossy())
            .unwrap();
        Self {
            world,
            settings,
            listed: true,
            copies: vec![program.clone()],
            program: Some(program),
            model: Ok(model),
            getting: envai::core::codeglance::CARGO,
        }
    }

    fn findings(&self) -> Vec<Finding> {
        examine(&self.glanced())
    }

    fn glanced(&self) -> Glanced<'_> {
        Glanced {
            name: "work",
            settings: &self.settings,
            listed: self.listed,
            program: self.program.as_deref(),
            copies: &self.copies,
            getting: self.getting,
            model: self.model.clone(),
            home: &self.world.home,
        }
    }

    /// The one finding of this title.
    fn said(&self, title: &str) -> Finding {
        let findings = self.findings();
        let found = findings.iter().find(|finding| finding.title == title);
        found
            .unwrap_or_else(|| panic!("{title}: {findings:?}"))
            .clone()
    }
}

const ASKED: &str = "Claude asks codeglance before it reads";
const RUNS: &str = "codeglance runs";
fn one() -> String {
    format!("one codeglance on {THIS_COMPUTER}")
}
const STARTED: &str = "Claude starts codeglance's tools";
const MODEL: &str = "codeglance can search code by what it does";

#[test]
fn all_good_is_said_for_each_check() {
    let case = Case::whole();
    let findings = case.findings();
    let titles: Vec<&str> = findings.iter().map(|f| f.title.as_str()).collect();
    assert_eq!(titles, [ASKED, RUNS, &one(), STARTED, MODEL]);
    assert!(
        findings.iter().all(|f| f.verdict == Verdict::Good),
        "{findings:?}"
    );
    assert_eq!(case.said(RUNS).detail, "0.2.6, ~/.cargo/bin/codeglance");
    assert_eq!(
        case.said(MODEL).detail,
        "~/.cache/codeglance/coreml/CodeRankEmbed.mlpackage"
    );
    assert_eq!(case.said(STARTED).detail, "its MCP server is listed");
    assert_eq!(case.said(&one()).detail, "no second copy");
}

#[test]
fn a_second_copy_is_a_hint_naming_both_and_how_each_goes() {
    let mut case = Case::whole();
    let other = case.world.write(
        "brew/Cellar/codeglance/0.3.3/bin/codeglance",
        "#!/bin/sh\necho codeglance 0.3.3\n",
    );
    fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).unwrap();
    let silent = case.world.write("bin/codeglance", "#!/bin/sh\n");
    fs::set_permissions(&silent, fs::Permissions::from_mode(0o755)).unwrap();
    case.copies.push(other);
    let said = case.said(&one());
    assert_eq!(said.verdict, Verdict::Attention, "a hint, not an error");
    assert!(
        said.detail.starts_with(
            "2 copies: ~/.cargo/bin/codeglance (0.2.6), \
             ~/brew/Cellar/codeglance/0.3.3/bin/codeglance (0.3.3); envai sets your agents up with the first."
        ) && said.detail.ends_with(
            "remove the other: cargo uninstall codeglance, or \
             brew uninstall codeglance"
        ),
        "{said:?}"
    );
    case.copies.push(silent);
    let said = case.said(&one());
    assert!(
        said.detail.starts_with("3 copies: ")
            && said.detail.contains(", ~/bin/codeglance; envai sets")
            && said.detail.contains("remove the others: "),
        "a copy that says no version is named without one: {said:?}"
    );
}

#[test]
fn nothing_is_said_where_codeglance_is_off() {
    let mut case = Case::whole();
    case.settings =
        r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]}}"#.into();
    case.listed = false;
    case.program = None;
    assert!(!is_on(&case.glanced()));
    assert_eq!(case.findings(), []);
}

#[test]
fn a_profile_without_codeglances_entries_is_told_to_turn_it_on() {
    let mut case = Case::whole();
    case.settings = "{}".into();
    assert!(is_on(&case.glanced()), "its server is listed");
    let said = case.said(ASKED);
    assert_eq!(said.verdict, Verdict::Attention);
    assert_eq!(said.detail, "not set up; run envai codeglance on work");
}

#[test]
fn a_narrow_matcher_is_told_to_be_widened() {
    let mut case = Case::whole();
    case.settings = case.settings.replace(
        "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*",
        "Read|Bash",
    );
    let said = case.said(ASKED);
    assert_eq!(said.verdict, Verdict::Attention);
    assert!(
        said.detail.starts_with("out of date, PreToolUse")
            && said.detail.ends_with("; run envai codeglance on work"),
        "{said:?}"
    );
    assert!(!said.detail.contains("hook"), "plain words: {said:?}");
}

/// A hook from before SessionEnd and SubagentStart, its matcher already
/// whole: the doctor still says what to run, and names no tool of the matcher.
#[test]
fn a_hook_without_the_new_events_is_told_to_be_brought_up_to_date() {
    let mut case = Case::whole();
    let mut value: serde_json::Value = serde_json::from_str(&case.settings).unwrap();
    let list = value["hooks"].as_object_mut().unwrap();
    list.remove("SessionEnd");
    list.remove("SubagentStart");
    case.settings = value.to_string();
    let said = case.said(ASKED);
    assert_eq!(said.verdict, Verdict::Attention);
    assert!(
        said.detail.contains(", SessionEnd, SubagentStart need")
            && said.detail.ends_with("; run envai codeglance on work"),
        "{said:?}"
    );
}

#[test]
fn a_missing_program_is_broken_and_told_how_to_install() {
    let mut case = Case::whole();
    case.program = None;
    let said = case.said(RUNS);
    assert_eq!(said.verdict, Verdict::Broken);
    assert_eq!(
        said.detail,
        "not found; install it: cargo install --locked codeglance"
    );
    let brew = case.world.write("tools/brew", "#!/bin/sh\n");
    fs::set_permissions(&brew, fs::Permissions::from_mode(0o755)).unwrap();
    case.getting = envai::core::codeglance::getting(Some(case.world.home.join("tools").into()));
    assert_eq!(
        case.said(RUNS).detail,
        "not found; install it: brew install rubilax84/tap/codeglance",
        "the way this Mac installs it"
    );
}

#[test]
fn a_program_that_does_not_answer_is_broken_and_told_to_be_installed_again() {
    for (name, script) in [
        ("mute", "#!/bin/sh\nexit 1\n"),
        ("stranger", "#!/bin/sh\necho something else 1.0.0\n"),
    ] {
        let mut broken = Case::whole();
        let file = broken.world.write("bin/codeglance", script);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        broken.program = Some(file);
        let said = broken.said(RUNS);
        assert_eq!(said.verdict, Verdict::Broken, "{name}");
        assert!(
            said.detail.ends_with(
                "does not say its version; install it again: cargo install --locked codeglance"
            ),
            "{said:?}"
        );
    }
    let mut gone = Case::whole();
    gone.program = Some(Path::new("/nowhere/codeglance").into());
    assert_eq!(gone.said(RUNS).verdict, Verdict::Broken);
}

#[test]
fn a_server_not_listed_is_broken_and_told_to_turn_it_on() {
    let mut case = Case::whole();
    case.listed = false;
    assert!(is_on(&case.glanced()), "its entries are there");
    let said = case.said(STARTED);
    assert_eq!(said.verdict, Verdict::Broken);
    assert_eq!(
        said.detail,
        "its MCP server is not listed; run envai codeglance on work"
    );
}

#[test]
fn a_missing_model_is_a_hint_that_says_where_it_looked() {
    let mut case = Case::whole();
    case.model = Err(case.world.home.join(".cache/codeglance/coreml"));
    let said = case.said(MODEL);
    assert_eq!(said.verdict, Verdict::Attention, "a hint, not an error");
    assert!(
        said.detail
            .starts_with("no search model in ~/.cache/codeglance/coreml")
            && said.detail.ends_with("download it once: codeglance model"),
        "{said:?}"
    );
}
