//! Integration tests for `envai recall --event` and `envai recall --set`:
//! compaction events, secret masking and permissions, path confinement,
//! settings.json updates with comments/other hooks, Codex refusal, and
//! coexistence with codeglance's entries.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use crate::support::*;
use envai::core::codeglance::hooks as codeglance_hooks;
use envai::core::recall::events::HOOKED;
use envai::core::talks;
use serde_json::{Value, json};

fn run_envai(world: &World, cwd: &Path, args: &[&str], stdin_body: Option<&str>) -> Output {
    let home = world.home.to_str().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
    cmd.args(args)
        .current_dir(cwd)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if stdin_body.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        });
    let mut child = cmd.spawn().unwrap();
    if let Some(body) = stdin_body {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_bytes())
            .unwrap();
    }
    child.wait_with_output().unwrap()
}

fn write_transcript(
    world: &World,
    profile_rel: &str,
    slug: &str,
    rel: &str,
    lines: &[Value],
) -> PathBuf {
    let body: String = lines.iter().map(|v| format!("{v}\n")).collect();
    world.write(&format!("{profile_rel}/projects/{slug}/{rel}"), &body)
}

fn user_entry(ts: &str, text: &str) -> Value {
    json!({
        "type": "user",
        "timestamp": ts,
        "message": { "role": "user", "content": text }
    })
}

fn assistant_entry(ts: &str, text: &str) -> Value {
    json!({
        "type": "assistant",
        "timestamp": ts,
        "message": { "role": "assistant", "content": [{ "type": "text", "text": text }] }
    })
}

/// The line Claude Code writes into a session's own transcript when that
/// session compacts, stamped now.
fn own_boundary() -> Value {
    let now = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .unwrap();
    let now = String::from_utf8(now.stdout).unwrap();
    json!({"type": "system", "subtype": "compact_boundary", "timestamp": now.trim()})
}

fn commands(hooks: &Value, event: &str) -> Vec<String> {
    hooks[event]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default())
        .map(|entry| entry["command"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn event_session_start_compact_and_other_sources() {
    let world = World::new();
    let app = world.root();
    let slug = talks::slug(&app);
    let transcript = write_transcript(
        &world,
        ".claude",
        &slug,
        "5e551on00.jsonl",
        &[user_entry("2026-12-03T10:00:00Z", "hello"), own_boundary()],
    );

    let compact = json!({
        "hook_event_name": "SessionStart",
        "source": "compact",
        "session_id": "5e551on00",
        "transcript_path": transcript,
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&compact.to_string()),
    );
    assert!(out.status.success());
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(reply["hookSpecificOutput"]["hookEventName"], "SessionStart");
    let ctx = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains(&transcript.display().to_string()), "{ctx}");
    assert!(
        ctx.contains("envai recall --compact \"<what you need>\""),
        "{ctx}"
    );
    assert!(ctx.contains("envai recall --show"), "{ctx}");
    // The transcript's path is the folder's, which may say "hook" itself.
    let words = ctx.replace(&transcript.display().to_string(), "");
    assert!(!words.to_ascii_lowercase().contains("hook"), "{ctx}");

    // A fresh session is told the same constant line, whatever its
    // transcript: one missing, or outside every profile, is never read.
    for (source, path) in [
        ("startup", transcript.display().to_string()),
        ("resume", "/nowhere/else.jsonl".to_owned()),
    ] {
        let fresh = json!({
            "hook_event_name": "SessionStart",
            "source": source,
            "session_id": "5e551on00",
            "transcript_path": path,
        });
        let out = run_envai(
            &world,
            &app,
            &["recall", "--event"],
            Some(&fresh.to_string()),
        );
        assert!(out.status.success());
        let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(reply["hookSpecificOutput"]["hookEventName"], "SessionStart");
        let hint = reply["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .unwrap();
        assert_eq!(hint, START_HINT, "source={source}");
    }

    // Any other source, or none, says nothing.
    for other in [
        json!({"hook_event_name": "SessionStart", "source": "clear", "transcript_path": transcript}),
        json!({"hook_event_name": "SessionStart", "transcript_path": transcript}),
        json!({"hook_event_name": "SessionStart", "source": 7}),
    ] {
        let out = run_envai(
            &world,
            &app,
            &["recall", "--event"],
            Some(&other.to_string()),
        );
        assert!(out.status.success());
        assert!(out.stdout.is_empty(), "{other}");
    }
}

/// What a fresh session is told, word for word: a change to it is on purpose.
const START_HINT: &str = "Earlier sessions of this account are searchable: \
    envai recall --compact \"<words>\" lists matching entries, one a line, cut where … stands \
    (--everywhere for every folder); \
    envai recall --show <address> prints one whole. Do not grep transcripts.";

#[test]
fn one_session_start_entry_answers_every_source_beside_other_tools() {
    let theirs = r#"{"hooks": {"SessionStart": [
        {"matcher": "startup", "hooks": [{"type": "command", "command": "other-tool start"}]}
    ]}}"#;
    let on = HOOKED.with(theirs, "/usr/local/bin/envai").unwrap();
    let parsed: Value = serde_json::from_str(&on).unwrap();
    let groups = parsed["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(
        commands(&parsed["hooks"], "SessionStart"),
        [
            "other-tool start",
            "command -v /usr/local/bin/envai >/dev/null 2>&1 || exit 0; \
             exec /usr/local/bin/envai recall --event"
        ]
    );
    // No matcher: startup, resume and compact all reach the one entry, which
    // answers each by its source, so two answers never fire together.
    assert!(groups[1].get("matcher").is_none(), "{on}");
    assert_eq!(HOOKED.with(&on, "/usr/local/bin/envai").unwrap(), on);
    let off = HOOKED.without(&on).unwrap();
    let parsed: Value = serde_json::from_str(&off).unwrap();
    assert_eq!(
        commands(&parsed["hooks"], "SessionStart"),
        ["other-tool start"]
    );
}

#[test]
fn event_post_compact_masks_secret_and_user_prompt_puts_back_once() {
    let world = World::new();
    let app = world.root();
    let slug = talks::slug(&app);
    let secret = concat!("sk-ant-", "api03-1234567890abcdef1234567890");
    let long_detail = format!("deploy_port_7419 {} tail_end", "x".repeat(700));
    let transcript = write_transcript(
        &world,
        ".claude",
        &slug,
        "aaaa11112222.jsonl",
        &[
            user_entry(
                "2026-12-03T10:00:00Z",
                &format!("token {secret} for deploy_port_7419"),
            ),
            assistant_entry("2026-12-03T10:01:00Z", &long_detail),
            own_boundary(),
        ],
    );
    let subagent = write_transcript(
        &world,
        ".claude",
        &slug,
        "aaaa11112222/subagents/agent-sub12345.jsonl",
        &[user_entry(
            "2026-12-03T10:02:00Z",
            "deploy_port_7419 subagent",
        )],
    );

    // PostCompact keeps the summary masked with 0600 permissions in a 0700 dir.
    let post = json!({
        "hook_event_name": "PostCompact",
        "session_id": "aaaa11112222",
        "transcript_path": transcript,
        "compact_summary": format!(
            "1. Request:\n old\n2. Current Work:\n deploy_port_7419 {secret}\n3. Next:\n verify"
        ),
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&post.to_string()),
    );
    assert!(out.status.success());
    assert!(out.stdout.is_empty());

    let handoff_dir = world.paths.recall_cache_dir().join("handoff");
    let kept = handoff_dir.join("aaaa11112222.txt");
    assert!(kept.exists());
    let kept_text = fs::read_to_string(&kept).unwrap();
    assert!(!kept_text.contains(secret));
    assert!(kept_text.contains("[masked]"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(&handoff_dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }

    // Subagent event (agent_id) is ignored and leaves the kept summary intact.
    let sub_ev = json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "aaaa11112222",
        "agent_id": "agent-sub12345",
        "transcript_path": transcript,
        "prompt": "hi",
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&sub_ev.to_string()),
    );
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert!(kept.exists());

    // Subagent transcript path without agent_id is also ignored.
    let sub_path_ev = json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "aaaa11112222",
        "transcript_path": subagent,
        "prompt": "hi",
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&sub_path_ev.to_string()),
    );
    assert!(out.status.success());
    assert!(out.stdout.is_empty());
    assert!(kept.exists());

    // First main prompt gets back the matching entries, masked and truncated.
    let prompt = json!({
        "hook_event_name": "UserPromptSubmit",
        "session_id": "aaaa11112222",
        "transcript_path": transcript,
        "prompt": "continue",
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&prompt.to_string()),
    );
    assert!(out.status.success());
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        reply["hookSpecificOutput"]["hookEventName"],
        "UserPromptSubmit"
    );
    let ctx = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("envai recall --show"), "{ctx}");
    assert!(ctx.contains("aaaa1111#1"), "{ctx}");
    assert!(ctx.contains("deploy_port_7419"), "{ctx}");
    assert!(!ctx.contains(secret), "{ctx}");
    assert!(ctx.contains("[masked]"), "{ctx}");
    assert!(
        !ctx.contains("tail_end"),
        "long entry should be cut to 600 chars"
    );
    assert!(!kept.exists(), "summary must be consumed once");

    // Second prompt gets nothing.
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&prompt.to_string()),
    );
    assert!(out.status.success());
    assert!(out.stdout.is_empty());

    // Without session_id, both PostCompact and UserPromptSubmit fall back to the file stem.
    let post_no_id = json!({
        "hook_event_name": "PostCompact",
        "transcript_path": transcript,
        "compact_summary": "1. Work:\n deploy_port_7419",
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&post_no_id.to_string()),
    );
    assert!(out.status.success());
    let prompt_no_id = json!({
        "hook_event_name": "UserPromptSubmit",
        "transcript_path": transcript,
        "prompt": "next",
    });
    let out = run_envai(
        &world,
        &app,
        &["recall", "--event"],
        Some(&prompt_no_id.to_string()),
    );
    assert!(out.status.success());
    let reply: Value = serde_json::from_slice(&out.stdout).unwrap();
    let ctx = reply["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(ctx.contains("deploy_port_7419"), "{ctx}");
}

#[test]
fn event_rejects_outside_transcript_bad_json_and_unknown_event() {
    let world = World::new();
    let app = world.root();
    let stray = world.write("notes.jsonl", "{\"type\":\"user\"}\n");
    let slug = talks::slug(&app);
    let non_jsonl = world.write(&format!(".claude/projects/{slug}/notes.txt"), "hi");

    for path in [&stray, &non_jsonl] {
        for event in [
            json!({
                "hook_event_name": "SessionStart",
                "source": "compact",
                "transcript_path": path,
            }),
            json!({
                "hook_event_name": "PostCompact",
                "transcript_path": path,
                "compact_summary": "work",
            }),
            json!({
                "hook_event_name": "UserPromptSubmit",
                "transcript_path": path,
                "prompt": "go",
            }),
        ] {
            let out = run_envai(
                &world,
                &app,
                &["recall", "--event"],
                Some(&event.to_string()),
            );
            assert!(out.status.success());
            assert!(out.stdout.is_empty(), "{event}");
        }
    }
    assert!(!world.paths.recall_cache_dir().join("handoff").exists());

    for raw in [
        "not json at all",
        r#"{"hook_event_name": "PostToolUse"}"#,
        r#"{"hook_event_name": "Unknown"}"#,
    ] {
        let out = run_envai(&world, &app, &["recall", "--event"], Some(raw));
        assert!(out.status.success(), "{raw}");
        assert!(out.stdout.is_empty(), "{raw}");
    }
}

#[test]
fn event_reads_only_the_transcripts_of_the_profile_the_hook_runs_under() {
    let world = World::new();
    let app = world.root();
    let slug = talks::slug(&app);
    let entries = [user_entry("2026-12-03T10:00:00Z", "hello"), own_boundary()];
    let usual = write_transcript(&world, ".claude", &slug, "0a0a0a0a.jsonl", &entries);
    let other = write_transcript(&world, ".claude-other", &slug, "0b0b0b0b.jsonl", &entries);
    // A link under the usual profile to the other's transcript is the other's.
    #[cfg(unix)]
    let linked = {
        let linked = world
            .home
            .join(format!(".claude/projects/{slug}/0c0c0c0c.jsonl"));
        std::os::unix::fs::symlink(&other, &linked).unwrap();
        linked
    };
    let compact = |path: &Path| {
        json!({"hook_event_name": "SessionStart", "source": "compact",
            "session_id": "s", "transcript_path": path})
        .to_string()
    };
    let under = |config_dir: Option<&str>, path: &Path| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_envai"));
        cmd.args(["recall", "--event"])
            .current_dir(&app)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .envs([
                ("SHELL", "/bin/zsh"),
                ("HOME", world.home.to_str().unwrap()),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = config_dir {
            cmd.env("CLAUDE_CONFIG_DIR", world.home.join(dir));
        }
        let mut child = cmd.spawn().unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(compact(path).as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        !out.stdout.is_empty()
    };

    assert!(under(None, &usual));
    assert!(!under(None, &other), "another profile's transcript");
    assert!(under(Some(".claude-other"), &other));
    assert!(
        !under(Some(".claude-other"), &usual),
        "the usual profile's transcript"
    );
    #[cfg(unix)]
    assert!(
        !under(None, &linked),
        "a link to another profile's transcript"
    );
}

#[test]
fn recall_help_hides_event_and_never_mentions_hook() {
    let world = World::new();
    let out = run_envai(&world, &world.root(), &["recall", "--help"], None);
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(!help.contains("--event"), "{help}");
    assert!(!help.to_ascii_lowercase().contains("hook"), "{help}");
}

#[test]
fn set_on_off_preserves_comments_and_other_hooks_handles_missing_and_refuses_codex() {
    let world = World::new();
    let app = world.root();
    let theirs = r#"{
  // keep this comment
  "model": "opus",
  "hooks": {
    "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.sh"}]}],
    "Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]
  }
}"#;
    world.write(".claude-work/.claude.json", "{}");
    let work_settings = world.write(".claude-work/settings.json", theirs);

    // Turn on for work profile.
    let out = run_envai(
        &world,
        &app,
        &["recall", "--set", "on", "--profile", "work"],
        None,
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("recall after a compaction is on for work"),
        "{stdout}"
    );
    assert!(!stdout.to_ascii_lowercase().contains("hook"), "{stdout}");

    let after_on = fs::read_to_string(&work_settings).unwrap();
    assert!(after_on.contains("// keep this comment"), "{after_on}");
    assert!(HOOKED.has(&after_on));
    let parsed: Value = serde_json::from_str(&strip_line_comments(&after_on)).unwrap();
    assert_eq!(parsed["model"], "opus");
    assert_eq!(commands(&parsed["hooks"], "PreToolUse"), ["guard.sh"]);
    assert_eq!(commands(&parsed["hooks"], "Stop"), ["ding"]);
    for event in ["SessionStart", "PostCompact", "UserPromptSubmit"] {
        let cmds = commands(&parsed["hooks"], event);
        assert_eq!(cmds.len(), 1, "{event}: {cmds:?}");
        assert!(cmds[0].ends_with(" recall --event"), "{cmds:?}");
        assert_eq!(parsed["hooks"][event][0]["hooks"][0]["timeout"], 10);
    }

    // Turning on twice produces no duplicates.
    let out = run_envai(
        &world,
        &app,
        &["recall", "--set", "on", "--profile", "work"],
        None,
    );
    assert!(out.status.success());
    assert_eq!(fs::read_to_string(&work_settings).unwrap(), after_on);

    // Turn off leaves comments and other hooks intact.
    let out = run_envai(
        &world,
        &app,
        &["recall", "--set", "off", "--profile", "work"],
        None,
    );
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("recall after a compaction is off for work"),
        "{stdout}"
    );
    let after_off = fs::read_to_string(&work_settings).unwrap();
    assert!(after_off.contains("// keep this comment"), "{after_off}");
    assert!(!HOOKED.has(&after_off));
    let parsed: Value = serde_json::from_str(&strip_line_comments(&after_off)).unwrap();
    assert_eq!(commands(&parsed["hooks"], "PreToolUse"), ["guard.sh"]);
    assert_eq!(commands(&parsed["hooks"], "Stop"), ["ding"]);

    // Missing settings.json on default main profile is created with only the hooks.
    world.write(".claude/.keep", "");
    let main_settings = world.home.join(".claude/settings.json");
    assert!(!main_settings.exists());
    let out = run_envai(&world, &app, &["recall", "--set", "on"], None);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let created = fs::read_to_string(&main_settings).unwrap();
    assert!(HOOKED.has(&created));
    let parsed: Value = serde_json::from_str(&created).unwrap();
    assert_eq!(parsed.as_object().unwrap().len(), 1);

    // Codex profile is refused with a clear message.
    world.write(".codex/config.toml", "");
    let out = run_envai(
        &world,
        &app,
        &["recall", "--set", "on", "--profile", "codex"],
        None,
    );
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("Codex"), "{stderr}");
    assert!(!stderr.to_ascii_lowercase().contains("hook"), "{stderr}");
}

#[test]
fn envai_and_codeglance_entries_live_side_by_side() {
    let with_cg = codeglance_hooks::CLAUDE
        .with("", "/usr/local/bin/codeglance")
        .unwrap();
    let with_both = HOOKED.with(&with_cg, "/usr/local/bin/envai").unwrap();
    assert!(codeglance_hooks::has(&with_both));
    assert!(HOOKED.has(&with_both));

    let without_envai = HOOKED.without(&with_both).unwrap();
    assert!(!HOOKED.has(&without_envai));
    assert!(codeglance_hooks::has(&without_envai));
    assert!(codeglance_hooks::is_whole(&without_envai));

    let without_cg = codeglance_hooks::without(&with_both).unwrap();
    assert!(!codeglance_hooks::has(&without_cg));
    assert!(HOOKED.has(&without_cg));
}

fn strip_line_comments(jsonc: &str) -> String {
    jsonc
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A subagent's compaction hands the main session nothing: delivered, its
/// next prompt would get entries picked for the subagent's task, and a
/// subagent would be told its whole session lies in the main transcript.
/// Claude Code sends a subagent's events with the main session's id and
/// transcript; `agent_id` tells them apart when present, and the main
/// transcript's own `compact_boundary` when not.
#[test]
fn a_subagents_compaction_hands_the_main_session_nothing() {
    let world = World::new();
    let app = world.root();
    let slug = talks::slug(&app);
    let main_lines = [user_entry("2026-12-03T10:00:00Z", "deploy_port_7419 main")];
    let transcript = write_transcript(&world, ".claude", &slug, "bbbb11112222.jsonl", &main_lines);
    let kept = world
        .paths
        .recall_cache_dir()
        .join("handoff")
        .join("bbbb11112222.txt");
    let summary = "1. Request:\n old\n2. Current Work:\n deploy_port_7419\n3. Next:\n verify";
    let event = |value: Value| {
        let out = run_envai(
            &world,
            &app,
            &["recall", "--event"],
            Some(&value.to_string()),
        );
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let post = |agent: Option<&str>| {
        let mut value = json!({
            "hook_event_name": "PostCompact",
            "session_id": "bbbb11112222",
            "transcript_path": transcript,
            "compact_summary": summary,
        });
        if let Some(agent) = agent {
            value["agent_id"] = json!(agent);
        }
        event(value)
    };
    let prompt = || {
        event(json!({
            "hook_event_name": "UserPromptSubmit",
            "session_id": "bbbb11112222",
            "transcript_path": transcript,
            "prompt": "next",
        }))
    };
    let start = |agent: Option<&str>| {
        let mut value = json!({
            "hook_event_name": "SessionStart",
            "source": "compact",
            "session_id": "bbbb11112222",
            "transcript_path": transcript,
        });
        if let Some(agent) = agent {
            value["agent_id"] = json!(agent);
        }
        event(value)
    };

    // Named by agent_id: nothing kept, nothing said.
    post(Some("sub12345"));
    assert!(!kept.exists());
    assert!(start(Some("sub12345")).is_empty());

    // Not named, and the main transcript has no compaction of its own:
    // whatever was kept is dropped at the next prompt, unsaid.
    post(None);
    assert!(prompt().is_empty());
    assert!(
        !kept.exists(),
        "a summary nobody will use is not left behind"
    );
    assert!(start(None).is_empty());

    // The main session's own compaction is kept and put back.
    let mut own = main_lines.to_vec();
    own.push(own_boundary());
    write_transcript(&world, ".claude", &slug, "bbbb11112222.jsonl", &own);
    post(None);
    assert!(kept.exists());
    assert!(prompt().contains("deploy_port_7419"));
    assert!(!kept.exists());
    assert!(!start(None).is_empty());
    // A subagent that compacts right after the main session is still told
    // nothing about the main transcript.
    assert!(start(Some("sub12345")).is_empty());
}
