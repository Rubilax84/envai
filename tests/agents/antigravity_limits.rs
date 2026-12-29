//! Antigravity's limits, end to end over a fake `agy`: what it is started
//! with, where, how often, and what `envai limits` prints of its answer.

use std::fs;

use crate::support::cli::Cli;
use crate::support::write_script;
use serde_json::Value;

const TOKEN: &str = ".gemini/antigravity-cli/antigravity-oauth-token";
const ANSWER: &str = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
{"name":"Gemini Models","buckets":[
 {"window":"weekly","remaining_fraction":0.25,"reset_time":"2999-12-20T11:14:03Z"},
 {"window":"5h","remaining_fraction":0.9,"reset_time":"2999-12-20T13:19:03Z"}]},
{"name":"Claude and GPT models","buckets":[{"window":"weekly","remaining_fraction":1}]}]}}}"#;

/// A home whose `agy` runs `then` after it wrote down how it was started.
fn with_agy(then: &str) -> Cli {
    let cli = Cli::new();
    let file = cli.world.home.join("usual/agy");
    fs::remove_file(&file).unwrap();
    let script = format!("#!/bin/sh\necho \"$PWD: $*\" >> \"$HOME/asked\"\n{then}\n");
    write_script(&file, &script);
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    cli
}

fn answering() -> Cli {
    with_agy(&format!("cat <<'END'\n{ANSWER}\nEND"))
}

fn limits(cli: &Cli, more: &[&str]) -> String {
    let args = [&["limits", "--agent", "agy"], more].concat();
    let output = cli.envai(&args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn agys_own_answer_is_said_and_asked_for_once_outside_any_project() {
    let cli = answering();
    cli.world.write(TOKEN, "token");
    let text = limits(&cli, &[]);
    for said in [
        "Gemini 5h 10% used, reset 2999-12-20T13:19:03",
        "Gemini 7d 75% used, reset 2999-12-20T11:14:03",
        "Claude and GPT 7d 0% used · observed",
    ] {
        assert!(text.contains(said), "{said}\n{text}");
    }
    let json: Value = serde_json::from_str(&limits(&cli, &["--json"])).unwrap();
    let usage = &json[0]["usage"];
    assert_eq!(usage["source"], "reported");
    assert_eq!(usage["windows"][0]["group"], "Gemini");
    assert_eq!(usage["windows"][1]["percent"], 75.0);
    assert_eq!(
        cli.file("asked"),
        "/: --log-file=/dev/null usage --json\n",
        "the second look is answered from what was kept"
    );
}

#[test]
fn agy_is_not_started_where_nobody_is_signed_in() {
    let cli = answering();
    cli.world.write(TOKEN, "");
    assert!(!limits(&cli, &[]).contains("Gemini"));
    assert_eq!(cli.file("asked"), "");
}

#[test]
fn an_agy_that_fails_leaves_what_the_disk_tells() {
    let cli = with_agy(&format!("cat <<'END'\n{ANSWER}\nEND\nexit 1"));
    cli.world.write(TOKEN, "token");
    cli.world
        .write(".gemini/antigravity-cli/brain/keep/empty", "");
    let text = limits(&cli, &[]);
    assert!(
        text.contains("quota unavailable · 0 session files"),
        "{text}"
    );
    assert!(cli.file("asked").contains("usage"), "it was asked");
}
