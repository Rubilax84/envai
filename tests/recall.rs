//! Integration tests for `envai recall`: account boundary, slug and
//! worktree scoping, subagent addresses, `--show`, secret masking in output
//! and cache files, cache invalidation, time budget, and CLI error cases.
mod support;

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, SystemTime};

use envai::core::recall::{
    self, Cache, SearchOptions, render, scoped_profiles, transcripts_in_scope,
};
use envai::core::registry::{Registry, RegistryStore};
use envai::core::talks;
use support::*;

fn run_envai(world: &World, cwd: &Path, args: &[&str], extra_env: &[(&str, &str)]) -> Output {
    let home = world.home.to_str().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
        .stdin(Stdio::null());
    for &(k, v) in extra_env {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}

/// A transcript of `profile_rel` in the project folder of `folder`, its
/// lines recording `folder` unless they name another.
fn write_transcript(
    world: &World,
    profile_rel: &str,
    folder: &Path,
    rel_file: &str,
    minutes_ago: u64,
    lines: &[String],
) -> PathBuf {
    let project_slug = talks::slug(folder);
    let path = world.write(
        &format!("{profile_rel}/projects/{project_slug}/{rel_file}"),
        &in_folder(folder, lines),
    );
    let at = SystemTime::now() - Duration::from_secs(minutes_ago * 60);
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(at)
        .unwrap();
    path
}

/// `line` as Claude writes it, with the folder the session ran in.
fn ran_in(folder: &Path, line: String) -> String {
    let mut value: serde_json::Value = serde_json::from_str(&line).unwrap();
    value["cwd"] = folder.to_string_lossy().into();
    value.to_string()
}

fn user_line(ts: &str, text: &str) -> String {
    serde_json::json!({
        "type": "user",
        "timestamp": ts,
        "message": { "content": text }
    })
    .to_string()
}

fn assistant_line(ts: &str, text: &str) -> String {
    serde_json::json!({
        "type": "assistant",
        "timestamp": ts,
        "message": { "content": [{ "type": "text", "text": text }] }
    })
    .to_string()
}

fn subagent_user_line(ts: &str, text: &str) -> String {
    serde_json::json!({
        "type": "user",
        "isSidechain": true,
        "timestamp": ts,
        "message": { "content": text }
    })
    .to_string()
}

fn bash_lines(ts: &str, id: &str, desc: &str, cmd: &str, output: &str) -> [String; 2] {
    let call = serde_json::json!({
        "type": "assistant",
        "timestamp": ts,
        "message": {
            "content": [{
                "type": "tool_use",
                "id": id,
                "name": "Bash",
                "input": { "description": desc, "command": cmd }
            }]
        }
    })
    .to_string();
    let res = serde_json::json!({
        "type": "user",
        "timestamp": ts,
        "message": {
            "content": [{
                "type": "tool_result",
                "tool_use_id": id,
                "content": output
            }]
        }
    })
    .to_string();
    [call, res]
}

#[test]
fn scope_enforces_account_boundary_config_dir_worktrees_and_everywhere() {
    let world = World::new();
    let app_dir = world.root();
    let other_dir = world.home.join("other/proj");
    fs::create_dir_all(&other_dir).unwrap();

    // Two personal profiles sharing alice@example.com, one work profile bob@corp.example.
    write_account(&world, ".claude", "alice@example.com");
    write_account(&world, ".claude-extra", "alice@example.com");
    write_account(&world, ".claude-work", "bob@corp.example");

    let wt_dir = world.home.join("work/app-wt1");
    let wt_meta = app_dir.join(".git/worktrees/wt1");
    fs::create_dir_all(&wt_meta).unwrap();
    fs::write(
        wt_meta.join("gitdir"),
        format!("{}\n", wt_dir.join(".git").display()),
    )
    .unwrap();
    fs::create_dir_all(&wt_dir).unwrap();
    fs::write(
        wt_dir.join(".git"),
        format!("gitdir: {}\n", wt_meta.display()),
    )
    .unwrap();
    let sibling_dir = world.home.join("work/app-other");

    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "11111111aaaa.jsonl",
        10,
        &[user_line(
            "2026-12-03T10:00:00Z",
            "sharedneedle in main profile",
        )],
    );
    write_transcript(
        &world,
        ".claude-extra",
        &wt_dir,
        "22222222bbbb.jsonl",
        8,
        &[ran_in(
            &wt_dir,
            user_line("2026-12-03T10:05:00Z", "sharedneedle in extra worktree"),
        )],
    );
    write_transcript(
        &world,
        ".claude",
        &sibling_dir,
        "55555555eeee.jsonl",
        5,
        &[ran_in(
            &sibling_dir,
            user_line("2026-12-03T10:12:00Z", "sharedneedle in a sibling"),
        )],
    );
    write_transcript(
        &world,
        ".claude",
        &other_dir,
        "33333333cccc.jsonl",
        6,
        &[user_line(
            "2026-12-03T10:10:00Z",
            "sharedneedle in other project",
        )],
    );
    write_transcript(
        &world,
        ".claude-work",
        &app_dir,
        "44444444dddd.jsonl",
        4,
        &[user_line(
            "2026-12-03T10:15:00Z",
            "sharedneedle secret_work_only",
        )],
    );

    // Default (main = alice): sees main + extra worktree, never work, not other project.
    let out = run_envai(&world, &app_dir, &["recall", "sharedneedle"], &[]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("11111111"), "main hit missing: {stdout}");
    assert!(
        stdout.contains("22222222"),
        "same-email worktree hit missing: {stdout}"
    );
    assert!(
        !stdout.contains("33333333"),
        "other project leaked without --everywhere: {stdout}"
    );
    assert!(
        !stdout.contains("55555555"),
        "a sibling folder is not this folder: {stdout}"
    );
    assert!(!stdout.contains("44444444"), "other email leaked: {stdout}");
    assert!(
        !stdout.contains("secret_work_only"),
        "other email text leaked: {stdout}"
    );

    // With --everywhere: sees other project of alice, still never work.
    let out = run_envai(
        &world,
        &app_dir,
        &["recall", "--everywhere", "sharedneedle"],
        &[],
    );
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("33333333"),
        "other project missing with --everywhere: {stdout}"
    );
    assert!(
        !stdout.contains("44444444"),
        "other email leaked with --everywhere: {stdout}"
    );

    // CLAUDE_CONFIG_DIR selects work profile: sees only work, never alice.
    let work_dir = world.home.join(".claude-work");
    let out = run_envai(
        &world,
        &app_dir,
        &["recall", "sharedneedle"],
        &[("CLAUDE_CONFIG_DIR", work_dir.to_str().unwrap())],
    );
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("44444444"), "work hit missing: {stdout}");
    assert!(
        !stdout.contains("11111111"),
        "personal hit leaked into work: {stdout}"
    );
    assert!(
        !stdout.contains("22222222"),
        "extra personal hit leaked into work: {stdout}"
    );

    // --show cannot cross account boundary.
    let out = run_envai(&world, &app_dir, &["recall", "--show", "44444444#1"], &[]);
    assert!(!out.status.success());
}

/// A `CLAUDE_CONFIG_DIR` that names no known profile speaks for that
/// directory alone, or for the profiles of its own account; it never falls
/// back to the folder's profile, by search, `--show` or `--session`.
/// A first line far past what a line was read for (a pasted log) keeps the
/// folder the session ran in, so a recall from the folder above finds it;
/// a transcript that records no folder is in none, though its slug is the
/// folder's own (`proj.x` and `proj-x` share one).
#[test]
fn a_long_first_line_keeps_its_folder_and_a_colliding_sibling_stays_out() {
    let world = World::new();
    write_account(&world, ".claude", "alice@example.com");
    let parent = world.home.join("work");
    let dotted = parent.join("proj.x");
    let dashed = parent.join("proj-x");
    for dir in [&dotted, &dashed] {
        fs::create_dir_all(dir).unwrap();
    }
    assert_eq!(talks::slug(&dotted), talks::slug(&dashed));
    let pasted = "pasted log line ".repeat(84 * 1024 / 16);
    write_transcript(
        &world,
        ".claude",
        &dotted,
        "11111111aaaa.jsonl",
        5,
        &[user_line(
            "2026-12-03T10:00:00Z",
            &format!("longneedle dotted_marker {pasted}"),
        )],
    );
    world.write(
        &format!(
            ".claude/projects/{}/22222222bbbb.jsonl",
            talks::slug(&dashed)
        ),
        &(user_line("2026-12-03T10:01:00Z", "longneedle unknown_marker") + "\n"),
    );
    let found_in = |folder: &Path| {
        let out = run_envai(&world, folder, &["recall", "longneedle"], &[]);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let markers = ["dotted_marker", "unknown_marker"];
        markers
            .into_iter()
            .filter(|m| stdout.contains(m))
            .collect::<Vec<_>>()
    };
    assert_eq!(found_in(&parent), ["dotted_marker"]);
    assert_eq!(found_in(&dotted), ["dotted_marker"]);
    assert!(found_in(&dashed).is_empty());
    let everywhere = run_envai(
        &world,
        &parent,
        &["recall", "longneedle", "--everywhere"],
        &[],
    );
    assert!(String::from_utf8_lossy(&everywhere.stdout).contains("unknown_marker"));
}

/// One email signs in to a personal organization and to a company's: those
/// are two accounts, and a profile whose organization is unknown shares
/// with none but itself.
#[test]
fn one_email_is_one_account_only_within_one_organization() {
    let world = World::new();
    let app_dir = world.root();
    let email = "someone@example.com";
    let profiles = [
        (".claude", email, Some("personal-org"), "personal_marker"),
        (
            ".claude-twin",
            "Someone@Example.com",
            Some("personal-org"),
            "twin_marker",
        ),
        (".claude-work", email, Some("company-org"), "work_marker"),
        (".claude-bare", email, None, "bare_marker"),
        (".claude-bare2", email, None, "bare2_marker"),
    ];
    for (i, (profile, email, organization, marker)) in profiles.into_iter().enumerate() {
        write_account_in(&world, profile, email, organization);
        write_transcript(
            &world,
            profile,
            &app_dir,
            &format!("{i}{i}{i}{i}{i}{i}{i}{i}aaaa.jsonl"),
            5,
            &[ran_in(
                &app_dir,
                user_line("2026-12-03T10:00:00Z", &format!("orgneedle {marker}")),
            )],
        );
    }
    let found_from = |profile: &str| {
        let dir = world.home.join(profile);
        let config_dir = [("CLAUDE_CONFIG_DIR", dir.to_str().unwrap())];
        let out = run_envai(&world, &app_dir, &["recall", "orgneedle"], &config_dir);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let markers = profiles.iter().map(|(_, _, _, marker)| *marker);
        markers.filter(|m| stdout.contains(m)).collect::<Vec<_>>()
    };
    assert_eq!(found_from(".claude"), ["personal_marker", "twin_marker"]);
    assert_eq!(
        found_from(".claude-twin"),
        ["personal_marker", "twin_marker"]
    );
    assert_eq!(found_from(".claude-work"), ["work_marker"]);
    assert_eq!(found_from(".claude-bare"), ["bare_marker"]);
    assert_eq!(found_from(".claude-bare2"), ["bare2_marker"]);
}

#[test]
fn a_config_dir_that_is_no_known_profile_never_falls_back_to_the_usual_one() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "11111111aaaa.jsonl",
        10,
        &[user_line(
            "2026-12-03T10:00:00Z",
            "dirneedle alice_only_words",
        )],
    );
    let named = |rel: &str| world.home.join(rel).to_str().unwrap().to_owned();
    let run = |dir: &str, args: &[&str]| {
        let out = run_envai(&world, &app_dir, args, &[("CLAUDE_CONFIG_DIR", dir)]);
        String::from_utf8_lossy(&out.stdout).into_owned()
    };

    // A directory that is not there: nothing is searched or shown.
    let missing = named("nowhere");
    for args in [
        &["recall", "dirneedle"][..],
        &["recall", "--show", "11111111#1"],
        &["recall", "--session", "11111111"],
    ] {
        let shown = run(&missing, args);
        assert!(!shown.contains("alice_only_words"), "{args:?}: {shown}");
    }

    // A directory of no known account: searched alone.
    write_transcript(
        &world,
        "elsewhere",
        &app_dir,
        "66666666ffff.jsonl",
        5,
        &[user_line(
            "2026-12-03T10:20:00Z",
            "dirneedle elsewhere_words",
        )],
    );
    let alone = run(&named("elsewhere"), &["recall", "dirneedle"]);
    assert!(alone.contains("66666666"), "its own sessions: {alone}");
    assert!(
        !alone.contains("11111111"),
        "the usual profile leaked: {alone}"
    );

    // A directory of alice's account: alice's profiles and its own.
    write_account(&world, "aliased", "alice@example.com");
    write_transcript(
        &world,
        "aliased",
        &app_dir,
        "77777777abcd.jsonl",
        4,
        &[user_line("2026-12-03T10:30:00Z", "dirneedle aliased_words")],
    );
    let same = run(&named("aliased"), &["recall", "dirneedle"]);
    assert!(same.contains("77777777"), "its own sessions: {same}");
    assert!(same.contains("11111111"), "same account's profile: {same}");
    assert!(
        !same.contains("66666666"),
        "an unknown account leaked: {same}"
    );
}

#[test]
fn subagent_hits_asked_line_show_and_bad_addresses() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");

    let [call, res] = bash_lines(
        "2026-12-03T11:01:00Z",
        "b1",
        "check version 0.3.7",
        "echo RESEND_LIMIT\ncat <<'EOF'\nignored_heredoc_word\nEOF",
        "ok",
    );
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "1a2b3c4dffff.jsonl",
        5,
        &[
            user_line("2026-12-03T11:00:00Z", "please verify release 0.3.7"),
            call,
            res,
            assistant_line("2026-12-03T11:02:00Z", "confirmed zebra_assistant_note"),
        ],
    );
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "1a2b3c4dffff/subagents/agent-a0b1c2d39999.jsonl",
        3,
        &[subagent_user_line(
            "2026-12-03T11:03:00Z",
            "subagent found cobalt_subagent_token",
        )],
    );

    // Assistant hit includes indented `  asked: ...` from preceding user entry.
    let out = run_envai(&world, &app_dir, &["recall", "zebra_assistant_note"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("1a2b3c4d  #3  2026-12-03 11:02  assistant"),
        "{stdout}"
    );
    assert!(
        stdout.contains("  asked: please verify release 0.3.7"),
        "{stdout}"
    );
    assert!(stdout.contains("envai recall --show <address>#<n> prints an entry whole."));

    // Subagent hit is addressed `<session8>:<agent8>` and has no `asked:` (it is a user entry).
    let out = run_envai(&world, &app_dir, &["recall", "cobalt_subagent_token"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("1a2b3c4d:a0b1c2d3  #1  2026-12-03 11:03  user"),
        "{stdout}"
    );
    assert!(!stdout.contains("  asked:"), "{stdout}");

    // A described Bash call is its description (0.3.7): neither its command
    // line (RESEND_LIMIT) nor its heredoc body is kept.
    let out = run_envai(&world, &app_dir, &["recall", "ignored_heredoc_word"], &[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("nothing found"));

    let out = run_envai(&world, &app_dir, &["recall", "0.3.7"], &[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("1a2b3c4d"));

    let out = run_envai(&world, &app_dir, &["recall", "resend_limit"], &[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("nothing found"));

    // --show works for both main and subagent addresses.
    let out = run_envai(
        &world,
        &app_dir,
        &["recall", "--show", "1a2b3c4d#3", "1a2b3c4d:a0b1c2d3#1"],
        &[],
    );
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("confirmed zebra_assistant_note"),
        "{stdout}"
    );
    assert!(
        stdout.contains("subagent found cobalt_subagent_token"),
        "{stdout}"
    );

    // Bad / unknown addresses fail with non-zero exit.
    for bad in ["deadbeef#1", "1a2b3c4d#99", "not-an-address"] {
        let out = run_envai(&world, &app_dir, &["recall", "--show", bad], &[]);
        assert!(!out.status.success(), "expected failure for {bad}");
    }
}

#[test]
fn secrets_never_reach_output_or_cache_and_cache_invalidates_on_change() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");

    let secret = concat!("sk-ant-", "0123456789abcdef9999");
    let path = write_transcript(
        &world,
        ".claude",
        &app_dir,
        "aaaa1111bbbb.jsonl",
        5,
        &[user_line(
            "2026-12-03T12:00:00Z",
            &format!("canary_secret_entry token {secret} and DB_PASSWORD=supersecretpass"),
        )],
    );

    let out = run_envai(&world, &app_dir, &["recall", "canary_secret_entry"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[masked]"), "{stdout}");
    assert!(
        !stdout.contains(secret),
        "secret leaked in snippet: {stdout}"
    );
    assert!(
        !stdout.contains("supersecretpass"),
        "password leaked in snippet: {stdout}"
    );

    // Check `--show` masks secrets too.
    let out = run_envai(&world, &app_dir, &["recall", "--show", "aaaa1111#1"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("[masked]"));
    assert!(!stdout.contains(secret));
    assert!(!stdout.contains("supersecretpass"));

    // Read the cache file back and verify no secret bytes exist in it.
    let cache = Cache::new(world.paths.recall_cache_dir());
    let cache_file = cache.file_for(&path);
    assert!(
        cache_file.is_file(),
        "cache file should be created at {}",
        cache_file.display()
    );
    let cache_bytes = fs::read(&cache_file).unwrap();
    let cache_lossy = String::from_utf8_lossy(&cache_bytes);
    assert!(!cache_lossy.contains(secret));
    assert!(!cache_lossy.contains("supersecretpass"));

    // Second run uses cache; modifying length or mtime triggers a re-read.
    let out = run_envai(&world, &app_dir, &["recall", "canary_secret_entry"], &[]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("aaaa1111"));

    // Append a new entry (changes file length + mtime) and confirm it is found.
    let mut updated = fs::read_to_string(&path).unwrap();
    updated.push_str(&user_line(
        "2026-12-03T12:05:00Z",
        "freshly_added_quartz_word",
    ));
    updated.push('\n');
    fs::write(&path, updated).unwrap();

    let out = run_envai(
        &world,
        &app_dir,
        &["recall", "freshly_added_quartz_word"],
        &[],
    );
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("aaaa1111  #2"));
}

/// A folder in a transcript's place opens and then fails to read, for any user.
#[test]
fn sessions_that_cannot_be_read_are_told_of() {
    let world = World::new();
    let dir = world.root();
    write_account(&world, ".claude", "alice@example.com");
    for i in 0..6u64 {
        let line = user_line("2026-12-03T13:00:00Z", &format!("fern_{i}"));
        let name = format!("sess{i:04}aaaa.jsonl");
        write_transcript(&world, ".claude", &dir, &name, i + 1, &[line]);
    }
    let registry = Registry::default();
    let profiles = scoped_profiles(&registry, &world.paths, &dir, None);
    let transcripts = transcripts_in_scope(&profiles, &dir, false, Path::new(""));
    assert_eq!(transcripts.len(), 6);
    let search = |query: &str, recent, budget| {
        let cache = Cache::new(world.paths.recall_cache_dir());
        let opts = SearchOptions {
            limit: 10,
            recent,
            budget,
        };
        recall::search(&transcripts, &cache, query, opts, None).unwrap()
    };
    let path = |i: usize| &transcripts[i].path;
    let spoil = |i: usize| {
        std::fs::remove_file(path(i)).unwrap();
        std::fs::create_dir(path(i)).unwrap();
    };
    // One of the recent, one of the older; and one deleted since it was listed.
    spoil(0);
    spoil(4);
    std::fs::remove_file(path(5)).unwrap();
    let long = Duration::from_secs(60);
    let first = search("fern_3", 2, long);
    assert_eq!((first.unread.later, first.unread.failed), (0, 2));
    let rendered = render::hits(&first);
    assert!(
        rendered.contains("2 sessions could not be read and are left out."),
        "{rendered}"
    );
    // The time ran out before the older one that fails: it was not tried.
    let short = search("fern_3", 2, Duration::ZERO);
    assert_eq!((short.unread.later, short.unread.failed), (1, 1));
}

/// The words of a session come from the cache, its text from the file.
#[cfg(unix)]
#[test]
fn a_cached_session_that_cannot_be_read_any_more_is_told_of() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let dir = world.root();
    write_account(&world, ".claude", "alice@example.com");
    let line = user_line("2026-12-03T13:00:00Z", "fern_word");
    write_transcript(&world, ".claude", &dir, "sess0000aaaa.jsonl", 1, &[line]);
    let profiles = scoped_profiles(&Registry::default(), &world.paths, &dir, None);
    let transcripts = transcripts_in_scope(&profiles, &dir, false, Path::new(""));
    let search = || {
        let cache = Cache::new(world.paths.recall_cache_dir());
        recall::search(
            &transcripts,
            &cache,
            "fern_word",
            SearchOptions::default(),
            None,
        )
        .unwrap()
    };
    let whole = search();
    assert_eq!((whole.hits.len(), whole.unread.failed), (1, 0));
    let closed = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(&transcripts[0].path, closed).unwrap();
    let without = search();
    assert_eq!((without.hits.len(), without.unread.failed), (0, 1));
    // One in a folder that cannot be looked into has not even a size.
    let folder = transcripts[0].path.parent().unwrap();
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o000)).unwrap();
    let unseen = search();
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!((unseen.hits.len(), unseen.unread.failed), (0, 1));
}

#[test]
fn budget_line_empty_query_and_no_hit() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");

    for i in 0..4u64 {
        write_transcript(
            &world,
            ".claude",
            &app_dir,
            &format!("sess{i:04}aaaa.jsonl"),
            i + 1,
            &[user_line(
                "2026-12-03T13:00:00Z",
                &format!("budget_item_{i}"),
            )],
        );
    }

    // Injectable budget = 0 with recent = 1 leaves 3 older sessions unread.
    let registry = RegistryStore::new(world.paths.registry_file())
        .load()
        .unwrap_or_else(|_| Registry::default());
    let profiles = scoped_profiles(&registry, &world.paths, &app_dir, None);
    let transcripts = transcripts_in_scope(&profiles, &app_dir, false, Path::new(""));
    assert_eq!(transcripts.len(), 4);

    let cache = Cache::new(world.paths.recall_cache_dir());
    let outcome = recall::search(
        &transcripts,
        &cache,
        "budget_item_0",
        SearchOptions {
            limit: 10,
            recent: 1,
            budget: Duration::ZERO,
        },
        None,
    )
    .unwrap();
    assert_eq!((outcome.unread.later, outcome.unread.failed), (3, 0));
    let rendered = render::hits(&outcome);
    assert!(
        rendered.contains("3 older sessions not read yet: run again to include them."),
        "{rendered}"
    );

    // No hit exits 0 with one line.
    let out = run_envai(&world, &app_dir, &["recall", "nonexistent_xyzzy_999"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("nothing found"));

    // Empty query without --show exits non-zero.
    let out = run_envai(&world, &app_dir, &["recall"], &[]);
    assert!(!out.status.success());
    let out = run_envai(&world, &app_dir, &["recall", "   "], &[]);
    assert!(!out.status.success());

    // Verify talks::recent still works alongside recall's shared helper.
    assert!(talks::recent(&world.home.join(".claude"), 5).len() <= 5);
}

#[test]
fn a_compact_hit_is_cut_between_words_and_a_plain_one_where_the_width_ends() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");
    let text = format!(
        "{}cut_marker{}",
        "before ".repeat(30),
        " afterwards".repeat(30)
    );
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "1a2b3c4dffff.jsonl",
        5,
        &[user_line("2026-12-03T11:00:00Z", &text)],
    );
    let whole_words = |args: &[&str]| {
        let out = run_envai(&world, &app_dir, args, &[]);
        assert!(out.status.success(), "{out:?}");
        let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
        let hit = stdout.lines().find(|l| l.contains("cut_marker")).unwrap();
        let cut = &hit[hit.find('…').unwrap()..];
        cut.trim_matches('…')
            .split_whitespace()
            .all(|word| ["before", "cut_marker", "afterwards"].contains(&word))
    };
    assert!(whole_words(&["recall", "--compact", "cut_marker"]));
    assert!(!whole_words(&["recall", "cut_marker"]));
}

#[test]
fn compact_flag_formats_hits_preserves_scope_masking_and_help() {
    let world = World::new();
    let app_dir = world.root();
    write_account(&world, ".claude", "alice@example.com");

    let repeated_prompt = "repeated compact_prompt_marker check pipe | and\nline break";
    let secret = "sk-ant-api03-1234567890abcdefghijklmnop1234567890abcdefgh";

    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "1a2b3c4dffff.jsonl",
        5,
        &[
            user_line("2026-12-03T11:00:00Z", repeated_prompt),
            assistant_line(
                "2026-12-03T11:01:00Z",
                &format!("compact_prompt_marker saw {secret}"),
            ),
            assistant_line("2026-12-03T11:02:00Z", "compact_prompt_marker third"),
            assistant_line("2026-12-03T11:03:00Z", "compact_prompt_marker fourth"),
        ],
    );
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "2b3c4d5effff.jsonl",
        6,
        &[
            user_line("2026-12-03T11:04:00Z", repeated_prompt),
            assistant_line("2026-12-03T11:05:00Z", "compact_prompt_marker other"),
        ],
    );
    write_transcript(
        &world,
        ".claude",
        &app_dir,
        "1a2b3c4dffff/subagents/agent-a0b1c2d39999.jsonl",
        7,
        &[subagent_user_line(
            "2026-12-03T11:06:00Z",
            "sideprobe failed",
        )],
    );

    let out = run_envai(
        &world,
        &app_dir,
        &[
            "recall",
            "--compact",
            "--per-session",
            "5",
            "compact_prompt_marker",
        ],
        &[],
    );
    assert!(out.status.success(), "{:?}", out);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert!(
        lines[0].starts_with("searched:"),
        "expected scope line: {stdout}"
    );
    assert!(!stdout.contains("  asked:"), "{stdout}");
    assert!(!stdout.contains("more in this session"), "{stdout}");
    assert!(!stdout.contains("prints an entry whole"), "{stdout}");
    assert!(!stdout.contains(secret), "secret leaked: {stdout}");
    assert!(
        stdout.contains("[masked]"),
        "expected masked token: {stdout}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with(
            "1a2b3c4d#1 claude 2026-12-03 user | repeated compact_prompt_marker check pipe | and line break"
        )),
        "{stdout}"
    );
    assert!(
        lines.iter().any(|l| l.starts_with(
            "2b3c4d5e#1 claude 2026-12-03 user | repeated compact_prompt_marker check pipe | and line break"
        )),
        "{stdout}"
    );
    for line in &lines[1..] {
        let (meta, _text) = line.split_once(" | ").expect("compact separator");
        assert!(meta.contains('#'), "missing entry number in {meta}");
    }

    // Default per-session cap still applies, and "+N more in this session" is omitted.
    let capped = run_envai(
        &world,
        &app_dir,
        &["recall", "--compact", "compact_prompt_marker"],
        &[],
    );
    assert!(capped.status.success());
    let capped_stdout = String::from_utf8_lossy(&capped.stdout);
    assert!(
        !capped_stdout.contains("more in this session"),
        "{capped_stdout}"
    );
    assert_eq!(capped_stdout.lines().count(), 6, "{capped_stdout}");

    let in_session = |limit: &str| {
        let out = run_envai(
            &world,
            &app_dir,
            &[
                "recall",
                "--compact",
                "--session",
                "1a2b3c4d",
                "--limit",
                limit,
                "compact_prompt_marker",
            ],
            &[],
        );
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let all = in_session("10");
    let hits: Vec<_> = all.lines().collect();
    assert_eq!(hits.len(), 4, "{all}");
    let addresses: Vec<_> = hits
        .iter()
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        addresses,
        ["1a2b3c4d#3", "1a2b3c4d#4", "1a2b3c4d#2", "1a2b3c4d#1"]
    );
    assert!(
        hits.iter().all(|hit| hit.contains(" claude 2026-12-03 ")),
        "{all}"
    );
    assert_eq!(in_session("2").lines().collect::<Vec<_>>(), &hits[..2]);
    for words in [None, Some(" \t ")] {
        let mut args = vec!["recall", "--compact", "--session", "deadbeef"];
        args.extend(words);
        let out = run_envai(&world, &app_dir, &args, &[]);
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr)
                .contains("--compact --session requires search words"),
            "{out:?}"
        );
    }

    // Subagent address is copyable intact into --show.
    let out = run_envai(&world, &app_dir, &["recall", "--compact", "sideprobe"], &[]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let hit = stdout.lines().nth(1).unwrap();
    let addr = hit.split_whitespace().next().unwrap();
    assert_eq!(addr, "1a2b3c4d:a0b1c2d3#1", "{stdout}");
    let shown = run_envai(&world, &app_dir, &["recall", "--show", addr], &[]);
    assert!(shown.status.success());
    assert!(String::from_utf8_lossy(&shown.stdout).contains("sideprobe failed"));

    let format = "<address>#<n> <agent> <YYYY-MM-DD> <role> | <snippet>";
    let short = run_envai(&world, &app_dir, &["recall", "-h"], &[]);
    assert!(short.status.success());
    assert!(String::from_utf8_lossy(&short.stdout).contains(format));

    // Help carries the agreed guidance.
    let help = run_envai(&world, &app_dir, &["recall", "--help"], &[]);
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for phrase in [
        format,
        "Use `envai recall --compact \"<query>\"` to find earlier messages.",
        "Each hit starts with an address.",
        "Copy it intact into `envai recall --show <address>` to check the source.",
        "An ellipsis marks omitted text.",
        "Verify truncated excerpts before acting.",
    ] {
        assert!(
            help_text.contains(phrase),
            "missing {phrase:?} in {help_text}"
        );
    }

    // Conflicts with non-search modes.
    for args in [
        vec!["recall", "--compact", "--show", "1a2b3c4d#1"],
        vec!["recall", "--compact", "--commit", "abcdef1"],
        vec!["recall", "--compact", "--stats"],
        vec!["recall", "--compact", "--set", "on"],
    ] {
        let out = run_envai(&world, &app_dir, &args, &[]);
        assert_eq!(out.status.code(), Some(2), "expected conflict for {args:?}");
    }
}

#[test]
fn get_model_flag_handles_installed_or_non_macos() {
    let world = World::new();
    let app_dir = world.root();

    let help = run_envai(&world, &app_dir, &["recall", "--help"], &[]);
    assert!(help.status.success());
    let help_text = String::from_utf8_lossy(&help.stdout);
    assert!(help_text.contains("--get-model"), "{help_text}");

    #[cfg(target_os = "macos")]
    {
        let target = recall::model::model_dir(&world.paths.models_dir());
        std::fs::create_dir_all(target.join("model.mlpackage")).unwrap();
        std::fs::write(target.join("tokenizer.json"), "{}").unwrap();
        let out = run_envai(&world, &app_dir, &["recall", "--get-model"], &[]);
        assert!(out.status.success());
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains(&target.display().to_string()), "{stdout}");
    }

    #[cfg(not(target_os = "macos"))]
    {
        let out = run_envai(&world, &app_dir, &["recall", "--get-model"], &[]);
        assert!(!out.status.success());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(stderr.contains("the model runs on macOS only"), "{stderr}");
    }
}

/// A model that cannot be loaded is said beside the answer, which is then
/// ordered by words; one answer has no order, so no model is loaded for it.
#[cfg(target_os = "macos")]
#[test]
fn a_model_that_fails_is_told_of_where_there_was_an_order_to_choose() {
    let world = World::new();
    let app_dir = world.home.join("work/app");
    fs::create_dir_all(&app_dir).unwrap();
    let lines = ["pairneedle one", "pairneedle two", "loneneedle"]
        .map(|text| user_line("2026-12-03T10:00:00Z", text));
    write_transcript(&world, ".claude", &app_dir, "11111111aaaa.jsonl", 1, &lines);
    let model = format!(
        "Library/Caches/envai/models/{}",
        envai::core::recall::model::MODEL_ID
    );
    fs::create_dir_all(world.home.join(&model).join("model.mlpackage")).unwrap();
    world.write(&format!("{model}/tokenizer.json"), "no \u{1b}[31mtokenizer");
    for (query, hits, told) in [("pairneedle", 2, true), ("loneneedle", 1, false)] {
        let out = run_envai(&world, &app_dir, &["recall", query], &[]);
        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(out.status.success(), "{stderr}");
        assert_eq!(stdout.matches("11111111  #").count(), hits, "{stdout}");
        assert_eq!(
            stderr.contains("recall: semantic rerank failed (loading ")
                && stderr.contains("; using keyword order"),
            told,
            "{stderr}"
        );
    }
}
