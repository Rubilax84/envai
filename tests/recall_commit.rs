//! `envai recall --commit <sha>`: the session that made a commit, the entries
//! before it that say why, and the other mentions, within the account
//! boundary. Fixtures are synthetic.
#[allow(dead_code)]
mod codex_rollouts;
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use codex_rollouts::age;
use envai::core::talks;
use serde_json::json;
use support::*;

const SECRET: &str = "sk-ant-0123456789abcdef9999";
const SHORT: &str = "1a2b3c4";
const MAKER: &str = "c0de0001-0000-4000-8000-00000000aaaa";
const LATER: &str = "c0de0002-0000-4000-8000-00000000bbbb";
const LOOKALIKE: &str = "c0de0003-0000-4000-8000-00000000cccc";
const WORK: &str = "c0de0004-0000-4000-8000-00000000dddd";
const MENTIONED: &str = "that commit 1a2b3c4 was reverted later";

fn run_envai_in(world: &World, cwd: &Path, args: &[&str], path: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", path)
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_SYSTEM", "/dev/null"),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn run_envai(world: &World, cwd: &Path, args: &[&str]) -> Output {
    run_envai_in(world, cwd, args, "/usr/bin:/bin")
}

fn stdout_of(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr_of(out: &Output) -> String {
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn write_account(world: &World, profile_rel: &str, email: &str) {
    let json = json!({ "oauthAccount": { "emailAddress": email } }).to_string();
    match profile_rel {
        ".claude" => {
            world.write(".claude/.keep", "");
            world.write(".claude.json", &json);
        }
        _ => {
            world.write(&format!("{profile_rel}/.claude.json"), &json);
        }
    }
}

fn stamp(minute: u32) -> String {
    format!("2026-12-05T09:{minute:02}:00Z")
}

fn said(kind: &str, minute: u32, text: &str) -> String {
    match kind {
        "user" => json!({ "type": "user", "timestamp": stamp(minute),
            "message": { "content": text } }),
        _ => json!({ "type": "assistant", "timestamp": stamp(minute),
            "message": { "content": [{ "type": "text", "text": text }] } }),
    }
    .to_string()
}

/// A Bash call and what it printed, as two lines of a transcript.
fn ran(minute: u32, id: &str, command: &str, output: &str) -> Vec<String> {
    vec![
        json!({ "type": "assistant", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command } }
        ] } })
        .to_string(),
        json!({ "type": "user", "timestamp": stamp(minute), "message": { "content": [
            { "type": "tool_result", "tool_use_id": id, "content": output }
        ] } })
        .to_string(),
    ]
}

fn write(world: &World, profile_rel: &str, slug: &str, id: &str, lines: &[String]) -> PathBuf {
    let path = world.write(
        &format!("{profile_rel}/projects/{slug}/{id}.jsonl"),
        &(lines.join("\n") + "\n"),
    );
    age(&path, 30);
    path
}

/// The maker (six entries before the commit line, one of them with a secret),
/// a later mention, a session that only holds look-alikes, and another
/// account's session that names the commit.
fn fixture() -> (World, PathBuf) {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    let slug = talks::slug(&app);
    let mut maker = vec![
        said("user", 1, "step one of the maker"),
        said("user", 2, &format!("why: the cache key {SECRET} leaks")),
        said("assistant", 3, "plan: rotate the key"),
        said("user", 4, "go on"),
        said("assistant", 5, "committing it now"),
    ];
    maker.extend(ran(
        6,
        "toolu_1",
        "git commit -m 'Fix the thing'",
        "hook ok\n[main 1a2b3c4] Fix the thing\n 1 file changed",
    ));
    maker.push(said("assistant", 7, "done after the commit"));
    write(&world, ".claude", &slug, MAKER, &maker);
    write(
        &world,
        ".claude",
        &slug,
        LATER,
        &[said("assistant", 30, MENTIONED)],
    );
    write(
        &world,
        ".claude",
        &slug,
        LOOKALIKE,
        &[
            said("user", 1, "see 1a2b3c4d9 and x1a2b3c4 and 1a2b3c4_more"),
            said("assistant", 2, "and 1a2b3c is six characters"),
        ],
    );
    write(
        &world,
        ".claude-work",
        &slug,
        WORK,
        &[said("user", 1, "work account names 1a2b3c4 too")],
    );
    (world, app)
}

#[test]
fn a_hash_that_is_not_seven_to_forty_hex_digits_is_refused_in_one_line() {
    let (world, app) = fixture();
    for odd in ["1a2b3c", "zzzzzzz", &"a".repeat(41), "1a2b3c4 ", ""] {
        let err = stderr_of(&run_envai(&world, &app, &["recall", "--commit", odd]));
        assert_eq!(
            err.trim(),
            "✗ a commit is 7 to 40 hexadecimal digits of its hash",
            "{odd:?}"
        );
    }
    for taken in [SHORT, &"A".repeat(40)] {
        stdout_of(&run_envai(&world, &app, &["recall", "--commit", taken]));
    }
}

#[test]
fn words_a_session_or_show_with_commit_are_refused() {
    let (world, app) = fixture();
    for extra in [
        vec!["cache"],
        vec!["--session", MAKER],
        vec!["--show", "c0de0001#1"],
    ] {
        let mut args = vec!["recall", "--commit", SHORT];
        args.extend(extra);
        let err = stderr_of(&run_envai(&world, &app, &args));
        assert_eq!(
            err.trim(),
            "✗ --commit stands alone: no words, no --session, no --show"
        );
    }
}

#[test]
fn the_maker_comes_first_with_three_entries_before_it_then_the_other_mentions() {
    let (world, app) = fixture();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        format!("commit {SHORT} made at c0de0001#6 (the entries before it, then it):")
    );
    assert!(
        lines[1].starts_with("c0de0001  #3  2026-12-05 09:03  assistant  plan: rotate"),
        "{out}"
    );
    assert!(lines[2].starts_with("c0de0001  #4  2026-12-05 09:04  user  go on"));
    assert!(lines[3].starts_with("c0de0001  #5  2026-12-05 09:05  assistant  committing"));
    assert!(
        lines[4].starts_with("c0de0001  #6  2026-12-05 09:06  Bash  ")
            && lines[4].contains("[main 1a2b3c4] Fix the thing"),
        "{out}"
    );
    assert_eq!(lines[5], "other mentions, newest first:");
    assert!(
        lines[6].starts_with("c0de0002  #1  2026-12-05 09:30  assistant  that commit 1a2b3c4"),
        "{out}"
    );
    assert_eq!(
        lines[7],
        "envai recall --show <address>#<n> prints an entry whole."
    );
    assert_eq!(lines.len(), 8, "{out}");
    assert!(
        !out.contains("c0de0003") && !out.contains("work account"),
        "look-alikes and another account stay out: {out}"
    );
    for address in ["c0de0001#6", "c0de0002#1"] {
        let shown = stdout_of(&run_envai(&world, &app, &["recall", "--show", address]));
        assert!(shown.starts_with(&address[..8]), "{shown}");
    }
    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "c0de0001#6"],
    ));
    assert!(shown.contains("hook ok\n[main 1a2b3c4] Fix the thing"));
}

#[test]
fn the_entry_before_the_maker_is_shown_masked_and_only_three_of_them() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let mut early = vec![said("user", 1, &format!("keep this {SECRET} out"))];
    early.extend(ran(2, "t1", "git commit -m x", "[main 1a2b3c4] x"));
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(&path, early.join("\n") + "\n").unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("c0de0001  #1  2026-12-05 09:01  user  keep this [masked] out"));
    assert!(out.contains("made at c0de0001#2"), "{out}");
    assert!(!out.contains(SECRET), "{out}");

    let (world, app) = fixture();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        !out.contains("#1  2026-12-05 09:01  user  step one"),
        "{out}"
    );
    assert!(!out.contains("#2  "), "only three come before it: {out}");
}

#[test]
fn a_secret_in_a_listed_entry_is_masked() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{LATER}.jsonl"));
    fs::write(
        &path,
        said(
            "assistant",
            30,
            &format!("1a2b3c4 key {SECRET} DB_PASSWORD=hunter2pass"),
        ) + "\n",
    )
    .unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("1a2b3c4 key [masked]"), "{out}");
    assert!(
        !out.contains(SECRET) && !out.contains("hunter2pass"),
        "{out}"
    );
}

#[test]
fn a_commit_line_in_a_message_is_a_mention_not_the_maker() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(
        &path,
        said("assistant", 6, "it printed [main 1a2b3c4] Fix the thing") + "\n",
    )
    .unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        out.starts_with(&format!(
            "commit {SHORT} first seen at c0de0001#1 (the entries before it, then it):\n"
        )),
        "the oldest mention, not a maker: {out}"
    );
    assert!(!out.contains(" made at "), "{out}");
    assert!(
        out.contains("other mentions, newest first:\nc0de0002  #1"),
        "{out}"
    );
}

#[test]
fn a_first_seen_mention_carries_the_three_entries_before_it() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let mut lines: Vec<String> = (1..=4)
        .map(|n| said("user", n, &format!("lead {n}")))
        .collect();
    lines.extend(ran(5, "t1", "git commit -q -m x", ""));
    lines.push(said("assistant", 6, "committed 1a2b3c4 quietly"));
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    let seen: Vec<&str> = out.lines().take(5).collect();
    assert!(
        seen[0].starts_with(&format!("commit {SHORT} first seen at c0de0001#6")),
        "{out}"
    );
    assert!(
        seen[1].contains("#3 ") && seen[2].contains("#4 ") && seen[3].contains("#5 "),
        "{out}"
    );
    assert!(
        seen[4].contains("#6 ") && seen[4].contains("committed 1a2b3c4 quietly"),
        "{out}"
    );
}

#[test]
fn the_limit_caps_the_other_mentions_newest_first() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    for (n, id) in ["c0de0005", "c0de0006"].iter().enumerate() {
        let id = format!("{id}-0000-4000-8000-00000000eeee");
        write(
            &world,
            ".claude",
            &slug,
            &id,
            &[said("user", 40 + n as u32, "again 1a2b3c4 here")],
        );
    }
    let out = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", SHORT, "--limit", "2"],
    ));
    let mentions: Vec<&str> = out
        .lines()
        .skip_while(|l| !l.starts_with("other mentions"))
        .skip(1)
        .filter(|l| l.starts_with("c0de"))
        .collect();
    assert_eq!(mentions.len(), 2, "{out}");
    assert!(
        mentions[0].starts_with("c0de0006") && mentions[1].starts_with("c0de0005"),
        "{out}"
    );
}

#[test]
fn a_session_of_another_account_is_found_only_by_its_own_account() {
    let (world, app) = fixture();
    let work = world.home.join(".claude-work");
    let out = Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(["recall", "--commit", SHORT])
        .current_dir(&app)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
            ("CLAUDE_CONFIG_DIR", work.to_str().unwrap()),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let out = stdout_of(&out);
    assert!(out.contains("work account names 1a2b3c4"), "{out}");
    assert!(
        !out.contains("c0de0001") && !out.contains("c0de0002"),
        "{out}"
    );
}

#[test]
fn another_folder_is_read_only_with_everywhere() {
    let (world, app) = fixture();
    write(
        &world,
        ".claude",
        "-elsewhere",
        "c0de0007-0000-4000-8000-00000000ffff",
        &[said("user", 1, "elsewhere 1a2b3c4")],
    );
    let here = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(!here.contains("c0de0007"), "{here}");
    let all = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", SHORT, "--everywhere"],
    ));
    assert!(all.contains("c0de0007"), "{all}");
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

#[test]
fn inside_a_repository_a_prefix_is_resolved_to_the_full_hash_outside_it_is_used_as_is() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    git(&app, &["init", "-q", "-b", "main"]);
    fs::write(app.join("a.txt"), "a").unwrap();
    git(&app, &["add", "a.txt"]);
    git(&app, &["commit", "-q", "-m", "first"]);
    let full = git(&app, &["rev-parse", "HEAD"]);
    assert_eq!(full.len(), 40);
    let slug = talks::slug(&app);
    let mut lines = ran(
        1,
        "t1",
        "git commit -m first",
        &format!("[main {}] first", &full[..12]),
    );
    lines.push(said("assistant", 2, &format!("the full hash is {full}")));
    write(&world, ".claude", &slug, MAKER, &lines);
    let seven = &full[..7];

    let inside = stdout_of(&run_envai(&world, &app, &["recall", "--commit", seven]));
    assert!(
        inside.starts_with(&format!("commit {full} made at c0de0001#1")),
        "{inside}"
    );
    assert!(inside.contains("the full hash is"), "{inside}");

    let outside = world.home.join("elsewhere");
    fs::create_dir_all(&outside).unwrap();
    let slug = talks::slug(&outside);
    write(&world, ".claude", &slug, LATER, &lines);
    let out = stdout_of(&run_envai(&world, &outside, &["recall", "--commit", seven]));
    assert!(
        out.contains(&format!("commit {seven}: no entry names it")),
        "twelve characters are not the seven given: {out}"
    );
    assert!(!out.contains("the full hash is"), "{out}");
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
        &talks::slug(&app),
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
    let slug = talks::slug(&app);
    let mut lines = vec![said("user", 1, "we meant 1a2b3c4 to fix the key")];
    lines.extend(ran(2, "t1", "git commit -m x", "[main 1a2b3c4] x"));
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert_eq!(out.matches("c0de0001  #1  ").count(), 1, "{out}");
}

#[test]
fn the_oldest_commit_line_is_the_maker_and_a_later_one_is_a_mention() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    write(
        &world,
        ".claude",
        &slug,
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

const WIDENED: &str = "nothing in this folder's sessions; searched all of this account's folders";

fn elsewhere(world: &World) {
    write(
        world,
        ".claude",
        "-elsewhere",
        "c0de0009-0000-4000-8000-00000000ffff",
        &ran(1, "t1", "git commit -m x", "[main 1a2b3c4] x"),
    );
}

#[test]
fn when_this_folder_names_nothing_the_accounts_other_folders_are_read_and_it_says_so() {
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
    assert_eq!(out.lines().next(), Some(WIDENED), "{out}");
    assert!(out.contains("made at c0de0009#1"), "{out}");
    assert!(
        !out.contains("work account"),
        "never another account: {out}"
    );

    let none = stdout_of(&run_envai(&world, &app, &["recall", "--commit", "abcdef0"]));
    assert!(
        none.contains(WIDENED) && none.contains("no entry names it"),
        "{none}"
    );
}

#[test]
fn a_folder_that_names_the_commit_is_not_widened() {
    let (world, app) = fixture();
    elsewhere(&world);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(!out.contains(WIDENED) && !out.contains("c0de0009"), "{out}");
}

#[test]
fn everywhere_given_there_is_no_second_pass() {
    let (world, app) = fixture();
    let out = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", "abcdef0", "--everywhere"],
    ));
    assert!(!out.contains(WIDENED), "{out}");
}
