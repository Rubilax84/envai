use std::cell::Cell;
use std::fs;
use std::time::Instant;

use serde_json::json;

use super::*;
use crate::core::recall::format::Format;
use crate::core::recall::scope::Address;

const PAST_TIME: &str = "2026-11-02T09:30:00Z";
const TASK: &str = "Wire the relay daemon to deploy_port_7419 behind the gateway beacon";

struct Fixture {
    _dir: tempfile::TempDir,
    parent: PathBuf,
    past: TranscriptRef,
    cache: PathBuf,
}

fn line(ts: &str, text: &str) -> String {
    json!({"type": "user", "timestamp": ts, "message": {"content": text}}).to_string()
}

fn reference(path: PathBuf, session: &str) -> TranscriptRef {
    TranscriptRef {
        profile: path.parent().unwrap().to_path_buf(),
        path,
        modified: SystemTime::now(),
        address: Address {
            session: session.into(),
            agent: None,
        },
        format: Format::Claude,
    }
}

/// A parent whose waiting Agent call is `task`, whose own entries name the
/// relay too, and a past session with one entry on it among unrelated ones.
fn fixture(task: &str) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = fs::canonicalize(dir.path()).unwrap();
    let parent = root.join("9f8e7d6c.jsonl");
    let call = json!({"type": "assistant", "message": {"content": [{"type": "tool_use",
        "id": "t1", "name": "Agent", "input": {"subagent_type": "Explore", "prompt": task}}]}});
    let own = line(
        PAST_TIME,
        "parent_only_note relay daemon deploy_port_7419 gateway beacon",
    );
    fs::write(&parent, format!("{own}\n{call}\n")).unwrap();
    let past_path = root.join("1a2b3c4d.jsonl");
    let mut lines: Vec<String> = (0..10)
        .map(|i| {
            line(
                PAST_TIME,
                &format!("check the build and run the tests, round {i}"),
            )
        })
        .collect();
    lines.push(line(
        PAST_TIME,
        "the relay daemon listens on deploy_port_7419 by the gateway beacon",
    ));
    fs::write(&past_path, lines.join("\n") + "\n").unwrap();
    Fixture {
        past: reference(past_path, "1a2b3c4d"),
        parent,
        cache: root.join("cache"),
        _dir: dir,
    }
}

fn event() -> Value {
    json!({"hook_event_name": "SubagentStart", "agent_id": "a1b2", "agent_type": "Explore"})
}

fn run(f: &Fixture, event: &Value, budget: Duration) -> Option<String> {
    let scope = |_: &Path| vec![f.past.clone(), reference(f.parent.clone(), "9f8e7d6c")];
    let profile = f.parent.parent().unwrap();
    recalled_within(budget, event, &f.parent, profile, &f.cache, &scope)
}

#[test]
fn the_task_brings_the_closest_past_entries_under_their_addresses() {
    let f = fixture(TASK);
    let text = run(&f, &event(), BUDGET).unwrap();
    assert!(text.starts_with(HEADING), "{text}");
    assert!(text.contains("1a2b3c4d  #11  "), "{text}");
    assert!(text.contains("deploy_port_7419"), "{text}");
    assert!(text.contains("envai recall --show"), "{text}");
    assert!(
        !text.contains("parent_only_note"),
        "the parent's own transcript: {text}"
    );
    assert!(text.lines().count() <= 25, "{text}");
}

#[test]
fn an_unrelated_task_brings_nothing() {
    let f = fixture("Bake a rye sourdough loaf and note the oven temperature");
    assert_eq!(run(&f, &event(), BUDGET), None);
    let f = fixture("Check the build and run the tests of the sourdough oven thermostat");
    assert_eq!(run(&f, &event(), BUDGET), None, "common words alone");
}

#[test]
fn without_a_task_nothing_is_searched() {
    let f = fixture(TASK);
    let asked = Cell::new(false);
    let scope = |_: &Path| {
        asked.set(true);
        Vec::new()
    };
    let profile = f.parent.parent().unwrap();
    let mut other = event();
    other["agent_type"] = "Plan".into();
    assert_eq!(recalled(&other, &f.parent, profile, &f.cache, &scope), None);
    for missing in ["agent_type", "agent_id"] {
        let mut broken = event();
        broken.as_object_mut().unwrap().remove(missing);
        assert_eq!(
            recalled(&broken, &f.parent, profile, &f.cache, &scope),
            None
        );
    }
    let mut empty = event();
    empty["agent_type"] = "".into();
    assert_eq!(recalled(&empty, &f.parent, profile, &f.cache, &scope), None);
    assert!(!asked.get(), "the scope is listed only for a task");
}

#[test]
fn a_search_past_the_budget_gives_nothing() {
    let f = fixture(TASK);
    let scope = |_: &Path| vec![f.past.clone()];
    let profile = f.parent.parent().unwrap();
    let found = |budget| recalled_within(budget, &event(), &f.parent, profile, &f.cache, &scope);
    assert_eq!(found(Duration::ZERO), None);
    assert!(found(Duration::from_secs(10)).is_some());
}

/// Nobody writes to the pipe: reading it would never end.
#[test]
fn a_pipe_among_the_transcripts_holds_nothing_up() {
    let f = fixture(TASK);
    let fifo = f.parent.with_file_name("5e5e5e5e.jsonl");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status();
    assert!(made.unwrap().success());
    let scope = |_: &Path| vec![reference(fifo.clone(), "5e5e5e5e"), f.past.clone()];
    let profile = f.parent.parent().unwrap();
    let budget = Duration::from_secs(10);
    let text = recalled_within(budget, &event(), &f.parent, profile, &f.cache, &scope);
    assert!(text.is_some(), "the other one is still found");
}

#[test]
fn within_answers_in_time_or_not_at_all() {
    assert_eq!(within(Duration::from_secs(5), || 7), Some(7));
    let started = Instant::now();
    let late = within(Duration::from_millis(50), || {
        thread::sleep(Duration::from_secs(3));
        7
    });
    assert_eq!(late, None);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn the_parent_alone_is_left_out() {
    let f = fixture(TASK);
    let twin_dir = f.parent.parent().unwrap().join("other");
    fs::create_dir(&twin_dir).unwrap();
    let twin = twin_dir.join("9f8e7d6c.jsonl");
    fs::write(&twin, "").unwrap();
    let all = vec![
        reference(f.parent.clone(), "9f8e7d6c"),
        reference(twin.clone(), "9f8e7d6c"),
        f.past.clone(),
    ];
    let kept: Vec<PathBuf> = without(all, &f.parent)
        .into_iter()
        .map(|t| t.path)
        .collect();
    assert_eq!(kept, [twin, f.past.path.clone()]);
}

#[test]
fn entries_of_the_last_minutes_are_left_out() {
    let now = utc::parse("2026-12-03T12:00:00Z").unwrap();
    assert_eq!(near(now).before, "2026-12-03 11:55");
    assert_eq!(near(SystemTime::UNIX_EPOCH).before, "1970-01-01 00:00");
}
