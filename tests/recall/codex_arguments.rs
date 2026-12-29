//! How the Codex reader turns a call's JSON-encoded arguments and an older
//! Codex's JSON-wrapped output into text: decoded before masking, so a
//! quoted secret is masked whole; only the fields that name a call kept;
//! unwrapped, so git's commit bracket is seen and nothing else of the
//! output. All fixtures are synthetic.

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
fn a_shell_call_is_its_program_and_words_up_to_a_value_never_the_value() {
    let command = json!({ "command": ["bash", "-lc", "export DB_PASSWORD=\"hunter2 xyzzy\""] });
    let entries = read(&[call("shell", command)]);
    assert_eq!(entries[0].text, "command: export …");
    assert!(!indexes(&entries[0], "hunter2"));
}

#[test]
fn a_tool_s_arguments_are_never_kept_but_the_fields_that_name_it() {
    let arguments = json!({
        "api_key": "plain value one",
        "body": "{\"token\": \"nested value two\"}",
        "query": "select body_word",
    });
    assert!(read(&[call("mcp__notes__write", arguments.clone())]).is_empty());
    let mut named = arguments;
    named["path"] = json!("notes/today.md");
    let entries = read(&[call("mcp__notes__write", named)]);
    assert_eq!(entries[0].text, "path: notes/today.md");
    assert!(!indexes(&entries[0], "body_word"));
}

#[test]
fn shell_command_and_exec_command_are_weighed_by_their_command_line() {
    for (name, field) in [("shell_command", "command"), ("exec_command", "cmd")] {
        let entries = read(&[call(
            name,
            json!({ field: "git log main --oneline\nsecond line" }),
        )]);
        let entry = &entries[0];
        assert!(entry.bag().count(term("command")) > 0, "{name}");
        assert!(indexes(entry, "main"), "{name}");
        assert!(!indexes(entry, "oneline"), "{name}: not past a flag");
        assert!(
            !indexes(entry, "second"),
            "{name}: only the first line is weighed"
        );
    }
}

#[test]
fn an_older_codexs_json_wrapped_output_is_unwrapped_to_its_commit_bracket() {
    let wrapped = json!({ "output": "[main 1a2b3c4] Fix the parser\n 1 file changed",
        "metadata": { "exit_code": 0, "duration_seconds": 0.2 } });
    let entries = read(&[
        call(
            "shell",
            json!({ "command": ["git", "commit", "-qm", "Fix"] }),
        ),
        output(Value::String(wrapped.to_string())),
    ]);
    assert_eq!(entries[0].text, "command: git commit …\n=> [main 1a2b3c4]");
}

#[test]
fn any_other_output_is_dropped_whatever_its_shape() {
    for raw in [
        json!({ "output": "x", "other": 1 }).to_string(),
        json!({ "metadata": {} }).to_string(),
        json!({ "output": 3 }).to_string(),
        json!({ "output": "plain words" }).to_string(),
        "{ not json".to_owned(),
        "[main zzzzzzz] plain".to_owned(),
    ] {
        let entries = read(&[
            call("shell", json!({ "command": ["true"] })),
            output(Value::String(raw.clone())),
        ]);
        assert_eq!(entries[0].text, "command: true", "{raw}");
    }
}
