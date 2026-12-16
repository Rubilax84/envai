//! `envai conflicts` over a board codeglance prints: whose claim counts as
//! an overlap, how a path is matched from wherever it is typed, and what
//! says the board was cut. The board is a stand-in script, never the real
//! codeglance, and HOME is the test world's.
mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use support::cli::Cli;

const ME: &str = "abc12345-6789-4000-8000-000000000001";

/// A repository named `app` (the world's own) and a board saying `rows`
/// under `Claimed:`.
fn board(rows: &str, tail: &str) -> Cli {
    let cli = Cli::new();
    fs::create_dir_all(cli.world.root().join(".git")).unwrap();
    fs::create_dir_all(cli.world.root().join("src")).unwrap();
    fs::create_dir_all(cli.world.root().join("sub")).unwrap();
    fs::write(cli.world.root().join("sub/b.rs"), "").unwrap();
    cli.installed_as(&format!(
        "#!/bin/sh\ncat <<'END'\nYou are envai on this board.\nClaimed:\n{rows}\n{tail}\nEND\n"
    ));
    cli
}

const CLAUDE_VAR: &str = "CLAUDE_CODE_SESSION_ID";
const CODEX_VAR: &str = "CODEX_THREAD_ID";
const CODEX_ME: &str = "dede5678-1111-4000-8000-000000000002";

fn ask(cli: &Cli, cwd: &Path, session: Option<&str>, args: &[&str]) -> Value {
    let env: Vec<_> = session.map(|id| (CLAUDE_VAR, id)).into_iter().collect();
    ask_with(cli, cwd, &env, args)
}

/// Asks with exactly the session variables in `env` set.
fn ask_with(cli: &Cli, cwd: &Path, env: &[(&str, &str)], args: &[&str]) -> Value {
    let mut command = cli.envai(args);
    command.current_dir(cwd).arg("--json");
    for (var, id) in env {
        command.env(var, id);
    }
    let out = command.output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

fn conflicts(cli: &Cli, session: Option<&str>, paths: &[&str]) -> Value {
    let mut args = vec!["conflicts"];
    args.extend(paths);
    ask(cli, &cli.world.root(), session, &args)
}

fn paths_of(report: &Value, key: &str) -> Vec<String> {
    report[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["path"].as_str().unwrap().to_owned())
        .collect()
}

const ONE: &str = "- src/a.rs · claude-code 111 · session abc12345 · 5 min left";

#[test]
fn a_claim_by_someone_else_is_an_overlap_with_the_worktree_advice() {
    let cli = board(ONE, "");
    for session in [None, Some("ffff0000-aaaa")] {
        let report = conflicts(&cli, session, &["src/a.rs"]);
        assert_eq!(paths_of(&report, "overlaps"), ["src/a.rs"]);
        assert!(paths_of(&report, "own").is_empty());
        assert_eq!(
            report["suggestion"],
            "For independent edits, run from the repository root in a new folder: git worktree add --detach ../app-parallel HEAD"
        );
    }
}

#[test]
fn a_claim_by_the_asking_session_alone_is_only_named() {
    let cli = board(ONE, "");
    let report = conflicts(&cli, Some(ME), &["src/a.rs"]);
    assert!(paths_of(&report, "overlaps").is_empty());
    assert_eq!(paths_of(&report, "own"), ["src/a.rs"]);
    assert!(report["suggestion"].is_null());
    let text = String::from_utf8(
        cli.envai(&["conflicts", "src/a.rs"])
            .env("CLAUDE_CODE_SESSION_ID", ME)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    assert!(text.contains("Claimed by this session"), "{text}");
    assert!(
        !text.contains("overlapping") && !text.contains("worktree"),
        "{text}"
    );
}

#[test]
fn a_claim_beside_the_askers_is_an_overlap_listing_only_the_other_writer() {
    let cli = board(
        &format!("{ONE}\n- src/a.rs · codex 222 · session 99990000 · 5 min left"),
        "",
    );
    let report = conflicts(&cli, Some(ME), &["src/a.rs"]);
    assert_eq!(
        report["overlaps"],
        json!([{"path": "src/a.rs", "owners": ["codex 222 · session 99990000"]}])
    );
    assert!(report["suggestion"].is_string());
}

#[test]
fn a_claim_without_a_session_is_never_the_askers_and_no_path_means_shared_files() {
    let cli = board(
        "- src/a.rs · codex 1 · 5 min left\n- src/b.rs · codex 2 · 5 min left\n- src/b.rs · codex 3 · 5 min left",
        "",
    );
    let report = conflicts(&cli, Some(ME), &["src/a.rs"]);
    assert_eq!(paths_of(&report, "overlaps"), ["src/a.rs"]);
    let shared = conflicts(&cli, Some(ME), &[]);
    assert_eq!(paths_of(&shared, "overlaps"), ["src/b.rs"]);
}

#[test]
fn a_note_with_an_ellipsis_is_not_a_cut_board_and_codeglances_own_cuts_are() {
    let note = "- src/a.rs · codex 1 · 5 min left · \"note with … dots\"";
    assert_eq!(conflicts(&board(note, ""), None, &[])["partial"], false);
    let wrong = conflicts(&board(&format!("{note}\n... more"), ""), None, &[]);
    assert_eq!(wrong["partial"], false, "only codeglance's own cuts count");
    let long = "- src/a.rs · codex 1 · 5 min left · \"why\" … 7 more";
    assert_eq!(conflicts(&board(long, ""), None, &[])["partial"], true);
    let tail = "… 12 more lines past 65536 bytes (narrow the path)";
    assert_eq!(conflicts(&board(ONE, tail), None, &[])["partial"], true);
    let words = "… 12 more lines of nothing";
    assert_eq!(conflicts(&board(ONE, words), None, &[])["partial"], false);
}

#[test]
fn a_path_is_found_from_the_folder_it_is_typed_in_and_by_whole_components() {
    let cli = board(
        "- sub/b.rs · codex 1 · 5 min left\n- src/ab.rs · codex 2 · 5 min left\n- src/a/inner.rs · codex 3 · 5 min left",
        "",
    );
    let root = cli.world.root();
    let from_sub = ask(&cli, &root.join("sub"), None, &["conflicts", "b.rs"]);
    assert_eq!(paths_of(&from_sub, "overlaps"), ["sub/b.rs"]);
    let above = ask(&cli, &root.join("sub"), None, &["conflicts", "../src/a"]);
    assert_eq!(paths_of(&above, "overlaps"), ["src/a/inner.rs"]);
    let typed = conflicts(&cli, None, &["./src/a"]);
    assert_eq!(paths_of(&typed, "overlaps"), ["src/a/inner.rs"]);
}

#[test]
fn a_linked_spelling_of_the_folder_meets_the_claim_and_a_path_outside_meets_none() {
    let cli = board("- sub/b.rs · codex 1 · 5 min left", "");
    let link: PathBuf = cli.world.home.join("link");
    symlink(cli.world.root(), &link).unwrap();
    let through = link.join("sub/b.rs");
    let report = conflicts(&cli, None, &[through.to_str().unwrap()]);
    assert_eq!(paths_of(&report, "overlaps"), ["sub/b.rs"]);
    let outside = conflicts(&cli, None, &["/etc/hosts", "../../elsewhere"]);
    assert!(paths_of(&outside, "overlaps").is_empty());
}

#[test]
fn the_repository_root_names_every_claim_on_purpose() {
    let cli = board(
        "- sub/b.rs · codex 1 · 5 min left\n- src/a.rs · codex 2 · 5 min left",
        "",
    );
    let report = conflicts(&cli, None, &["."]);
    assert_eq!(paths_of(&report, "overlaps"), ["src/a.rs", "sub/b.rs"]);
}

#[test]
fn a_cut_history_line_hides_no_claim_and_is_no_cut_board() {
    let history = "New:\n- 86 min ago · codex 1 claimed a.rs, b.rs: \"merge\" … 5 more";
    let report = conflicts(&board(ONE, history), None, &[]);
    assert_eq!(report["partial"], false);
    let cut_claim = "- src/b.rs · codex 2 · 5 min left · \"why\" … 3 more";
    let report = conflicts(&board(&format!("{ONE}\n{cut_claim}"), history), None, &[]);
    assert_eq!(report["partial"], true);
}

const TWO: &str = "- src/a.rs · claude-code 111 · session abc12345 · 5 min left\n- src/a.rs · codex 222 · session dede5678 · 5 min left";

fn with_env(cli: &Cli, env: &[(&str, &str)]) -> Value {
    ask_with(cli, &cli.world.root(), env, &["conflicts", "src/a.rs"])
}

#[test]
fn the_codex_id_alone_hides_its_own_claim() {
    let cli = board("- src/a.rs · codex 222 · session dede5678 · 5 min left", "");
    let report = with_env(&cli, &[(CODEX_VAR, CODEX_ME)]);
    assert!(paths_of(&report, "overlaps").is_empty());
    assert_eq!(paths_of(&report, "own"), ["src/a.rs"]);
}

#[test]
fn both_ids_set_hide_the_claim_of_either() {
    let both = [(CLAUDE_VAR, ME), (CODEX_VAR, CODEX_ME)];
    for row in [
        "- src/a.rs · claude-code 111 · session abc12345 · 5 min left",
        "- src/a.rs · codex 222 · session dede5678 · 5 min left",
    ] {
        let report = with_env(&board(row, ""), &both);
        assert!(paths_of(&report, "overlaps").is_empty(), "{row}");
        assert_eq!(paths_of(&report, "own"), ["src/a.rs"], "{row}");
    }
    let report = with_env(&board(TWO, ""), &both);
    assert!(paths_of(&report, "overlaps").is_empty());
}

#[test]
fn both_ids_set_still_flag_a_third_session() {
    let both = [(CLAUDE_VAR, ME), (CODEX_VAR, CODEX_ME)];
    let cli = board(
        &format!("{TWO}\n- src/a.rs · codex 333 · session 99990000 · 5 min left"),
        "",
    );
    let report = with_env(&cli, &both);
    assert_eq!(
        report["overlaps"],
        json!([{"path": "src/a.rs", "owners": ["codex 333 · session 99990000"]}])
    );
}

#[test]
fn the_other_agents_id_does_not_hide_a_claim_and_neither_does_none() {
    let cli = board("- src/a.rs · codex 222 · session dede5678 · 5 min left", "");
    for env in [&[(CLAUDE_VAR, ME)][..], &[]] {
        let report = with_env(&cli, env);
        assert_eq!(paths_of(&report, "overlaps"), ["src/a.rs"]);
        assert!(paths_of(&report, "own").is_empty());
    }
}

#[test]
fn an_empty_variable_is_no_id() {
    let cli = board("- src/a.rs · codex 222 · session dede5678 · 5 min left", "");
    let report = with_env(&cli, &[(CODEX_VAR, ""), (CLAUDE_VAR, "")]);
    assert_eq!(paths_of(&report, "overlaps"), ["src/a.rs"]);
}
