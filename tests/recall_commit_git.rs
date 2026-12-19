//! `envai recall --commit <sha>` and git: a prefix resolved in a repository
//! or taken as given outside one, Codex rollouts, the oldest commit line, and
//! the second pass over the account's other folders. Fixtures are synthetic.
#[allow(dead_code)]
mod codex_rollouts;
#[allow(dead_code)]
mod commit_fixture;
mod support;

use std::fs;
use std::path::Path;

use codex_rollouts::age;
use commit_fixture::git;
use commit_fixture::*;
use envai::core::talks;
use serde_json::json;
use support::*;

#[test]
fn inside_a_repository_a_prefix_is_resolved_outside_it_names_every_hash_it_starts() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    git(&app, &["init", "-q", "-b", "main"]);
    fs::write(app.join("a.txt"), "a").unwrap();
    git(&app, &["add", "a.txt"]);
    git(&app, &["commit", "-q", "-m", "first"]);
    let full = git(&app, &["rev-parse", "HEAD"]);
    assert_eq!(full.len(), 40);
    let mut lines = ran(
        1,
        "t1",
        "git commit -m first",
        &format!("[main {}] first", &full[..12]),
    );
    lines.push(said("assistant", 2, &format!("the full hash is {full}")));
    write(&world, ".claude", &app, MAKER, &lines);
    let seven = &full[..7];

    let inside = stdout_of(&run_envai(&world, &app, &["recall", "--commit", seven]));
    assert!(
        inside.starts_with(&format!("commit {full} made at c0de0001#1")),
        "{inside}"
    );
    assert!(inside.contains("the full hash is"), "{inside}");

    let outside = world.home.join("elsewhere");
    fs::create_dir_all(&outside).unwrap();
    write(&world, ".claude", &outside, LATER, &lines);
    let out = stdout_of(&run_envai(&world, &outside, &["recall", "--commit", seven]));
    assert!(
        out.starts_with(&format!("commit {seven} made at c0de0002#1")),
        "outside a repository a longer hash that starts with the seven names it: {out}"
    );
    assert!(out.contains("the full hash is"), "{out}");

    let unknown = "abcdef0";
    let mut other = ran(1, "t2", "git commit -m other", "[main abcdef0123] other");
    other.push(said("assistant", 2, &format!("{unknown}123456789 again")));
    write(&world, ".claude", &app, WORK, &other);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", unknown]));
    assert!(
        out.starts_with(&format!("commit {unknown} made at c0de0004#1")),
        "a commit this repository does not hold is taken as given: {out}"
    );
    assert!(out.contains(&format!("{unknown}123456789 again")), "{out}");
}

#[test]
fn a_git_that_does_not_answer_leaves_the_prefix_as_given() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    fs::create_dir_all(app.join(".git")).unwrap();
    write(
        &world,
        ".claude",
        &app,
        MAKER,
        &[said("user", 1, "hello 1a2b3c4")],
    );
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("c0de0001  #1"), "{out}");
}

#[test]
fn a_codex_rollout_with_the_commit_line_is_the_maker() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    let meta = json!({ "timestamp": "2026-12-05T10:00:00Z", "type": "session_meta",
        "payload": { "id": "01a24308-8695-7471-b694-ec0bcafe0001", "cwd": app } });
    let item = |minute: u32, payload: serde_json::Value| {
        json!({ "timestamp": format!("2026-12-05T10:{minute:02}:00Z"),
            "type": "response_item", "payload": payload })
    };
    let lines = [
        meta,
        item(
            1,
            json!({ "type": "message", "role": "user",
            "content": [{ "type": "input_text", "text": "commit the fix" }] }),
        ),
        item(
            2,
            json!({ "type": "function_call", "name": "shell", "call_id": "c1",
            "arguments": "{\"command\":[\"git\",\"commit\",\"-m\",\"Fix\"]}" }),
        ),
        item(
            3,
            json!({ "type": "function_call_output", "call_id": "c1",
            "output": "[main 1a2b3c4] Fix the thing\n 1 file changed" }),
        ),
    ];
    let name = "rollout-2026-12-05T10-00-00-01a24308-8695-7471-b694-ec0bcafe0001.jsonl";
    let path = world.write(
        &format!(".codex/sessions/2026/12/05/{name}"),
        &lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    );
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        out.starts_with(&format!("commit {SHORT} made at cafe0001#2")),
        "{out}"
    );
    assert!(
        out.contains("cafe0001 codex  #1  2026-12-05 10:01  user  commit the fix"),
        "{out}"
    );
}

#[test]
fn an_entry_before_the_maker_that_names_the_commit_is_listed_once() {
    let (world, app) = fixture();
    let mut lines = vec![said("user", 1, "we meant 1a2b3c4 to fix the key")];
    lines.extend(ran(2, "t1", "git commit -m x", "[main 1a2b3c4] x"));
    write(&world, ".claude", &app, MAKER, &lines);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert_eq!(out.matches("c0de0001  #1  ").count(), 1, "{out}");
}

#[test]
fn the_oldest_commit_line_is_the_maker_and_a_later_one_is_a_mention() {
    let (world, app) = fixture();
    write(
        &world,
        ".claude",
        &app,
        "c0de0008-0000-4000-8000-00000000aaaa",
        &ran(
            50,
            "t1",
            "git cherry-pick x",
            "[other 1a2b3c4] Fix the thing",
        ),
    );
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("made at c0de0001#6"), "{out}");
    let mentions = out.split("other mentions, newest first:").nth(1).unwrap();
    assert!(mentions.contains("c0de0008  #1"), "{out}");
}

#[test]
fn the_case_of_the_hash_given_does_not_matter() {
    let (world, app) = fixture();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", "1A2B3C4"]));
    assert!(out.contains("made at c0de0001#6"), "{out}");
    assert!(out.starts_with("commit 1a2b3c4 "), "{out}");
}

const ONLY_HERE: &str = "no session that made it; only this folder's sessions were read";

fn elsewhere(world: &World) {
    write(
        world,
        ".claude",
        Path::new("/elsewhere"),
        "c0de0009-0000-4000-8000-00000000ffff",
        &ran(1, "t1", "git commit -m x", "[main 1a2b3c4] x"),
    );
}

#[test]
fn when_this_folder_names_nothing_it_says_so_and_reads_no_other_unless_asked() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    for id in [MAKER, LATER] {
        fs::remove_file(
            world
                .home
                .join(format!(".claude/projects/{slug}/{id}.jsonl")),
        )
        .unwrap();
    }
    elsewhere(&world);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("no entry names it"), "{out}");
    assert!(out.contains(ONLY_HERE), "{out}");
    assert!(!out.contains("c0de0009"), "{out}");

    let asked = ["recall", "--commit", SHORT, "--everywhere"];
    let out = stdout_of(&run_envai(&world, &app, &asked));
    assert!(!out.contains(ONLY_HERE), "{out}");
    assert!(out.contains("made at c0de0009#1"), "{out}");
    assert!(
        !out.contains("work account"),
        "never another account: {out}"
    );

    let none = stdout_of(&run_envai(&world, &app, &["recall", "--commit", "abcdef0"]));
    assert!(
        none.contains(ONLY_HERE) && none.contains("no entry names it"),
        "{none}"
    );
}

#[test]
fn a_folder_that_holds_the_maker_says_nothing_of_others() {
    let (world, app) = fixture();
    elsewhere(&world);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        !out.contains(ONLY_HERE) && !out.contains("c0de0009"),
        "{out}"
    );
}

#[test]
fn everywhere_given_nothing_is_said_of_other_folders() {
    let (world, app) = fixture();
    let out = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", "abcdef0", "--everywhere"],
    ));
    assert!(!out.contains(ONLY_HERE), "{out}");
}
