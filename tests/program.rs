//! The programs envai installs, as a person names them.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use envai::core::agent::AgentKind;
use envai::core::program::{NAMES, Program, Tool};
use envai::core::release::Channel;
use support::*;

const CODEX: Tool = Tool::Agent(AgentKind::Codex);
const AGY: Tool = Tool::Agent(AgentKind::Antigravity);

fn parsed(raw: &str) -> Program {
    raw.parse().unwrap()
}

fn refused(raw: &str) -> String {
    raw.parse::<Program>().unwrap_err().to_string()
}

#[test]
fn claude_is_named_alone_or_with_a_version_or_a_line() {
    assert_eq!(parsed("claude"), Program::Claude(None));
    assert_eq!(
        parsed("claude@stable"),
        Program::Claude(Some(Channel::Stable))
    );
    assert_eq!(
        parsed("claude@latest"),
        Program::Claude(Some(Channel::Latest))
    );
    assert_eq!(
        parsed("claude@2.1.337"),
        Program::Claude(Some(Channel::Pinned(version("2.1.337"))))
    );
    assert_eq!(
        refused("claude@usual"),
        "the usual Claude is the one plain claude is: envai does not install it"
    );
    assert_eq!(
        refused("claude@soon"),
        "expected usual, stable, latest or a version, got 'soon'"
    );
}

#[test]
fn the_others_are_named_by_their_command_or_title_and_take_no_version() {
    assert_eq!(parsed("codex"), Program::Tool(CODEX));
    assert_eq!(parsed("agy"), Program::Tool(AGY));
    assert_eq!(parsed("antigravity"), Program::Tool(AGY));
    assert_eq!(parsed("codeglance"), Program::Tool(Tool::Codeglance));
    for raw in ["codex@0.63.0", "agy@1", "codeglance@0.3.5"] {
        let name = raw.split('@').next().unwrap();
        assert_eq!(
            refused(raw),
            format!("{name} comes only as its newest: its installer does not take a version")
        );
    }
}

#[test]
fn an_unknown_name_lists_the_ones_there_are() {
    for raw in ["nothing", "", "nothing@1.0.0", "@2.1.337"] {
        let name = raw.split('@').next().unwrap();
        assert_eq!(
            refused(raw),
            format!("there is no program '{name}'. envai installs: claude, codex, agy, codeglance")
        );
    }
}

#[test]
fn a_name_alone_is_taken_without_a_version() {
    assert_eq!(Program::named("codex").unwrap(), Program::Tool(CODEX));
    assert_eq!(Program::named("claude").unwrap(), Program::Claude(None));
    assert_eq!(
        Program::named("claude@stable").unwrap_err().to_string(),
        "name it without a version: claude, codex, agy, codeglance"
    );
    assert!(Program::named("nothing").is_err());
}

#[test]
fn every_name_reads_back_as_written() {
    for raw in NAMES
        .into_iter()
        .chain(["claude@stable", "claude@latest", "claude@2.1.337"])
    {
        assert_eq!(parsed(raw).to_string(), raw);
    }
}

#[test]
fn each_tool_has_its_title_and_installer() {
    assert_eq!(
        [CODEX, AGY, Tool::Codeglance].map(Tool::title),
        ["Codex", "Antigravity", "codeglance"]
    );
    assert_eq!(CODEX.getting(None).line(), "npm install -g @openai/codex");
    assert_eq!(CODEX.getting(None).npm_package(), Some("@openai/codex"));
    assert_eq!(AGY.getting(None).npm_package(), None, "a script, not npm");
    assert_eq!(
        Tool::Codeglance.getting(None).line(),
        "cargo install --locked codeglance",
        "no brew on the path"
    );
}

#[test]
fn each_tool_is_found_where_its_installer_puts_it() {
    let world = World::new();
    let home = &world.home;
    for tool in [CODEX, AGY, Tool::Codeglance] {
        assert_eq!(tool.found(None, home), None);
    }
    let put = |path: &str| {
        let file = world.write(path, "#!/bin/sh\n");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    };
    let agy = put(".local/bin/agy");
    let codeglance = put(".cargo/bin/codeglance");
    let codex = put("node/bin/codex");
    let path = Some(home.join("node/bin").into_os_string());
    assert_eq!(AGY.found(None, home), Some(agy));
    assert_eq!(Tool::Codeglance.found(None, home), Some(codeglance));
    assert_eq!(CODEX.found(path, home), Some(codex));
}
