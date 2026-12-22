//! `envai recall` over Antigravity transcripts end to end: a hit in this
//! folder, another folder only with `--everywhere`, `--show` of a shell
//! call with its output masked, a conversation by its id for `--session`
//! and `envai handoff`, and no Antigravity home for a profile that is not
//! the usual one. Fixtures are synthetic; the folder is written to
//! the conversation's database the way Antigravity keeps it.
#![cfg(target_os = "macos")]
mod support;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};
use support::*;

const SECRET: &str = concat!("ghp_", "0123456789abcdefABCDEF0123456789abcd");
const HOME: &str = ".gemini/antigravity-cli";

fn run_envai(world: &World, cwd: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .envs(extra_env.iter().copied())
        .stdin(Stdio::null());
    cmd.output().unwrap()
}

fn stderr_of(out: &Output) -> String {
    assert!(
        !out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn stdout_of(out: &Output) -> String {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A length-delimited protobuf field.
fn field(number: u8, body: &[u8]) -> Vec<u8> {
    assert!(body.len() < 128);
    let mut out = vec![(number << 3) | 2, body.len() as u8];
    out.extend_from_slice(body);
    out
}

fn step(index: u32, source: &str, kind: &str, extra: Value) -> String {
    let mut step = json!({ "step_index": index, "source": source, "type": kind,
        "status": "DONE", "created_at": "2026-12-08T10:00:00Z" });
    for (key, value) in extra.as_object().unwrap() {
        step[key] = value.clone();
    }
    step.to_string()
}

/// The whole id of the conversation `write_conversation` writes for `head`.
fn full_id(head: &str) -> String {
    format!("{head}-4e5f-4a6b-8c7d-9e8f7a6b5c4d")
}

/// A conversation whose id starts `head` (8 hex digits), run in `cwd`.
fn write_conversation(world: &World, head: &str, cwd: &Path, words: &str) {
    let id = full_id(head);
    let lines = [
        step(
            0,
            "USER_EXPLICIT",
            "USER_INPUT",
            json!({ "content":
            format!("<USER_REQUEST>\n{words}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\nlocal time\n</ADDITIONAL_METADATA>") }),
        ),
        step(
            1,
            "MODEL",
            "PLANNER_RESPONSE",
            json!({ "content": "on it", "tool_calls": [
            { "name": "run_command", "args": { "CommandLine": format!("echo {words} {SECRET}"),
                "toolSummary": "Say the words" } }
        ] }),
        ),
        step(
            2,
            "MODEL",
            "RUN_COMMAND",
            json!({ "content": format!("{words} {SECRET}") }),
        ),
    ];
    world.write(
        &format!("{HOME}/brain/{id}/.system_generated/logs/transcript.jsonl"),
        &lines.join("\n"),
    );
    let uri = format!("file://{}", cwd.display()).replace(' ', "%20");
    let blob = field(1, &field(2, uri.as_bytes()));
    let hex: String = blob.iter().map(|b| format!("{b:02X}")).collect();
    let db = world.write(&format!("{HOME}/conversations/{id}.db"), "");
    let sql = format!(
        "create table trajectory_metadata_blob(id text, data blob); \
         insert into trajectory_metadata_blob values ('{id}', X'{hex}');"
    );
    let made = Command::new("/usr/bin/sqlite3")
        .arg(&db)
        .arg(sql)
        .status()
        .unwrap();
    assert!(made.success());
}

#[test]
fn a_conversation_in_this_folder_is_found_and_shown_with_its_command_masked() {
    let world = World::new();
    let app = world.root().join("my app");
    std::fs::create_dir(&app).unwrap();
    write_account(&world, ".claude", "alice@example.com");
    write_conversation(&world, "0a1b2c3d", &app, "amberkettle");

    let stdout = stdout_of(&run_envai(&world, &app, &["recall", "amberkettle"], &[]));
    let (searched, hits) = stdout.split_once('\n').unwrap();
    assert!(searched.contains("(Antigravity)"), "{searched}");
    assert!(hits.contains("0a1b2c3d antigravity  #1"), "{hits}");
    assert!(!stdout.contains(SECRET), "{stdout}");

    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "0a1b2c3d#1-3"],
        &[],
    ));
    assert!(
        shown.contains("0a1b2c3d antigravity  #1  2026-12-08 10:00  user\namberkettle\n"),
        "{shown}"
    );
    assert!(shown.contains("description: Say the words"), "{shown}");
    assert!(
        shown.contains("command: echo amberkettle [masked]"),
        "{shown}"
    );
    assert!(shown.contains("output:\namberkettle [masked]"), "{shown}");
    assert!(!shown.contains("ADDITIONAL_METADATA") && !shown.contains("local time"));
    assert!(!shown.contains(SECRET), "{shown}");
}

#[test]
fn a_database_that_cannot_be_read_hides_its_conversation_only_that_time() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_conversation(&world, "5a1b2c3d", &app, "latekettle");
    let db = format!("{HOME}/conversations/{}.db", full_id("5a1b2c3d"));
    let db = world.home.join(db);
    let whole = std::fs::read(&db).unwrap();
    let found = || {
        let told = run_envai(&world, &app, &["recall", "latekettle"], &[]);
        stdout_of(&told).contains("5a1b2c3d")
    };
    std::fs::write(&db, "no database at all, only text").unwrap();
    assert!(!found());
    std::fs::write(&db, whole).unwrap();
    assert!(found(), "the transcript itself did not change");
    std::fs::remove_file(&db).unwrap();
    assert!(found(), "then remembered");
}

#[test]
fn a_conversation_in_another_folder_needs_everywhere() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_conversation(
        &world,
        "1a1b2c3d",
        &world.home.join("other place"),
        "farkettle",
    );

    let stdout = stdout_of(&run_envai(&world, &app, &["recall", "farkettle"], &[]));
    assert!(!stdout.contains("1a1b2c3d"), "{stdout}");
    let stdout = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--everywhere", "farkettle"],
        &[],
    ));
    assert!(stdout.contains("1a1b2c3d antigravity"), "{stdout}");
}

#[test]
fn another_profile_never_reads_antigravity() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    write_conversation(&world, "2a1b2c3d", &app, "hidkettle");
    let work = world.home.join(".claude-work");
    let as_work = [("CLAUDE_CONFIG_DIR", work.to_str().unwrap())];

    let stdout = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--everywhere", "hidkettle"],
        &as_work,
    ));
    assert!(!stdout.contains("2a1b2c3d"), "{stdout}");
    assert!(!stdout.contains("Antigravity"), "{stdout}");
    let out = run_envai(&world, &app, &["recall", "--show", "2a1b2c3d#1"], &as_work);
    assert!(!out.status.success(), "--show crossed the account boundary");
    for asked in ["2a1b2c3d".to_owned(), full_id("2a1b2c3d")] {
        let err = stderr_of(&run_envai(
            &world,
            &app,
            &["recall", "--session", &asked],
            &as_work,
        ));
        assert!(err.contains(&format!("no session {asked}")), "{err}");
        let err = stderr_of(&run_envai(&world, &app, &["handoff", &asked], &as_work));
        assert!(err.contains(&format!("no session {asked}")), "{err}");
    }
}

#[test]
fn a_conversation_is_found_by_its_shown_or_whole_id_and_a_shared_prefix_lists_them() {
    let world = World::new();
    let app = world.root().join("my app");
    std::fs::create_dir(&app).unwrap();
    write_account(&world, ".claude", "alice@example.com");
    write_conversation(&world, "3a1b2c3d", &app, "idkettle");
    write_conversation(&world, "3a1b2c3e", &app, "twinkettle");

    for asked in ["3a1b2c3d".to_owned(), full_id("3a1b2c3d")] {
        let listed = stdout_of(&run_envai(
            &world,
            &app,
            &["recall", "--session", &asked],
            &[],
        ));
        assert!(listed.contains("3a1b2c3d antigravity"), "{listed}");
        assert!(
            listed.contains("idkettle") && !listed.contains("twinkettle"),
            "{listed}"
        );
        assert!(!listed.contains(SECRET), "{listed}");

        let packet = stdout_of(&run_envai(&world, &app, &["handoff", &asked], &[]));
        assert!(
            packet.starts_with(&format!(
                "# Handoff: session {} antigravity\n",
                full_id("3a1b2c3d")
            )),
            "{packet}"
        );
        assert!(packet.contains("> idkettle"), "{packet}");
        assert!(!packet.contains("It ran in"), "this folder's own: {packet}");
    }

    // From another checkout the packet names the conversation's own folder.
    let other = world.home.join("other");
    std::fs::create_dir_all(other.join(".git")).unwrap();
    let packet = stdout_of(&run_envai(
        &world,
        &other,
        &["handoff", "3a1b2c3d", "--everywhere"],
        &[],
    ));
    assert!(
        packet.contains("It ran in `~/work/app/my app`, not in `~/other` where"),
        "{packet}"
    );

    for command in [
        &["recall", "--session", "3a1b2c"][..],
        &["handoff", "3a1b2c"],
    ] {
        let err = stderr_of(&run_envai(&world, &app, command, &[]));
        assert!(err.contains("3a1b2c starts 2 session ids"), "{err}");
        for id in [full_id("3a1b2c3d"), full_id("3a1b2c3e")] {
            assert!(err.contains(&format!("{id}  antigravity  ")), "{err}");
        }
    }
}
