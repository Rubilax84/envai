//! What recall keeps of a session and whether it still finds what people look
//! for: a realistic synthetic Claude transcript and Codex rollout, searched
//! for a decision, a file name, an issue number, a pasted error and a step
//! the agent described; and that no tool output, file body, script or patch
//! body reaches an entry, a term bag, a hit or a cache file. All values are
//! synthetic.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use envai::core::recall::bm25::term;
use envai::core::recall::{self, Address, Cache, Format, SearchOptions, TranscriptRef};
use serde_json::{Value, json};

const TS: &str = "2026-12-05T10:00:00.000Z";
/// Words only in tool outputs, file bodies, scripts past a description, the
/// words of a shell call past its first four, and patch bodies.
const NEVER_KEPT: [&str; 10] = [
    "pool_secret_marker",
    "old_body_marker",
    "new_body_marker",
    "body_flag_marker",
    "output_only_marker",
    "grep_output_marker",
    "codex_body_marker",
    "codex_output_marker",
    "patch_body_marker",
    "custom_body_marker",
];

fn claude(kind: &str, content: Value) -> String {
    json!({ "type": kind, "timestamp": TS, "message": { "content": content } }).to_string()
}

fn call(id: &str, name: &str, input: Value) -> String {
    claude(
        "assistant",
        json!([{ "type": "tool_use", "id": id, "name": name, "input": input }]),
    )
}

fn result(id: &str, output: &str) -> String {
    claude(
        "user",
        json!([{ "type": "tool_result", "tool_use_id": id, "content": output }]),
    )
}

/// A day of work: a pasted error, a decision, an issue, edits and their outputs.
fn claude_session() -> Vec<String> {
    vec![
        claude(
            "user",
            json!(
                "The worker crashes: Error: connection reset by peer while reading handshake (issue #4821)"
            ),
        ),
        claude(
            "assistant",
            json!([{ "type": "text", "text": "We decided to use a postgres advisory lock instead of the lease table." }]),
        ),
        call(
            "r1",
            "Read",
            json!({ "file_path": "/Users/someone/app/src/billing_retry.rs" }),
        ),
        result("r1", "fn retry_invoice() { let pool_secret_marker = 1; }"),
        call(
            "e1",
            "Edit",
            json!({
                "file_path": "/Users/someone/app/src/billing_retry.rs",
                "old_string": "old_body_marker",
                "new_string": "new_body_marker",
            }),
        ),
        call(
            "b1",
            "Bash",
            json!({ "description": "Run the billing migration", "command": "cargo run --bin migrate -- --body_flag_marker" }),
        ),
        result("b1", "test result: FAILED. 3 passed; output_only_marker"),
        call(
            "g1",
            "Grep",
            json!({ "pattern": "advisory_lock", "path": "src" }),
        ),
        result("g1", "src/lock.rs:12: grep_output_marker"),
    ]
}

fn codex(payload: Value) -> String {
    json!({ "timestamp": TS, "type": "response_item", "payload": payload }).to_string()
}

fn codex_session() -> Vec<String> {
    vec![
        json!({ "timestamp": TS, "type": "session_meta", "payload": { "cwd": "/Users/someone/app" } })
            .to_string(),
        codex(json!({
            "type": "message", "role": "user",
            "content": [{ "type": "input_text", "text": "Rename the ledger_export job, see issue #5170" }],
        })),
        codex(json!({
            "type": "function_call", "name": "shell", "call_id": "c1",
            "arguments": json!({ "command": ["bash", "-lc", "rg ledger_export src && cat codex_body_marker"] }).to_string(),
        })),
        codex(json!({ "type": "function_call_output", "call_id": "c1", "output": "src/jobs.rs: codex_output_marker" })),
        codex(json!({
            "type": "custom_tool_call", "name": "apply_patch", "call_id": "c2",
            "input": "*** Begin Patch\n*** Update File: src/ledger_export.rs\n+patch_body_marker\n*** End Patch",
        })),
        codex(json!({
            "type": "custom_tool_call", "name": "js_repl", "call_id": "c3",
            "input": "console.log(custom_body_marker)",
        })),
    ]
}

fn transcript(
    dir: &Path,
    name: &str,
    session: &str,
    format: Format,
    lines: &[String],
) -> TranscriptRef {
    let path = dir.join(name);
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    TranscriptRef {
        path,
        profile: dir.to_path_buf(),
        modified: SystemTime::now(),
        address: Address {
            session: session.to_owned(),
            agent: None,
        },
        format,
    }
}

fn both(dir: &Path) -> [TranscriptRef; 2] {
    [
        transcript(
            dir,
            "aaaa1111.jsonl",
            "aaaa1111",
            Format::Claude,
            &claude_session(),
        ),
        transcript(
            dir,
            "rollout-2026-12-05T10-00-00-0193a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b.jsonl",
            "0193a1b2",
            Format::Codex,
            &codex_session(),
        ),
    ]
}

/// `kind entry#n` for every hit of `query`, best first.
fn hits(transcripts: &[TranscriptRef], cache: &Cache, query: &str) -> Vec<String> {
    let options = SearchOptions {
        limit: 10,
        recent: 10,
        budget: Duration::from_secs(10),
    };
    let outcome = recall::search(transcripts, cache, query, options, None).unwrap();
    outcome
        .hits
        .iter()
        .map(|hit| {
            format!(
                "{} {}#{}",
                hit.kind.label(),
                hit.address.session,
                hit.number
            )
        })
        .collect()
}

#[test]
fn what_people_look_for_is_still_found() {
    let dir = tempfile::tempdir().unwrap();
    let transcripts = both(dir.path());
    let cache = Cache::new(dir.path().join("cache"));
    let found = |query: &str| hits(&transcripts, &cache, query);
    assert_eq!(
        found("advisory lock decision"),
        ["Grep aaaa1111#6", "assistant aaaa1111#2"]
    );
    assert_eq!(
        found("billing_retry.rs"),
        [
            "Read aaaa1111#3",
            "Edit aaaa1111#4",
            "Bash aaaa1111#5",
            "apply_patch 0193a1b2#3"
        ]
    );
    assert_eq!(found("4821"), ["user aaaa1111#1"]);
    assert_eq!(found("connection reset by peer"), ["user aaaa1111#1"]);
    assert_eq!(found("billing migration")[0], "Bash aaaa1111#5");
    assert_eq!(
        found("ledger_export"),
        [
            "shell 0193a1b2#2",
            "apply_patch 0193a1b2#3",
            "user 0193a1b2#1"
        ]
    );
    assert!(
        found("test result FAILED").is_empty(),
        "an output is not kept"
    );
}

/// The scope filter: a tool result, an edit or patch body, a script and a
/// Codex output reaching an entry, a bag, a hit or the cache fails here.
#[test]
fn no_tool_output_or_body_reaches_an_entry_a_bag_a_hit_or_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let transcripts = both(dir.path());
    let cache_dir = dir.path().join("cache");
    let cache = Cache::new(cache_dir.clone());
    for transcript in &transcripts {
        for entry in transcript.read().unwrap() {
            let bag = entry.bag();
            for marker in NEVER_KEPT {
                assert!(!entry.text.contains(marker), "{marker} in {}", entry.text);
                assert_eq!(bag.count(term(marker)), 0, "{marker} indexed");
            }
        }
    }
    for marker in NEVER_KEPT {
        assert!(
            hits(&transcripts, &cache, marker).is_empty(),
            "{marker} found"
        );
    }
    let mut cached = 0;
    for file in fs::read_dir(&cache_dir).unwrap().flatten() {
        let bytes = fs::read(file.path()).unwrap();
        cached += 1;
        for marker in NEVER_KEPT {
            let text = String::from_utf8_lossy(&bytes);
            assert!(!text.contains(marker), "{marker} in {:?}", file.path());
        }
    }
    assert_eq!(cached, 2, "both transcripts were cached and looked at");
}
