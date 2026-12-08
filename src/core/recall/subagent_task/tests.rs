use std::fs;
use std::io::Write;
use std::time::Instant;

use serde_json::json;

use super::*;

fn call(id: &str, kind: Option<&str>, prompt: &str) -> String {
    let mut input = json!({"description": "d", "prompt": prompt});
    if let Some(kind) = kind {
        input["subagent_type"] = kind.into();
    }
    json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": id, "name": "Agent", "input": input}]}})
    .to_string()
}

fn result(id: &str) -> String {
    json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "tool_use_id": id, "content": "done"}]}})
    .to_string()
}

fn parent(lines: &[String]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("1a2b3c4d.jsonl");
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    (dir, path)
}

#[test]
fn the_one_waiting_call_of_the_type_is_the_task() {
    let (_dir, path) = parent(&[
        call("t1", Some("Explore"), "an earlier search"),
        result("t1"),
        call("t2", Some("Explore"), "map the relay daemon"),
        call("t3", Some("Plan"), "plan something else"),
        json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "b1", "name": "Bash", "input": {"prompt": "no"}}]}})
        .to_string(),
    ]);
    let task = task_of(&path, "Explore", Duration::ZERO);
    assert_eq!(task.as_deref(), Some("map the relay daemon"));
    let other = task_of(&path, "Plan", Duration::ZERO);
    assert_eq!(other.as_deref(), Some("plan something else"));
}

#[test]
fn a_call_without_a_type_or_with_an_empty_one_is_general_purpose() {
    for kind in [None, Some("")] {
        let (_dir, path) = parent(&[call("t1", kind, "the general task")]);
        let task = task_of(&path, DEFAULT_TYPE, Duration::ZERO);
        assert_eq!(task.as_deref(), Some("the general task"), "{kind:?}");
        assert_eq!(task_of(&path, "Explore", Duration::ZERO), None);
    }
}

#[test]
fn the_task_tool_counts_and_an_empty_prompt_does_not() {
    let task_tool = call("t1", Some("Explore"), "older name").replace("\"Agent\"", "\"Task\"");
    let (_dir, path) = parent(&[task_tool]);
    let found = task_of(&path, "Explore", Duration::ZERO);
    assert_eq!(found.as_deref(), Some("older name"));
    let (_dir, path) = parent(&[call("t1", Some("Explore"), "  ")]);
    assert_eq!(task_of(&path, "Explore", Duration::ZERO), None);
}

#[test]
fn two_waiting_calls_of_the_type_give_no_task_and_no_wait() {
    let (_dir, path) = parent(&[
        call("t1", Some("Explore"), "first"),
        call("t2", Some("Explore"), "second"),
    ]);
    let started = Instant::now();
    assert_eq!(task_of(&path, "Explore", Duration::from_secs(2)), None);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "ambiguity is final"
    );
}

#[test]
fn a_call_written_late_is_found_on_the_second_look_after_the_lag() {
    let (_dir, path) = parent(&[result("t0")]);
    assert_eq!(task_of(&path, "Explore", Duration::ZERO), None);
    let writer = {
        let path = path.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(50));
            let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
            writeln!(file, "{}", call("t1", Some("Explore"), "written late")).unwrap();
        })
    };
    let task = task_of(&path, "Explore", Duration::from_millis(400));
    writer.join().unwrap();
    assert_eq!(task.as_deref(), Some("written late"));
}

#[test]
fn a_missing_file_gives_no_task() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("none.jsonl");
    assert_eq!(task_of(&missing, "Explore", Duration::ZERO), None);
}

#[test]
fn the_tail_starts_at_a_whole_line() {
    let (_dir, path) = parent(&["x".repeat(40), call("t1", Some("Explore"), "kept")]);
    let whole = fs::read_to_string(&path).unwrap();
    assert_eq!(tail(&path, 10_000).unwrap(), whole);
    let cut = tail(&path, whole.len() as u64 - 5).unwrap();
    assert!(cut.starts_with("{\"message\""), "{cut}");
    assert!(waiting_calls(&tail(&path, 20).unwrap()).is_empty());
    let first_only = format!("{}\n", call("t1", Some("Explore"), "kept"));
    let (_dir, path) = parent(&[call("t1", Some("Explore"), "kept")]);
    assert_eq!(tail(&path, first_only.len() as u64).unwrap(), first_only);
}
