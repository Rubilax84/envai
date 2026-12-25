use serde_json::json;

use super::*;

fn told(format: Format, name: &str, lines: &[Value]) -> (Vec<Past>, usize) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    let mut text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    text.push_str("{broken\n");
    std::fs::write(&path, text).unwrap();
    let mut calls = Vec::new();
    let unread = read(format, &path, |past| calls.push(past)).unwrap();
    (calls, unread)
}

fn runs(command: &str) -> Act {
    Act::Runs(command.to_owned())
}

#[test]
fn claudes_calls_are_told_in_order() {
    let lines = [
        json!({"type": "user", "cwd": "/a", "message": {"content": "ls"}}),
        json!({"type": "assistant", "timestamp": "2026-12-08T10:01:02Z", "cwd": "/b",
        "message": {"content": [
            {"type": "text", "text": "ls"},
            {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": "ls"}},
            {"type": "tool_use", "id": "t2", "name": "Read", "input": {"file_path": "x"}},
            {"type": "tool_use", "id": "t3", "name": "Write", "input": {"file_path": "x"}},
        ]}}),
    ];
    let (calls, unread) = told(Format::Claude, "s.jsonl", &lines);
    assert_eq!((calls.len(), unread), (2, 0));
    assert_eq!(calls[0].act, runs("ls"));
    assert_eq!(calls[0].time, "2026-12-08 10:01");
    assert_eq!(calls[0].id.as_deref(), Some("t1"));
    assert_eq!(calls[0].folder.as_deref(), Some("/b".as_ref()));
    assert_eq!(calls[1].act, Act::Writes(vec!["x".to_owned()]));
}

#[test]
fn codexs_calls_of_every_kind_are_told() {
    let item = |payload: Value| json!({"type": "response_item", "timestamp": "2026-12-08T10:01:02Z", "payload": payload});
    let lines = [
        json!({"type": "session_meta", "payload": {"id": "x", "cwd": "/a"}}),
        item(
            json!({"type": "function_call", "name": "exec_command", "call_id": "c1",
            "arguments": "{\"cmd\": \"ls\", \"workdir\": \"/b\"}"}),
        ),
        item(json!({"type": "function_call", "name": "exec_command", "arguments": "{broken"})),
        item(json!({"type": "local_shell_call", "action": {"command": ["bash", "-lc", "pwd"]}})),
        item(json!({"type": "custom_tool_call", "name": "apply_patch",
            "input": "*** Add File: a.rs\n+x"})),
        item(json!({"type": "custom_tool_call", "name": "exec", "input": "tools.x()"})),
        item(json!({"type": "message", "role": "user"})),
        item(json!({})),
        json!({"type": "event_msg", "payload": {"type": "function_call"}}),
    ];
    let (calls, unread) = told(Format::Codex, "rollout.jsonl", &lines);
    let acts: Vec<&Act> = calls.iter().map(|call| &call.act).collect();
    let written = Act::Writes(vec!["a.rs".to_owned()]);
    assert_eq!(acts, [&runs("ls"), &runs("pwd"), &written]);
    let folders = calls.iter().map(|call| call.folder.as_deref().unwrap());
    assert_eq!(
        folders.collect::<Vec<_>>(),
        ["/b", "/a", "/a"].map(Path::new)
    );
    assert_eq!(unread, 1);
}

#[test]
fn antigravitys_calls_are_told() {
    let lines = [
        json!({"type": "USER_INPUT", "content": "ls"}),
        json!({"type": "PLANNER_RESPONSE", "created_at": "2026-12-08T10:01:02Z", "tool_calls": [
            {"name": "run_command", "args": {"CommandLine": "\"ls\"", "Cwd": "\"/b\""}},
            {"name": "view_file", "args": {"AbsolutePath": "x"}},
        ]}),
    ];
    let (calls, unread) = told(Format::Antigravity, "transcript.jsonl", &lines);
    assert_eq!((calls.len(), unread), (1, 0));
    assert_eq!((&calls[0].act, &calls[0].id), (&runs("ls"), &None));
    assert_eq!(calls[0].folder.as_deref(), Some("/b".as_ref()));
}

#[test]
fn a_transcript_that_is_not_there_is_an_error() {
    assert!(read(Format::Claude, Path::new("/nowhere/s.jsonl"), |_| {}).is_err());
}

#[test]
fn a_call_of_an_mcp_tool_is_told_with_the_sessions_folder() {
    let input = json!({"Cwd": "a letter", "workdir": "a letter", "to": "a@example.com"});
    let claude = json!({"type": "assistant", "timestamp": "2026-12-08T10:01:02Z", "cwd": "/b",
    "message": {"content": [
        {"type": "tool_use", "id": "t1", "name": "mcp__m__send_message", "input": input},
    ]}});
    let (calls, _) = told(Format::Claude, "s.jsonl", &[claude]);
    assert!(matches!(calls[0].act, Act::Calls(_)));
    assert_eq!(calls[0].folder.as_deref(), Some("/b".as_ref()));
    let codex = [
        json!({"type": "session_meta", "payload": {"id": "x", "cwd": "/a"}}),
        json!({"type": "response_item", "timestamp": "2026-12-08T10:01:02Z", "payload":
            {"type": "function_call", "name": "mcp__m__send_message", "arguments": input.to_string()}}),
    ];
    let (calls, _) = told(Format::Codex, "rollout.jsonl", &codex);
    assert!(matches!(calls[0].act, Act::Calls(_)));
    assert_eq!(calls[0].folder.as_deref(), Some("/a".as_ref()));
}

#[test]
fn a_line_over_the_bound_is_passed_over_and_the_next_is_told() {
    let call = |id: &str, command: &str| {
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}},
        ]}})
    };
    let long = "x".repeat(33 * 1024 * 1024);
    let (calls, _) = told(
        Format::Claude,
        "s.jsonl",
        &[call("t1", &long), call("t2", "ls")],
    );
    let ids: Vec<_> = calls.iter().map(|call| call.id.as_deref()).collect();
    assert_eq!(ids, [Some("t2")]);
}
