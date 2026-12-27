mod support;

use std::fs::File;
use std::path::Path;
use std::time::{Duration, SystemTime};

use envai::core::talks::{Talk, recent};
use support::*;

/// A conversation of so many minutes ago.
fn write(world: &World, path: &str, minutes: u64, lines: &[&str]) {
    let path = world.write(&format!("p/projects/{path}"), &(lines.join("\n") + "\n"));
    let at = SystemTime::now() - Duration::from_secs(minutes * 60);
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

fn all(world: &World) -> Vec<Talk> {
    recent(&world.home.join("p"), 50)
}

fn titles(world: &World) -> Vec<String> {
    all(world).into_iter().map(|talk| talk.title).collect()
}

const HELLO: &str = r#"{"type":"user","cwd":"/w/app","message":{"content":"hello\n  there"}}"#;

#[test]
fn the_newest_come_first_and_no_more_than_asked_for() {
    let world = World::new();
    write(&world, "-w-app/a.jsonl", 20, &[HELLO]);
    write(&world, "-w-other/b.jsonl", 10, &[HELLO]);
    write(&world, "-w-app/c.jsonl", 30, &[HELLO]);
    let ids: Vec<_> = all(&world).into_iter().map(|talk| talk.id).collect();
    assert_eq!(ids, ["b", "a", "c"]);
    let two = recent(&world.home.join("p"), 2);
    assert_eq!(two.len(), 2);
    assert_eq!(two[1].id, "a");
    assert_eq!(two[0].folder, Path::new("/w/app"));
    assert_eq!(two[0].title, "hello there");
    assert_eq!(recent(&world.home.join("none"), 2), []);
    let agents = HELLO.replace("{\"type", "{\"isSidechain\":true,\"type");
    write(&world, "-w-app/d.jsonl", 1, &[&agents]);
    let one = recent(&world.home.join("p"), 1);
    assert_eq!(one[0].id, "b", "what is passed by takes nobody's place");
}

#[test]
fn a_title_a_person_gave_goes_before_the_others() {
    let world = World::new();
    let own = r#"{"type":"ai-title","aiTitle":"own"}"#;
    let newer = r#"{"type":"ai-title","aiTitle":"newer"}"#;
    let last = r#"{"type":"last-prompt","lastPrompt":"last"}"#;
    let custom = r#"{"type":"custom-title","customTitle":"custom"}"#;
    let empty = r#"{"type":"ai-title"}"#;
    let no_custom = r#"{"type":"custom-title"}"#;
    let no_last = r#"{"type":"last-prompt"}"#;
    write(
        &world,
        "-w-app/a.jsonl",
        1,
        &[HELLO, own, custom, newer, last, no_custom],
    );
    write(
        &world,
        "-w-app/b.jsonl",
        2,
        &[HELLO, own, newer, empty, last],
    );
    write(&world, "-w-app/c.jsonl", 3, &[HELLO, last, no_last]);
    let later = HELLO.replace("hello", "later");
    write(&world, "-w-app/d.jsonl", 4, &[HELLO, &later]);
    assert_eq!(
        titles(&world),
        ["custom", "newer", "hello there", "hello there"]
    );
}

#[test]
fn what_was_said_for_a_person_is_no_title() {
    let world = World::new();
    let meta = r#"{"type":"user","cwd":"/w/app","isMeta":true,"message":{"content":"meta"}}"#;
    let command = r#"{"type":"user","cwd":"/w/app","message":{"content":"<command-name>x"}}"#;
    let result = r#"{"type":"user","cwd":"/w/app","message":{"content":[{"type":"tool_result"}]}}"#;
    write(
        &world,
        "-w-app/a.jsonl",
        1,
        &[meta, command, result, "half a li", HELLO],
    );
    write(&world, "-w-app/b.jsonl", 2, &[meta]);
    assert_eq!(titles(&world), ["hello there"]);
}

fn said(content: serde_json::Value) -> String {
    let message = serde_json::json!({ "content": content });
    serde_json::json!({"type": "user", "cwd": "/w/app", "message": message}).to_string()
}

#[test]
fn without_a_title_it_is_the_first_message_in_whatever_form_it_is_kept() {
    let world = World::new();
    let image = serde_json::json!({"type": "image", "source": {}});
    let parts = serde_json::json!([image, {"type": "text", "text": "Look at\n this  page"}]);
    let shell = said("<bash-input>ls -la</bash-input>".into());
    let reminder = said("<system-reminder>x</system-reminder>".into());
    let tag = said("<some-tool-says>x</some-tool-says>".into());
    write(&world, "-w-app/a.jsonl", 1, &[&said(parts), HELLO]);
    write(
        &world,
        "-w-app/b.jsonl",
        2,
        &[&shell, &reminder, &tag, HELLO],
    );
    assert_eq!(titles(&world), ["Look at this page", "hello there"]);
}

/// The first message may be past what is read of a long one.
#[test]
fn the_last_prompt_stands_in_for_a_first_message_that_is_not_read() {
    let world = World::new();
    let last =
        |text: &str| serde_json::json!({"type": "last-prompt", "lastPrompt": text}).to_string();
    let meta = r#"{"type":"user","cwd":"/w/app","isMeta":true,"message":{"content":"meta"}}"#;
    write(&world, "-w-app/a.jsonl", 1, &[meta, &last("the last")]);
    write(
        &world,
        "-w-app/b.jsonl",
        2,
        &[meta, &last("<command-name>x")],
    );
    assert_eq!(titles(&world), ["the last"]);
}

#[test]
fn a_secret_is_masked_before_a_message_is_cut() {
    let world = World::new();
    let secret = format!("ghp_{}", "a1B2".repeat(9));
    let text = format!("{} {secret}", "x".repeat(105));
    write(&world, "-w-app/a.jsonl", 1, &[&said(text.clone().into())]);
    let last = serde_json::json!({"type": "last-prompt", "lastPrompt": text}).to_string();
    let meta = r#"{"type":"user","cwd":"/w/app","isMeta":true,"message":{"content":"meta"}}"#;
    write(&world, "-w-app/b.jsonl", 2, &[meta, &last]);
    let masked = format!("{} [masked]", "x".repeat(105));
    assert_eq!(titles(&world), [masked.clone(), masked]);
}

#[test]
fn only_a_persons_own_are_there() {
    let world = World::new();
    let with =
        |name: &str, value: &str| HELLO.replace("{\"type", &format!("{{\"{name}\":{value},\"type"));
    let agents = with("isSidechain", "true");
    let persons = with("isSidechain", "false");
    let programs = with("entrypoint", "\"sdk-cli\"");
    let typed = with("entrypoint", "\"cli\"");
    write(&world, "-w-app/agents.jsonl", 1, &[&agents]);
    write(&world, "-w-app/programs.jsonl", 2, &[&programs]);
    write(
        &world,
        "-w-app/on.jsonl",
        3,
        &[HELLO, r#"{"type":"continued-in"}"#],
    );
    let asked = envai::core::room::guests::prompt("plan", "Claude", 4);
    let member = serde_json::json!({
        "type": "user", "cwd": "/w/app", "entrypoint": "claude-desktop",
        "message": {"content": asked},
    });
    let named = r#"{"type":"ai-title","aiTitle":"Discuss the plan"}"#;
    write(
        &world,
        "-w-app/member.jsonl",
        2,
        &[&member.to_string(), named],
    );
    write(&world, "-w-app/bad id.jsonl", 4, &[HELLO]);
    write(&world, "-w-app/--help.jsonl", 4, &[HELLO]);
    write(&world, "-w-app/notes.txt", 5, &[HELLO]);
    write(&world, "-w-app/dir.jsonl/x", 6, &[HELLO]);
    write(
        &world,
        "-w-app/mixed.jsonl",
        7,
        &[&persons, &typed, &agents, &programs],
    );
    let ids: Vec<_> = all(&world).into_iter().map(|talk| talk.id).collect();
    assert_eq!(ids, ["mixed"], "the first line that says so counts");
}

#[test]
fn the_folder_is_the_one_it_is_kept_under() {
    let world = World::new();
    let elsewhere = HELLO.replace("/w/app", "/w/app/inside");
    let alike = HELLO.replace("/w/app", "/w-app");
    write(&world, "-w-app/a.jsonl", 1, &[&elsewhere, HELLO, &alike]);
    write(&world, "-moved/b.jsonl", 2, &[HELLO, &elsewhere]);
    let long = format!("/{}", "x".repeat(250));
    let of_long = HELLO.replace("/w/app", &long);
    let kept = format!("-{}-abc/c.jsonl", "x".repeat(199));
    write(&world, &kept, 3, &[HELLO, &of_long]);
    write(
        &world,
        "-w-app/d.jsonl",
        4,
        &[r#"{"type":"last-prompt","lastPrompt":"x"}"#],
    );
    let folders: Vec<_> = all(&world).into_iter().map(|talk| talk.folder).collect();
    assert_eq!(folders, ["/w/app", "/w/app", &long].map(Path::new));
}

#[test]
fn of_a_long_one_the_ends_are_read() {
    let world = World::new();
    let title = |text: &str| format!(r#"{{"type":"ai-title","aiTitle":"{text}"}}"#);
    let filler = format!(r#"{{"type":"x","x":"{}"}}"#, "x".repeat(1000));
    let mut lines = vec![HELLO];
    lines.extend([filler.as_str(); 100]);
    let middle = title("middle");
    lines.push(&middle);
    lines.extend([filler.as_str(); 100]);
    write(&world, "-w-app/a.jsonl", 1, &lines);
    assert_eq!(titles(&world), ["hello there"], "the middle is not read");
    let end = title("end");
    lines.push(&end);
    write(&world, "-w-app/a.jsonl", 1, &lines);
    assert_eq!(titles(&world), ["end"]);
    let short = [HELLO, &filler, &end];
    write(&world, "-w-app/a.jsonl", 1, &short);
    assert_eq!(titles(&world), ["end"]);
    let mut lines = vec![HELLO];
    lines.extend([filler.as_str(); 70]);
    lines.push(&end);
    write(&world, "-w-app/a.jsonl", 1, &lines);
    assert_eq!(titles(&world), ["end"], "the ends meet");
    let mut rest = format!("{end}\n");
    rest += &" ".repeat(64 * 1024 - 1 - rest.len());
    let mut lines = vec![HELLO];
    lines.extend([filler.as_str(); 100]);
    lines.push(&rest);
    write(&world, "-w-app/a.jsonl", 1, &lines);
    assert_eq!(titles(&world), ["end"], "the last part begins with it");
}

#[test]
fn a_title_cannot_paint_the_screen_or_fill_it() {
    let world = World::new();
    let wild = format!(
        r#"{{"type":"ai-title","aiTitle":"\u001b[2J{}"}}"#,
        "x".repeat(500)
    );
    write(&world, "-w-app/a.jsonl", 1, &[HELLO, &wild]);
    let title = &titles(&world)[0];
    assert!(title.starts_with("\u{FFFD}[2Jx"));
    assert_eq!(title.chars().count(), 120);
}
