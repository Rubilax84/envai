//! The Codex rollout reader: what becomes an entry, what is skipped, how a
//! rollout is addressed and placed, and that every text is masked first.
//! All fixtures are synthetic.

use std::fs;

use envai::core::recall::bm25::{Bag, query_terms, term};
use envai::core::recall::codex_rollout::{self, address_of, entries_from_str, session_cwd};
use envai::core::recall::entry::{Entry, EntryKind};
use serde_json::{Value, json};

const TS: &str = "2026-12-05T10:00:00.000Z";

fn line(kind: &str, payload: Value) -> String {
    json!({ "timestamp": TS, "type": kind, "payload": payload }).to_string()
}

fn item(payload: Value) -> String {
    line("response_item", payload)
}

fn message(role: &str, block: &str, text: &str) -> String {
    item(json!({ "type": "message", "role": role, "content": [{ "type": block, "text": text }] }))
}

fn read(lines: &[String]) -> Vec<Entry> {
    entries_from_str(&lines.join("\n"))
}

fn has_word(bag: &Bag, word: &str) -> bool {
    query_terms(word).iter().any(|&t| bag.count(t) > 0)
}

#[test]
fn messages_and_calls_become_entries_in_order_without_their_outputs() {
    let entries = read(&[
        message("user", "input_text", "how do we rotate the logs"),
        message("assistant", "output_text", "with logrotate weekly"),
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "c1",
            "arguments": json!({ "command": ["bash", "-lc", "ls /var/log"] }).to_string() }),
        ),
        item(
            json!({ "type": "function_call_output", "call_id": "c1", "output": "syslog\nauth.log" }),
        ),
        item(
            json!({ "type": "custom_tool_call", "name": "exec", "call_id": "c2",
            "input": "const listing = run('du -sh')" }),
        ),
        item(json!({ "type": "custom_tool_call_output", "call_id": "c2",
            "output": [{ "type": "input_text", "text": "4.0K total" }] })),
    ]);
    let kinds: Vec<&str> = entries.iter().map(|e| e.kind.label()).collect();
    assert_eq!(kinds, ["user", "assistant", "shell"]);
    assert_eq!(
        entries.iter().map(|e| e.number).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(entries[0].time, "2026-12-05 10:00");
    assert_eq!(entries[2].text, "command: ls /var/log");
    let shell = entries[2].bag();
    assert!(
        shell.count(term("command")) > 0,
        "a shell call is weighed by its command"
    );
    assert!(!has_word(&shell, "auth"), "an output is never indexed");
}

#[test]
fn reasoning_developer_unknown_and_broken_lines_are_skipped() {
    let entries = read(&[
        line("session_meta", json!({ "id": "x", "cwd": "/w/app" })),
        line("turn_context", json!({ "cwd": "/w/app" })),
        line(
            "event_msg",
            json!({ "type": "user_message", "message": "duplicate words" }),
        ),
        item(json!({ "type": "reasoning", "summary": [], "encrypted_content": "opaque" })),
        item(json!({ "type": "additional_tools", "role": "developer", "tools": [] })),
        item(json!({ "type": "some_future_item", "text": "future words" })),
        message(
            "developer",
            "input_text",
            "<permissions>sandboxed</permissions>",
        ),
        message("system", "input_text", "system words"),
        item(json!({ "type": "message", "role": "user", "content": "not an array" })),
        item(
            json!({ "type": "function_call_output", "call_id": "never-called", "output": "orphan" }),
        ),
        "{ not json".to_owned(),
        message("user", "input_text", "the only real words"),
    ]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "the only real words");
    assert_eq!(entries[0].kind, EntryKind::User);
}

#[test]
fn injected_context_is_not_user_words_but_an_assistant_may_quote_it() {
    let entries = read(&[
        message(
            "user",
            "input_text",
            "<environment_context>\n  <cwd>/w/app</cwd>\n</environment_context>",
        ),
        message(
            "user",
            "input_text",
            "# AGENTS.md instructions for /w/app\n\n<INSTRUCTIONS>\nbe brief\n</INSTRUCTIONS>",
        ),
        message(
            "user",
            "input_text",
            "<user_instructions>house rules</user_instructions>\nfix the parser",
        ),
        message(
            "user",
            "input_text",
            "<user_shell_command>\n<command>cat .env</command>\n<result>\nNOTE=shell_only_token\n</result>\n</user_shell_command>",
        ),
        message(
            "assistant",
            "output_text",
            "<environment_context> is what codex sends",
        ),
    ]);
    let texts: Vec<&str> = entries.iter().map(|e| e.text.as_str()).collect();
    assert_eq!(
        texts,
        [
            "fix the parser",
            "<environment_context> is what codex sends"
        ]
    );
}

#[test]
fn recall_self_calls_and_their_outputs_are_dropped() {
    let entries = read(&[
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "r1",
            "arguments": json!({ "command": ["bash", "-lc", "envai recall parser"] }).to_string() }),
        ),
        item(json!({ "type": "function_call_output", "call_id": "r1", "output": "self hit" })),
        item(
            json!({ "type": "custom_tool_call", "name": "exec", "call_id": "r2", "input": "$E recall parser" }),
        ),
        item(
            json!({ "type": "custom_tool_call_output", "call_id": "r2", "output": "self hit two" }),
        ),
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "k1",
            "arguments": json!({ "command": "grep recall notes.txt" }).to_string() }),
        ),
        item(json!({ "type": "function_call_output", "call_id": "k1",
            "output": { "content": "notes match", "success": true } })),
    ]);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].text, "command: grep recall notes.txt");
}

#[test]
fn a_call_whose_arguments_are_no_json_or_name_nothing_is_no_entry() {
    let entries = read(&[
        item(
            json!({ "type": "function_call", "name": "apply_patch", "call_id": "p1",
            "arguments": "{\"patch\":\"quartzpatch\"}" }),
        ),
        item(
            json!({ "type": "function_call_output", "call_id": "p1", "output": "[main 1a2b3c4] x" }),
        ),
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "p2", "arguments": "not json" }),
        ),
        item(json!({ "type": "function_call_output", "call_id": "p2", "output": 7 })),
    ]);
    assert!(entries.is_empty(), "{entries:?}");
}

#[test]
fn every_codex_text_is_masked_before_it_is_kept_or_indexed() {
    let secret = concat!("sk-ant-", "0123456789abcdef9999");
    let entries = read(&[
        message(
            "user",
            "input_text",
            &format!("canary user {secret} DB_PASSWORD=hunter2pass"),
        ),
        message(
            "assistant",
            "output_text",
            &format!("canary assistant {secret}"),
        ),
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "s1",
            "arguments": json!({ "command": ["bash", "-lc", format!("curl -H 'x: {secret}'")] }).to_string() }),
        ),
        item(
            json!({ "type": "function_call_output", "call_id": "s1", "output": format!("token={secret}") }),
        ),
        item(
            json!({ "type": "custom_tool_call", "name": "exec", "call_id": "s2",
            "input": format!("const key = '{secret}'") }),
        ),
        item(json!({ "type": "custom_tool_call_output", "call_id": "s2",
            "output": [{ "type": "input_text", "text": format!("api_key: {secret}") }] })),
    ]);
    assert_eq!(entries.len(), 3, "the custom call keeps nothing");
    assert!(entries[0].text.contains("[masked]") && entries[1].text.contains("[masked]"));
    assert_eq!(entries[2].text, "command: curl …", "no value past a flag");
    for entry in &entries {
        assert!(
            !entry.text.contains(secret),
            "unmasked: {}",
            entry.kind.label()
        );
        assert!(!entry.text.contains("hunter2pass"));
        let bag = entry.bag();
        assert!(!has_word(&bag, "0123456789abcdef9999"));
        assert!(!has_word(&bag, "hunter2pass"));
    }
}

#[test]
fn a_rollout_is_addressed_by_the_random_tail_of_its_id() {
    let dir = "/h/.codex/sessions/2026/12/05";
    let named = |name: &str| address_of(std::path::Path::new(&format!("{dir}/{name}")));
    let address = named("rollout-2026-12-05T11-52-50-01a2459e-df44-7983-9a99-59a8ffcfb6ed.jsonl");
    assert_eq!(address.unwrap().to_string(), "ffcfb6ed");
    assert!(named("history.jsonl").is_none(), "not a rollout");
    assert!(named("rollout-2026-12-05T11-52-50-not-an-id-zz.jsonl").is_none());
    assert!(named("rollout-x.jsonl").is_none(), "no id at all");
}

#[test]
fn a_rollout_names_its_whole_session_id_only_when_it_is_a_uuid() {
    let dir = "/h/.codex/sessions/2026/12/05";
    let id = |name: &str| {
        codex_rollout::session_id(std::path::Path::new(&format!("{dir}/{name}"))).map(str::to_owned)
    };
    assert_eq!(
        id("rollout-2026-12-05T11-52-50-01a2459e-df44-7983-9a99-59a8ffcfb6ed.jsonl").as_deref(),
        Some("01a2459e-df44-7983-9a99-59a8ffcfb6ed")
    );
    for odd in [
        "history-2026-12-05T11-52-50-01a2459e-df44-7983-9a99-59a8ffcfb6ed.jsonl",
        "rollout-2026-12-05T11-52-50-01a2459e-df44-7983-9a99-59a8ffcfb6eg.jsonl",
        "rollout-2026-12-05T11-52-50-01a2459e_df44-7983-9a99-59a8ffcfb6ed.jsonl",
        "rollout-x.jsonl",
    ] {
        assert_eq!(id(odd), None, "{odd}");
    }
}

#[test]
fn the_session_folder_comes_from_the_first_line_only() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, lines: &[String]| {
        let path = dir.path().join(name);
        fs::write(&path, lines.join("\n")).unwrap();
        path
    };
    let meta = line(
        "session_meta",
        json!({ "id": "x", "cwd": "/w/app", "base_instructions": "long" }),
    );
    let found = write(
        "a.jsonl",
        &[meta.clone(), message("user", "input_text", "hi")],
    );
    assert_eq!(session_cwd(&found).unwrap(), Some("/w/app".into()));
    let late = write(
        "b.jsonl",
        &[line("turn_context", json!({ "cwd": "/w/other" })), meta],
    );
    assert!(
        session_cwd(&late).unwrap().is_none(),
        "session_meta must open the rollout"
    );
    let no_cwd = write("c.jsonl", &[line("session_meta", json!({ "id": "x" }))]);
    assert!(session_cwd(&no_cwd).unwrap().is_none());
    assert!(session_cwd(&dir.path().join("missing.jsonl")).is_err());
}

/// `--show` reads a rollout as no search does: a shell call keeps its
/// command and the head of its output, the old wrapped form unwrapped, a
/// token in either masked; any other call's output is still dropped.
#[test]
fn a_shown_rollout_keeps_a_shell_call_s_command_and_output_head() {
    let token = concat!("ghp_", "Mn1Bv2Cx3Za4Sd5Fg6Hj7Kl8Qw9Er0Ty1Ui2");
    let lines = [
        item(
            json!({ "type": "function_call", "name": "shell", "call_id": "c1",
            "arguments": json!({ "command": ["bash", "-lc", format!("echo {token}")] }).to_string() }),
        ),
        item(json!({ "type": "function_call_output", "call_id": "c1",
            "output": json!({ "output": format!("{token}\nsyslog"), "metadata": {} }).to_string() })),
        item(
            json!({ "type": "custom_tool_call", "name": "apply_patch", "call_id": "c2",
            "input": "*** Begin Patch\n*** Add File: a.rs\n+x\n*** End Patch" }),
        ),
        item(json!({ "type": "custom_tool_call_output", "call_id": "c2", "output": "Done!" })),
    ];
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rollout.jsonl");
    fs::write(&path, lines.join("\n")).unwrap();
    let shown = codex_rollout::read_shown(&path).unwrap();
    assert_eq!(
        shown[0].text,
        "command: bash -lc echo [masked]\noutput:\n[masked]\nsyslog"
    );
    assert_eq!(shown[1].text, "added: a.rs");
    let indexed = codex_rollout::read(&path).unwrap();
    assert_eq!(indexed[0].text, "command: echo [masked]");
}
