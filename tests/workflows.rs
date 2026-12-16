mod support;

use envai::core::{talks, utc};
use serde_json::{Value, json};
use std::time::SystemTime;
use support::{cli::Cli, in_folder, write_account};

fn run(cli: &Cli, args: &[&str]) -> String {
    let out = cli.envai(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?} {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

fn data(cli: &Cli, args: &[&str]) -> Value {
    serde_json::from_str(&run(cli, args)).unwrap()
}

#[test]
fn preview_is_read_only_and_reuse_binds_only_the_selected_agent() {
    let cli = Cli::new();
    let file = cli.world.paths.registry_file();
    assert!(run(&cli, &["init", "--preview"]).contains("Private Claude"));
    assert!(run(&cli, &["init", "--profile", "codex-work", "--preview"]).contains("codex-work"));
    assert!(!file.exists() && !cli.world.root().join(".envai").exists());
    assert!(
        !cli.envai(&["init", "--profile", "codex-work", "--confine"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(run(&cli, &["init", "--profile", "codex-work", "--yes"]).contains("codex-work"));
    assert!(file.exists() && !cli.world.root().join(".envai").exists());
    use envai::core::{agent::AgentKind, registry::RegistryStore};
    let registry = RegistryStore::new(file).load().unwrap();
    assert_eq!(
        registry.folders_of(AgentKind::Codex).get(&cli.world.root()),
        Some(&cli.world.home.join(".codex-work"))
    );
    assert!(registry.folders_of(AgentKind::Claude).is_empty());
}

#[test]
fn limits_ignore_expired_and_unrelated_data_and_never_print_messages() {
    let cli = Cli::new();
    let now = SystemTime::now();
    let seconds = now
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let event = json!({"timestamp":format!("{}Z",utc::written(now)),"type":"event_msg",
        "payload":{"type":"token_count","rate_limits":{"primary":{"used_percent":42.5,"window_minutes":300,"resets_at":seconds+3500},
            "secondary":{"used_percent":100,"resets_at":seconds-10}}}});
    let mut other = event.clone();
    other["payload"]["rate_limits"]["limit_id"] = json!("other-model");
    other["payload"]["rate_limits"]["primary"]["used_percent"] = json!(95);
    cli.world.write(
        ".codex-work/sessions/2026/11/10/rollout-a.jsonl",
        &format!("private-words\n{event}\n{other}\n{{"),
    );
    cli.world.write(
        ".gemini/antigravity-cli/brain/a/.system_generated/logs/transcript.jsonl",
        "private-words",
    );
    let rows = data(&cli, &["limits", "--json"]);
    assert!(!rows.to_string().contains("private-words"));
    let usage = |name: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| r["profile"] == name)
            .unwrap()["usage"]
            .clone()
    };
    let codex = usage("codex-work");
    assert_eq!(codex["source"], "reported");
    assert_eq!(codex["windows"].as_array().unwrap().len(), 1);
    assert_eq!(codex["windows"][0]["percent"], 42.5);
    assert_eq!(usage("antigravity")["recent_files"], 1);
    let only = run(&cli, &["limits", "--agent", "codex"]);
    assert!(
        only.contains("42.5%") && !only.contains("Antigravity"),
        "{only}"
    );
}

#[test]
fn memory_is_scoped_masked_deduplicated_and_points_back_to_the_original() {
    let cli = Cli::new();
    let root = cli.world.root();
    for (profile, email, id, text) in [
        (
            ".claude",
            "one@example.org",
            "12345678",
            "We decided to use SQLite because it runs offline.\nWe decided to use SQLite because it runs offline.\nДоговорились хранить миграции рядом.\nПричина: offline access\nDecision: password=hiddenvalue\n```\nDecision: testliteral\n```",
        ),
        (
            ".claude-other",
            "two@example.org",
            "87654321",
            "Decision: othercompany",
        ),
    ] {
        write_account(&cli.world, profile, email);
        let entry =
            json!({"type":"user","timestamp":"2026-03-01T12:00:00Z","message":{"content":text}});
        cli.world.write(
            &format!(
                "{profile}/projects/{}/{id}-0000-4000-8000-000000000000.jsonl",
                talks::slug(&root)
            ),
            &in_folder(&root, &[entry.to_string()]),
        );
    }
    let response = run(&cli, &["memory", "--everywhere", "--json"]);
    for forbidden in ["hiddenvalue", "othercompany", "testliteral"] {
        assert!(!response.contains(forbidden), "{response}");
    }
    assert_eq!(response.matches("SQLite").count(), 1, "{response}");
    assert!(
        response.contains("agreement") && response.contains("reason"),
        "{response}"
    );
    let filtered = data(&cli, &["memory", "sqlite", "--json"]);
    let notes = filtered["candidates"].as_array().unwrap();
    assert_eq!(notes.len(), 1);
    let source = notes[0]["source"].as_str().unwrap();
    assert!(run(&cli, &["recall", "--show", source]).contains("SQLite"));
    assert_eq!(
        data(&cli, &["memory", "--since", "2026-03-02", "--json"])["candidates"],
        json!([])
    );
}

#[test]
fn only_active_claims_trigger_worktree_advice() {
    let cli = Cli::new();
    // The world lies inside this checkout: it is a repository of its own.
    std::fs::create_dir_all(cli.world.root().join(".git")).unwrap();
    cli.installed_as(
        r#"#!/bin/sh
cat <<'END'
Claimed:
- src/a.rs#read, src/b.rs · alice · 5 min left · "test"
- src/a.rs · bob · 2 min left
New:
- src/b.rs · someone · 3 min left
END
"#,
    );
    let report = data(&cli, &["conflicts", "--json"]);
    assert_eq!(
        report["overlaps"],
        json!([{"path":"src/a.rs","owners":["alice","bob"]}])
    );
    assert!(
        report["suggestion"]
            .as_str()
            .unwrap()
            .contains("git worktree add")
    );
    let said = run(&cli, &["conflicts", "./src/b.rs"]);
    assert!(said.contains("alice"), "{said}");
    assert!(data(&cli, &["conflicts", "src/unclaimed.rs", "--json"])["suggestion"].is_null());
    assert!(!cli.world.home.join("work/envai-parallel").exists());
}
