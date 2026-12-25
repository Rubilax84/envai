use serde_json::json;

use super::*;

fn runs(agent: AgentKind, tool: &str, input: Value) -> Option<String> {
    match Act::of(agent, tool, &input)? {
        Act::Runs(command) => Some(command),
        other => panic!("{other:?}"),
    }
}

fn writes(agent: AgentKind, tool: &str, input: Value) -> Option<Vec<String>> {
    match Act::of(agent, tool, &input)? {
        Act::Writes(files) => Some(files),
        other => panic!("{other:?}"),
    }
}

#[test]
fn each_agents_shell_runs_its_command() {
    let ls = Some("ls -la".to_owned());
    let given = |field: &str| json!({field: "ls -la"});
    assert_eq!(runs(AgentKind::Claude, "Bash", given("command")), ls);
    assert_eq!(runs(AgentKind::Claude, "Monitor", given("command")), ls);
    assert_eq!(runs(AgentKind::Codex, "Bash", given("command")), ls);
    assert_eq!(runs(AgentKind::Codex, "exec_command", given("cmd")), ls);
    assert_eq!(
        runs(AgentKind::Antigravity, "run_command", given("CommandLine")),
        ls
    );
    let quoted = json!({"CommandLine": "\"ls -la\""});
    assert_eq!(runs(AgentKind::Antigravity, "run_command", quoted), ls);
    let two = json!({"command": "\"a\" \"b\""});
    assert_eq!(runs(AgentKind::Claude, "Bash", two).unwrap(), "\"a\" \"b\"");
}

#[test]
fn a_command_given_as_words_is_the_script_or_all_of_them() {
    let shell = |words: Value| runs(AgentKind::Codex, "shell", json!({"command": words}));
    assert_eq!(shell(json!(["bash", "-lc", "ls | wc"])).unwrap(), "ls | wc");
    assert_eq!(shell(json!(["git", "status"])).unwrap(), "git status");
    assert_eq!(shell(json!([])), None);
}

#[test]
fn an_editor_writes_to_its_file() {
    let file = |field: &str| json!({field: "/a/b"});
    let there = Some(vec!["/a/b".to_owned()]);
    for tool in CLAUDE_EDITORS {
        assert_eq!(writes(AgentKind::Claude, tool, file("file_path")), there);
    }
    assert_eq!(
        writes(AgentKind::Claude, "NotebookEdit", file("notebook_path")),
        there
    );
    assert_eq!(
        writes(AgentKind::Antigravity, "write_file", file("Path")),
        there
    );
    assert_eq!(
        writes(AgentKind::Antigravity, "write_to_file", file("TargetFile")),
        there
    );
}

#[test]
fn a_patch_writes_to_every_file_it_names() {
    let patch = "*** Begin Patch\n*** Add File: a.rs\n+x\n*** Update File: b.rs\n\
                 *** Move to: c.rs\n*** Delete File: d.rs\n*** End Patch";
    let named = Some(["a.rs", "b.rs", "c.rs", "d.rs"].map(str::to_owned).to_vec());
    for input in [
        json!(patch),
        json!({"command": patch}),
        json!({"input": patch}),
    ] {
        assert_eq!(writes(AgentKind::Codex, "apply_patch", input), named);
    }
    assert_eq!(
        writes(AgentKind::Codex, "apply_patch", json!("nothing")),
        None
    );
    assert_eq!(writes(AgentKind::Codex, "apply_patch", json!({})), None);
}

#[test]
fn other_tools_and_empty_calls_do_neither() {
    let command = json!({"command": "ls", "file_path": "/a"});
    assert_eq!(Act::of(AgentKind::Claude, "Read", &command), None);
    assert_eq!(Act::of(AgentKind::Claude, "apply_patch", &command), None);
    assert_eq!(Act::of(AgentKind::Codex, "Write", &command), None);
    assert_eq!(
        Act::of(AgentKind::Claude, "Bash", &json!({"command": " "})),
        None
    );
    assert_eq!(
        Act::of(AgentKind::Claude, "Bash", &json!({"command": 7})),
        None
    );
    assert_eq!(Act::of(AgentKind::Claude, "Bash", &json!({})), None);
    assert_eq!(Act::of(AgentKind::Claude, "Write", &json!({})), None);
}

#[test]
fn an_mcp_servers_tool_is_called_where_the_agent_names_it_so() {
    let input = json!({"to": "a@example.com"});
    for agent in [AgentKind::Claude, AgentKind::Codex] {
        let act = Act::of(agent, "mcp__m__send_message", &input).unwrap();
        assert!(matches!(act, Act::Calls(_)), "{act:?}");
    }
    let act = Act::of(AgentKind::Antigravity, "mcp__m__send_message", &input);
    assert_eq!(act, None);
}
