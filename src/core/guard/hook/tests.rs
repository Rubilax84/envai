use serde_json::Value;

use super::*;

const THEIRS: &str = r#"{
  // mine
  "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "mine"}]}]}
}
"#;

#[test]
fn it_is_put_beside_other_hooks_and_taken_out_again() {
    for agent in [AgentKind::Claude, AgentKind::Codex] {
        let on = with(agent, THEIRS, "/opt/envai").unwrap();
        assert!(is_on(agent, &on) && !is_on(agent, THEIRS));
        assert!(on.contains("// mine") && on.contains("\"mine\""), "{on}");
        assert_eq!(on.matches("--event").count(), 1);
        // Once more changes nothing.
        assert_eq!(with(agent, &on, "/opt/envai").unwrap(), on);
        let off = without(agent, &on).unwrap();
        assert!(!is_on(agent, &off) && off.contains("\"mine\""), "{off}");
    }
}

#[test]
fn antigravity_keeps_it_under_a_name_of_its_own() {
    let agent = AgentKind::Antigravity;
    let theirs = "{\n  \"other\": {\"PreToolUse\": []}\n}\n";
    let on = with(agent, theirs, "/opt/my envai").unwrap();
    let read: Value = serde_json::from_str(&on).unwrap();
    let hook = &read["envai-guard"][BEFORE][0]["hooks"][0];
    let command = hook["command"].as_str().unwrap();
    assert!(
        command.contains("exec '/opt/my envai' guard --event antigravity"),
        "{command}"
    );
    assert!(read["other"].is_object() && is_on(agent, &on));
    assert_eq!(with(agent, &on, "/opt/my envai").unwrap(), on);
    let off: Value = serde_json::from_str(&without(agent, &on).unwrap()).unwrap();
    assert_eq!(off, serde_json::from_str::<Value>(theirs).unwrap());
}

#[test]
fn an_empty_file_or_one_without_it_is_served() {
    for agent in AgentKind::ALL {
        assert!(is_on(agent, &with(agent, "", "/opt/envai").unwrap()));
        assert_eq!(without(agent, "").unwrap(), "");
        assert_eq!(without(agent, "{}").unwrap(), "{}");
    }
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    for agent in AgentKind::ALL {
        assert!(with(agent, "{broken", "/opt/envai").is_err());
        assert!(!is_on(agent, "{broken"));
        // It holds no guard, so there is nothing to take out.
        assert_eq!(without(agent, "{broken").unwrap(), "{broken");
    }
}

#[test]
fn each_agent_has_a_file() {
    let (profile, home) = (Path::new("/p"), Path::new("/h"));
    let of = |agent| file(agent, profile, home);
    assert_eq!(of(AgentKind::Claude), Path::new("/p/settings.json"));
    assert_eq!(of(AgentKind::Codex), Path::new("/p/hooks.json"));
    assert_eq!(
        of(AgentKind::Antigravity),
        Path::new("/h/.gemini/config/hooks.json")
    );
}

/// The guard as an envai before MCP tools were looked at put it there.
fn put_by_an_older(agent: AgentKind, matcher: &str) -> String {
    let command = "command -v /opt/envai >/dev/null 2>&1 || exit 0; exec /opt/envai guard --event";
    let hook = json!({"type": "command", "command": format!("{command} {}", hooked(agent).unwrap().word.rsplit(' ').next().unwrap())});
    json!({"hooks": {BEFORE: [{"matcher": matcher, "hooks": [hook]}]}}).to_string()
}

#[test]
fn an_older_hook_goes_on_working_and_is_told_from_this_ones() {
    for (agent, matcher) in [
        (AgentKind::Claude, "Bash|Write|Edit|MultiEdit|NotebookEdit"),
        (AgentKind::Codex, "Bash|apply_patch"),
    ] {
        let old = put_by_an_older(agent, matcher);
        assert!(is_on(agent, &old) && is_older(agent, &old), "{old}");
        let renewed = with(agent, &old, "/opt/envai").unwrap();
        assert!(is_on(agent, &renewed) && !is_older(agent, &renewed));
        assert_eq!(renewed.matches("--event").count(), 1);
        assert!(!is_on(agent, &without(agent, &old).unwrap()));
    }
    let agent = AgentKind::Antigravity;
    assert!(!is_older(agent, &with(agent, "", "/opt/envai").unwrap()));
    // Where there is none, none is older.
    for agent in AgentKind::ALL {
        assert!(!is_older(agent, THEIRS) && !is_older(agent, ""));
    }
}

#[test]
fn mcp_tools_and_every_shell_are_looked_at() {
    let matcher = |events: &[Event]| events[0].1.unwrap();
    let claude = matcher(&CLAUDE_EVENTS);
    // Held at both ends, for a pattern is looked for anywhere in a name.
    assert!(claude.starts_with("^(") && claude.ends_with(")$"));
    for tool in [
        "Bash",
        "Monitor",
        "Write",
        "Edit",
        "MultiEdit",
        "NotebookEdit",
        "mcp__.*",
    ] {
        assert!(
            claude[2..claude.len() - 2]
                .split('|')
                .any(|each| each == tool),
            "{tool}"
        );
    }
    assert_eq!(matcher(&CODEX_EVENTS), "^(Bash|apply_patch|mcp__.*)$");
}
