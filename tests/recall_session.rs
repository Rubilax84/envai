//! `envai recall --session`: one session's latest entries by its id or a
//! prefix, its subagents under it, masked, addressed for `--show`, within
//! the account boundary and reading the session's own files only.
//! Fixtures are synthetic.
mod codex_rollouts;
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use codex_rollouts::{age, write_rollout};
use envai::core::recall::session::{self, Homes, Lookup, PREFIX_MIN};
use envai::core::talks;
use serde_json::json;
use support::*;

const SECRET: &str = concat!("sk-ant-", "0123456789abcdef9999");
const MAIN: &str = "5e55a0b1-0000-4000-8000-00000000aaaa";
const NEIGHBOUR: &str = "5e55a0b2-0000-4000-8000-00000000bbbb";
const WORK: &str = "70b0c0d0-0000-4000-8000-00000000cccc";
const CODEX_ID: &str = "01a24308-8695-7471-b694-ec0bcafe0001";

fn run_envai(world: &World, cwd: &Path, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
        ])
        .stdin(Stdio::null());
    cmd.output().unwrap()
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

fn said(kind: &str, minute: u32, text: &str) -> String {
    let ts = format!("2026-12-05T09:{minute:02}:00Z");
    match kind {
        "user" => json!({ "type": "user", "timestamp": ts, "message": { "content": text } }),
        _ => json!({ "type": "assistant", "timestamp": ts,
            "message": { "content": [{ "type": "text", "text": text }] } }),
    }
    .to_string()
}

/// A transcript at `rel` of a session of `profile_rel` that ran in `folder`.
fn write(world: &World, profile_rel: &str, folder: &Path, rel: &str, lines: &[String]) -> PathBuf {
    let slug = talks::slug(folder);
    let path = world.write(
        &format!("{profile_rel}/projects/{slug}/{rel}"),
        &in_folder(folder, lines),
    );
    age(&path, 30);
    path
}

/// A personal profile and a work one on another account: the main session
/// of twelve entries with a subagent, a neighbour that shares its first
/// five characters, and a session in the work profile only.
struct Fixture {
    world: World,
    app: PathBuf,
    neighbour: PathBuf,
}

fn fixture() -> Fixture {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");
    let mut lines: Vec<String> = (1..=11)
        .map(|n| said("user", n, &format!("step {n:02} of the main session")))
        .collect();
    lines.push(said(
        "assistant",
        20,
        &format!("the last word, key {SECRET} DB_PASSWORD=hunter2pass"),
    ));
    write(&world, ".claude", &app, &format!("{MAIN}.jsonl"), &lines);
    write(
        &world,
        ".claude",
        &app,
        &format!("{MAIN}/subagents/agent-a0b1c2d39999.jsonl"),
        &[said("user", 15, "the subagent looked at cobalt")],
    );
    let neighbour = write(
        &world,
        ".claude",
        Path::new("/elsewhere"),
        &format!("{NEIGHBOUR}.jsonl"),
        &[said("user", 1, "the neighbour's words")],
    );
    write(
        &world,
        ".claude-work",
        &app,
        &format!("{WORK}.jsonl"),
        &[said("user", 1, "work only words")],
    );
    Fixture {
        world,
        app,
        neighbour,
    }
}

#[test]
fn a_whole_id_lists_the_latest_entries_newest_last_with_its_subagent_masked() {
    let f = fixture();
    let out = stdout_of(&run_envai(&f.world, &f.app, &["recall", "--session", MAIN]));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        format!(
            "session {MAIN} · {} · the last 10 of 13 entries",
            talks::slug(&f.app)
        )
    );
    assert_eq!(lines.len(), 12, "{out}");
    assert!(
        lines[1].starts_with("5e55a0b1  #4  2026-12-05 09:04  user  step 04"),
        "{out}"
    );
    assert!(
        lines[9].starts_with("5e55a0b1:a0b1c2d3  #1  2026-12-05 09:15  user  the subagent"),
        "the subagent's entry in its time: {out}"
    );
    assert!(
        lines[10].starts_with("5e55a0b1  #12  2026-12-05 09:20  assistant  the last word"),
        "newest last: {out}"
    );
    assert!(lines[10].contains("[masked]"), "{out}");
    assert!(
        !out.contains(SECRET) && !out.contains("hunter2pass"),
        "{out}"
    );
    assert_eq!(
        lines[11],
        "envai recall --show <address>#<n> prints an entry whole."
    );
    assert!(
        !out.contains("neighbour") && !out.contains("work only"),
        "{out}"
    );

    let limited = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", MAIN, "--limit", "2"],
    ));
    assert!(limited.starts_with(&format!("session {MAIN} · ")));
    assert!(limited.contains("the last 2 of 13 entries"), "{limited}");
    assert_eq!(limited.lines().count(), 4, "{limited}");

    for address in ["5e55a0b1#12", "5e55a0b1:a0b1c2d3#1"] {
        let shown = stdout_of(&run_envai(&f.world, &f.app, &["recall", "--show", address]));
        let (_, shown) = shown.split_once('\n').unwrap();
        assert!(
            shown.starts_with(address.split('#').next().unwrap()),
            "{shown}"
        );
    }
    let shown = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--show", "5e55a0b1#12"],
    ));
    assert!(shown.contains("the last word, key [masked]"), "{shown}");
    assert!(!shown.contains(SECRET), "{shown}");
}

#[test]
fn a_unique_prefix_finds_the_session_and_an_ambiguous_one_lists_the_candidates() {
    let f = fixture();
    let out = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a0b1"],
    ));
    assert!(out.starts_with(&format!("session {MAIN} · ")), "{out}");
    let out = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a0b2", "--everywhere"],
    ));
    assert!(
        out.starts_with(&format!(
            "session {NEIGHBOUR} · -elsewhere · the last 1 of 1"
        )),
        "{out}"
    );

    // Without --everywhere the neighbour's folder is as if it held nothing.
    let err = stderr_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", NEIGHBOUR],
    ));
    assert!(err.contains(&format!("no session {NEIGHBOUR}")), "{err}");
    assert!(
        err.contains("--everywhere") && !err.contains("-elsewhere"),
        "{err}"
    );
    let here = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a0"],
    ));
    assert!(here.starts_with(&format!("session {MAIN} · ")), "{here}");

    let err = stderr_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a0", "--everywhere"],
    ));
    assert!(
        err.contains("5e55a0 starts 2 session ids; give more of the one you mean:"),
        "{err}"
    );
    let slug = talks::slug(&f.app);
    assert!(err.contains(&format!("{MAIN}  {slug}  2026-")), "{err}");
    assert!(
        err.contains(&format!("{NEIGHBOUR}  -elsewhere  2026-")),
        "{err}"
    );
    assert!(!err.contains("step 01"), "no entries listed: {err}");

    let err = stderr_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a"],
    ));
    assert!(
        err.contains(&format!("give at least {PREFIX_MIN} characters")),
        "{err}"
    );
    for odd in ["../5e55a0b1", "5e55a0b1 x", "5e55a0b1/x"] {
        let err = stderr_of(&run_envai(&f.world, &f.app, &["recall", "--session", odd]));
        assert!(err.contains("letters, digits"), "{odd}: {err}");
    }
}

#[test]
fn another_accounts_session_answers_exactly_as_one_that_does_not_exist() {
    let f = fixture();
    let answer = |id: &str| {
        stderr_of(&run_envai(&f.world, &f.app, &["recall", "--session", id])).replace(id, "<id>")
    };
    let unknown = answer("ffffffff-0000-4000-8000-00000000ffff");
    assert!(
        unknown.contains("no session <id> in this account's transcripts"),
        "{unknown}"
    );
    assert_eq!(answer(WORK), unknown);
    assert_eq!(answer(&WORK[..PREFIX_MIN]), answer("ffffff"));
    let work = f.world.home.join(".claude-work");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    let out = cmd
        .args(["recall", "--session", WORK])
        .current_dir(&f.app)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", f.world.home.to_str().unwrap()),
            ("CLAUDE_CONFIG_DIR", work.to_str().unwrap()),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(
        stdout_of(&out).contains("work only words"),
        "its own account finds it"
    );
}

#[cfg(unix)]
#[test]
fn only_the_sessions_own_files_are_opened() {
    use std::os::unix::fs::PermissionsExt;
    let f = fixture();
    fs::set_permissions(&f.neighbour, fs::Permissions::from_mode(0o000)).unwrap();
    let out = stdout_of(&run_envai(&f.world, &f.app, &["recall", "--session", MAIN]));
    assert!(out.contains("the last word"), "{out}");
    let err = stderr_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", "5e55a0", "--everywhere"],
    ));
    assert!(err.contains(NEIGHBOUR), "named by its name alone: {err}");
    let out = run_envai(&f.world, &f.app, &["recall", "--session", NEIGHBOUR]);
    assert!(
        !out.status.success(),
        "the fixture: an unreadable file fails when opened"
    );

    let profiles = vec![f.world.home.join(".claude")];
    let homes = Homes {
        claude: &profiles,
        ..Homes::default()
    };
    let Lookup::Found(found) = session::find(homes, MAIN, None).unwrap() else {
        panic!("not found");
    };
    let files: Vec<String> = found
        .transcripts
        .iter()
        .map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        files,
        [
            format!("{MAIN}.jsonl"),
            "agent-a0b1c2d39999.jsonl".to_owned()
        ]
    );
    assert_eq!(
        session::find(homes, WORK, None).unwrap(),
        Lookup::Missing,
        "a profile not given is not looked in"
    );
}

#[test]
fn with_words_only_that_session_is_searched() {
    let f = fixture();
    let out = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", MAIN, "cobalt"],
    ));
    assert!(out.contains("5e55a0b1:a0b1c2d3  #1"), "{out}");
    let out = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", MAIN, "neighbour's"],
    ));
    assert!(
        out.contains("nothing found"),
        "another session is not searched: {out}"
    );
    let everywhere = stdout_of(&run_envai(
        &f.world,
        &f.app,
        &["recall", "--everywhere", "neighbour's"],
    ));
    assert!(
        everywhere.contains("5e55a0b2"),
        "the words are there: {everywhere}"
    );
    let out = run_envai(
        &f.world,
        &f.app,
        &["recall", "--session", MAIN, "--show", "5e55a0b1#1"],
    );
    assert!(
        !out.status.success(),
        "--session and --show do not go together"
    );
}

#[test]
fn a_codex_session_is_found_by_the_id_its_rollout_is_named_after() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_rollout(
        &world,
        ".codex",
        "cafe0001",
        &app,
        &format!("codex words {SECRET}"),
    );
    write_rollout(&world, ".codex", "cafe0002", &app, "another codex session");
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--session", CODEX_ID]));
    assert!(
        out.starts_with(&format!("session {CODEX_ID} · codex · the last 1 of 1")),
        "{out}"
    );
    assert!(out.contains("cafe0001 codex  #1"), "{out}");
    assert!(
        out.contains("codex words [masked]") && !out.contains(SECRET),
        "{out}"
    );
    let err = stderr_of(&run_envai(
        &world,
        &app,
        &["recall", "--session", "01a24308"],
    ));
    assert!(err.contains("starts 2 session ids"), "{err}");
    assert!(err.contains(&format!("{CODEX_ID}  codex  ")), "{err}");
    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "cafe0001#1"],
    ));
    assert!(shown.contains("codex words [masked]"), "{shown}");
}

const TWIN_ONE: &str = "abcdef01-1111-4000-8000-000000000001";
const TWIN_TWO: &str = "abcdef01-2222-4000-8000-000000000002";

/// Two sessions whose ids start alike, the first with two compacting
/// subagents: every listing gives each an address of its own, and an
/// address printed before they grew names them all instead of the first.
#[test]
fn addresses_that_collide_grow_apart_and_an_old_one_lists_what_it_names() {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write(
        &world,
        ".claude",
        &app,
        &format!("{TWIN_ONE}.jsonl"),
        &[said("user", 1, "zircon main one")],
    );
    write(
        &world,
        ".claude",
        &app,
        &format!("{TWIN_TWO}.jsonl"),
        &[said("user", 2, "zircon main two")],
    );
    for (agent, minute, word) in [("1111aaaa", 3, "one"), ("3333cccc", 4, "two")] {
        let rel = format!("{TWIN_ONE}/subagents/agent-acompact-{agent}.jsonl");
        write(
            &world,
            ".claude",
            &app,
            &rel,
            &[said("user", minute, &format!("compact {word}"))],
        );
    }

    let hits = stdout_of(&run_envai(&world, &app, &["recall", "zircon"]));
    assert!(
        hits.contains("abcdef01-1  #1") && hits.contains("abcdef01-2  #1"),
        "{hits}"
    );
    let hits = stdout_of(&run_envai(&world, &app, &["recall", "compact"]));
    assert!(hits.contains("abcdef01-1:acompact-1  #1"), "{hits}");
    assert!(hits.contains("abcdef01-1:acompact-3  #1"), "{hits}");
    let listed = stdout_of(&run_envai(&world, &app, &["recall", "--session", TWIN_ONE]));
    assert!(listed.contains("abcdef01-1:acompact-3  #1"), "{listed}");

    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "abcdef01-1:acompact-3#1"],
    ));
    assert!(
        shown.contains("compact two") && !shown.contains("compact one"),
        "{shown}"
    );
    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "abcdef01-2#1"],
    ));
    assert!(shown.contains("zircon main two"), "{shown}");
    for (old, names) in [
        ("abcdef01:acompact#1", "acompact-1"),
        ("abcdef01#1", "abcdef01-2"),
    ] {
        let err = stderr_of(&run_envai(&world, &app, &["recall", "--show", old]));
        assert!(err.contains(&format!("{old} names 2 transcripts")), "{err}");
        assert!(err.contains(names), "{err}");
    }
}
