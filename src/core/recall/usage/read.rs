//! The lookups one Claude transcript's tool calls made in a window. Only
//! lines that name the program are parsed at all, so a week of transcripts
//! costs a read of their bytes, not a parse of every line.

use std::path::Path;

use serde_json::Value;

use super::super::entry::minute;
use super::super::since::Since;
use super::super::transcript::shell_command;
use super::call::{Call, call_of};
use crate::core::lines::each_json;

const NAMED: &[u8] = b"envai";

/// The lookups the tool calls of the transcript at `path` made at `since`
/// or later; what a person or an agent only wrote is not one.
pub fn calls_in(path: &Path, since: &Since) -> std::io::Result<Vec<Call>> {
    let mut calls = Vec::new();
    each_json(path, names_the_program, |event| {
        if !since.keeps(&minute(time_of(event))) {
            return;
        }
        let Value::Array(blocks) = &event["message"]["content"] else {
            return;
        };
        calls.extend(blocks.iter().filter_map(shell_command).filter_map(call_of));
    })?;
    Ok(calls)
}

fn names_the_program(line: &[u8]) -> bool {
    line.windows(NAMED.len()).any(|window| window == NAMED)
}

fn time_of(event: &Value) -> &str {
    event["timestamp"].as_str().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use serde_json::json;

    use super::*;
    use crate::core::utc;

    fn since(raw: &str) -> Since {
        Since::parse(raw, SystemTime::now()).unwrap()
    }

    fn now_written() -> String {
        utc::written(SystemTime::now())
    }

    fn call(time: &str, command: &str) -> String {
        json!({
            "type": "assistant", "timestamp": time,
            "message": {"content": [
                {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": command}}
            ]}
        })
        .to_string()
    }

    fn read(lines: &[Vec<u8>], window: &str) -> Vec<Call> {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.jsonl");
        std::fs::write(&path, lines.join(&b'\n')).unwrap();
        calls_in(&path, &since(window)).unwrap()
    }

    #[test]
    fn every_lookup_a_tool_call_made_is_counted() {
        let now = now_written();
        let lines = [
            call(&now, "envai recall x"),
            call(&now, "envai recall --show a#1"),
            call(&now, "envai recall --commit 1a2b3c4"),
            call(&now, "envai handoff"),
            call(&now, "git status"),
        ];
        let lines: Vec<Vec<u8>> = lines.iter().map(|l| l.clone().into_bytes()).collect();
        assert_eq!(
            read(&lines, "1d"),
            [Call::Search, Call::Show, Call::Commit, Call::Handoff]
        );
    }

    #[test]
    fn words_in_text_and_in_a_result_are_no_call() {
        let now = now_written();
        let lines = [
            json!({"type": "user", "timestamp": now, "message": {"content": "envai recall x"}}),
            json!({"type": "assistant", "timestamp": now, "message": {"content": [
                {"type": "text", "text": "envai recall x"}
            ]}}),
            json!({"type": "user", "timestamp": now, "message": {"content": [
                {"type": "tool_result", "tool_use_id": "t1", "content": "envai recall x"}
            ]}}),
            json!({"type": "assistant", "timestamp": now, "message": {"content": "envai recall x"}}),
        ];
        let lines: Vec<Vec<u8>> = lines.iter().map(|l| l.to_string().into_bytes()).collect();
        assert!(read(&lines, "1d").is_empty());
    }

    #[test]
    fn a_broken_or_non_utf8_line_is_skipped_and_the_rest_still_read() {
        let now = now_written();
        let mut not_utf8 = call(&now, "envai recall bXd").into_bytes();
        let at = not_utf8.iter().position(|&byte| byte == b'X').unwrap();
        not_utf8[at] = 0xFF;
        let lines = [
            b"{\"type\":\"assistant\", envai recall".to_vec(),
            not_utf8,
            call(&now, "envai recall good").into_bytes(),
        ];
        assert_eq!(read(&lines, "1d"), [Call::Search]);
    }

    #[test]
    fn a_call_before_the_window_or_with_no_time_is_not_counted() {
        let old = utc::written(SystemTime::now() - Duration::from_secs(3 * 86_400));
        let lines = [
            call(&old, "envai recall old").into_bytes(),
            call("", "envai recall timeless").into_bytes(),
            call(&now_written(), "envai recall new").into_bytes(),
        ];
        assert_eq!(read(&lines, "1d"), [Call::Search]);
        assert_eq!(read(&lines, "1w"), [Call::Search, Call::Search]);
    }

    #[test]
    fn only_a_line_that_names_the_program_is_parsed() {
        assert!(names_the_program(br#"{"command":"envai recall x"}"#));
        assert!(!names_the_program(br#"{"command":"git log"}"#));
        assert!(!names_the_program(b"envi recall"));
    }

    #[test]
    fn a_missing_transcript_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(calls_in(&dir.path().join("gone.jsonl"), &since("1d")).is_err());
    }
}
