//! How the Codex reader turns a call's JSON-encoded arguments and an older
//! Codex's JSON-wrapped output into text: decoded before masking, so a
//! quoted secret is masked whole, and unwrapped, so git's commit line is
//! seen. All fixtures are synthetic.

use envai::core::recall::bm25::{query_terms, term};
use envai::core::recall::codex_rollout::entries_from_str;
use envai::core::recall::entry::Entry;
use serde_json::{Value, json};

fn item(payload: Value) -> String {
    json!({ "timestamp": "2026-12-05T10:00:00Z", "type": "response_item", "payload": payload })
        .to_string()
}

fn call(name: &str, arguments: Value) -> String {
    item(
        json!({ "type": "function_call", "name": name, "call_id": "c1",
        "arguments": arguments.to_string() }),
    )
}

fn output(output: Value) -> String {
    item(json!({ "type": "function_call_output", "call_id": "c1", "output": output }))
}

fn read(lines: &[String]) -> Vec<Entry> {
    entries_from_str(&lines.join("\n"))
}

fn indexes(entry: &Entry, word: &str) -> bool {
    let bag = entry.bag();
    query_terms(word).iter().any(|&t| bag.count(t) > 0)
}

#[test]
fn a_quoted_secret_in_a_shell_call_is_masked_whole() {
    let command = json!({ "command": ["bash", "-lc", "export DB_PASSWORD=\"hunter2 xyzzy\""] });
    let entries = read(&[call("shell", command)]);
    let text = &entries[0].text;
    assert!(
        !text.contains("hunter2") && !text.contains("xyzzy"),
        "{text}"
    );
    assert!(text.contains("export DB_PASSWORD=\"[masked]\""), "{text}");
    assert!(!text.contains("\\\""), "shown decoded: {text}");
    assert!(!indexes(&entries[0], "hunter2"));
}

#[test]
fn a_secret_argument_of_any_tool_is_masked_and_shown_as_name_and_value() {
    let arguments = json!({
        "api_key": "plain value one",
        "password": "hunter2",
        "body": "{\"token\": \"nested value two\"}",
    });
    let entries = read(&[call("mcp__notes__write", arguments)]);
    let text = &entries[0].text;
    for leaked in ["plain", "value one", "hunter2", "nested value two"] {
        assert!(!text.contains(leaked), "{leaked}: {text}");
    }
    assert!(text.contains("api_key: [masked]\n"), "{text}");
    assert!(text.contains("password: [masked]"), "{text}");
    assert!(
        indexes(&entries[0], "body"),
        "a tool that is no shell is weighed by its shown input"
    );
}

#[test]
fn shell_command_and_exec_command_are_weighed_by_their_command_line() {
    for (name, field) in [("shell_command", "command"), ("exec_command", "cmd")] {
        let entries = read(&[call(
            name,
            json!({ field: "git log --oneline\nsecond line" }),
        )]);
        let entry = &entries[0];
        assert!(entry.bag().count(term("command")) > 0, "{name}");
        assert!(indexes(entry, "oneline"), "{name}");
        assert!(
            !indexes(entry, "second"),
            "{name}: only the first line is weighed"
        );
    }
}

#[test]
fn an_older_codexs_json_wrapped_output_is_unwrapped() {
    let wrapped = json!({ "output": "[main 1a2b3c4] Fix the parser\n 1 file changed",
        "metadata": { "exit_code": 0, "duration_seconds": 0.2 } });
    let entries = read(&[
        call(
            "shell",
            json!({ "command": ["git", "commit", "-m", "Fix"] }),
        ),
        output(Value::String(wrapped.to_string())),
    ]);
    let text = &entries[0].text;
    assert!(
        text.contains("=> [main 1a2b3c4] Fix the parser\n"),
        "{text}"
    );
    assert!(!text.contains("exit_code"), "{text}");
}

#[test]
fn json_text_that_is_not_codexs_wrapper_stays_as_it_is() {
    for raw in [
        json!({ "output": "x", "other": 1 }).to_string(),
        json!({ "metadata": {} }).to_string(),
        json!({ "output": 3 }).to_string(),
        "{ not json".to_owned(),
        "[main 1a2b3c4] plain".to_owned(),
    ] {
        let entries = read(&[
            call("shell", json!({ "command": ["true"] })),
            output(Value::String(raw.clone())),
        ]);
        assert!(entries[0].text.ends_with(&format!("=> {raw}")), "{raw}");
    }
}
