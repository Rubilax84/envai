//! A tool's output never reaches `envai recall`, `--session` or `--show`:
//! only git's own commit line of a call that ran git to make a commit is
//! kept, cut to its bracket. The audit's case: a call described as "List
//! users" printing a Python list whose last item is a number. Synthetic only.
#[allow(dead_code)]
mod codex_rollouts;
#[allow(dead_code)]
mod commit_fixture;
mod support;

use commit_fixture::*;
use envai::core::talks;
use serde_json::json;
use support::*;

const SESSION: &str = "c0de0009-0000-4000-8000-00000000eeee";
const LEAKS: [&str; 4] = ["hunter2", "bob", "1764583200", "20261201"];

/// A Bash call with a description and what it printed.
fn described(minute: u32, id: &str, description: &str, output: &str) -> Vec<String> {
    vec![
        json!({ "type": "assistant", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_use", "id": id, "name": "Bash",
              "input": { "description": description, "command": "python3 users.py" } }
        ] } })
        .to_string(),
        json!({ "type": "user", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": output }
        ] } })
        .to_string(),
    ]
}

#[test]
fn only_git_s_own_commit_line_of_a_commit_reaches_any_view() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    let long = format!("[{} 1a2b3c4] x", "b".repeat(300));
    let mut lines = described(1, "t1", "List users", "['bob', 'hunter2', 1764583200]");
    lines.extend(described(
        2,
        "t2",
        "List admins",
        "[admin hunter2 20261201]",
    ));
    lines.extend(described(3, "t3", "List groups", &long));
    lines.extend(ran(
        4,
        "t4",
        "echo '[main 9f8e7d6] bob'",
        "[main 9f8e7d6] bob",
    ));
    lines.extend(ran(
        5,
        "t5",
        "git commit -m x",
        "[main 1a2b3c4] bob hunter2\n 1 file",
    ));
    write(&world, ".claude", &talks::slug(&app), SESSION, &lines);

    let views = [
        stdout_of(&run_envai(&world, &app, &["recall", "List"])),
        stdout_of(&run_envai(
            &world,
            &app,
            &["recall", "--session", "c0de0009"],
        )),
        stdout_of(&run_envai(
            &world,
            &app,
            &[
                "recall",
                "--show",
                "c0de0009#1",
                "c0de0009#2",
                "c0de0009#3",
                "c0de0009#4",
            ],
        )),
    ];
    for view in &views {
        assert!(view.contains("List users"), "{view}");
        for leak in LEAKS {
            assert!(!view.contains(leak), "{leak} leaked: {view}");
        }
        assert!(!view.contains("bbbbbbbb"), "{view}");
        assert!(!view.contains("9f8e7d6"), "{view}");
    }
    let session = &views[1];
    assert!(session.contains("=> [main 1a2b3c4]"), "{session}");
    assert_eq!(session.matches("=> ").count(), 1, "{session}");
    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "c0de0009#5"],
    ));
    assert!(
        shown.contains("command: git commit …\n=> [main 1a2b3c4]"),
        "{shown}"
    );
}
