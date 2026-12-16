//! A Claude profile's five hours and week, end to end over transcripts on
//! disk: which files are read, what is kept between reads and for how
//! long, who may read what is kept, and the line `list` and `status` print.
mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use envai::core::limits::{self, FRESH};
use serde_json::{Value, json};
use support::*;

fn stamp(time: SystemTime) -> String {
    format!("{}Z", envai::core::utc::written(time))
}

fn used(at: SystemTime, id: &str, tokens: u64) -> Value {
    json!({"type": "assistant", "timestamp": stamp(at),
        "message": {"id": id, "content": [{"type": "text", "text": "the words said"}],
            "usage": {"output_tokens": tokens}}})
}

fn append(path: &Path, lines: &[Value]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = fs::read_to_string(path).unwrap_or_default();
    for line in lines {
        text.push_str(&format!("{line}\n"));
    }
    fs::write(path, text).unwrap();
}

fn written(path: &Path, at: SystemTime) {
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(at)
        .unwrap();
}

struct Profile {
    world: World,
    home: PathBuf,
    cache: PathBuf,
    now: SystemTime,
}

fn profile() -> Profile {
    let world = World::new();
    let home = world.home.join(".claude");
    let cache = world.home.join("cache");
    Profile {
        world,
        home,
        cache,
        now: SystemTime::now(),
    }
}

impl Profile {
    fn transcript(&self, name: &str) -> PathBuf {
        self.home.join("projects/-work-app").join(name)
    }

    fn ago(&self, minutes: u64) -> SystemTime {
        self.now - Duration::from_secs(minutes * 60)
    }
}

#[test]
fn the_windows_count_every_transcript_of_the_week_and_its_subagents() {
    let p = profile();
    append(&p.transcript("a.jsonl"), &[used(p.ago(30), "m1", 100)]);
    append(
        &p.transcript("a/subagents/agent-1.jsonl"),
        &[used(p.ago(20), "s1", 20)],
    );
    append(
        &p.transcript("b.jsonl"),
        &[used(p.ago(3 * 24 * 60), "m2", 3)],
    );
    let old = p.transcript("old.jsonl");
    append(&old, &[used(p.ago(60), "m3", 5000)]);
    written(&old, p.ago(9 * 24 * 60));
    let found = limits::of(&p.home, &p.cache, p.now).unwrap();
    assert_eq!(found.five_hours.used, 120);
    assert_eq!(
        found.week.used, 123,
        "a file untouched for 9 days is not read"
    );
    assert!(found.five_hours.resets.is_some() && !found.five_hours.reached);
    assert_eq!(
        limits::of(&p.world.home.join(".nothing"), &p.cache, p.now),
        None
    );
}

#[test]
fn a_recorded_limit_is_reached_until_its_reset() {
    let p = profile();
    let resets = p.now + Duration::from_secs(3600);
    let resets_at = resets
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    append(
        &p.transcript("a.jsonl"),
        &[json!({"type": "assistant", "timestamp": stamp(p.ago(5)),
        "isApiErrorMessage": true, "error": "rate_limit",
        "quotaLimits": {"status": "rejected", "resetsAt": resets_at, "rateLimitType": "five_hour"}})],
    );
    let found = limits::of(&p.home, &p.cache, p.now).unwrap();
    assert!(found.five_hours.reached);
    assert_eq!(found.five_hours.resets, Some(resets_at as i64));
}

#[test]
fn an_answer_is_kept_briefly_and_only_what_was_written_since_is_read() {
    let p = profile();
    let file = p.transcript("a.jsonl");
    append(&file, &[used(p.ago(10), "m1", 7)]);
    assert_eq!(limits::of(&p.home, &p.cache, p.now).unwrap().week.used, 7);
    append(&file, &[used(p.ago(5), "m2", 3)]);
    let soon = p.now + FRESH - Duration::from_secs(1);
    assert_eq!(
        limits::of(&p.home, &p.cache, soon).unwrap().week.used,
        7,
        "still fresh"
    );
    let later = p.now + FRESH;
    assert_eq!(limits::of(&p.home, &p.cache, later).unwrap().week.used, 10);
    // What was read is kept: a line rewritten in place is not read again.
    let kept = fs::read_to_string(&file)
        .unwrap()
        .replace("\"output_tokens\":7", "\"output_tokens\":9");
    fs::write(&file, kept).unwrap();
    let again = later + FRESH;
    assert_eq!(limits::of(&p.home, &p.cache, again).unwrap().week.used, 10);
    let behind = p.now - Duration::from_secs(1);
    let found = limits::of(&p.home, &p.cache, behind).unwrap();
    assert_eq!(found.week.used, 10, "a clock set back works it out again");
    fs::remove_file(&file).unwrap();
    assert_eq!(
        limits::of(&p.home, &p.cache, again + FRESH)
            .unwrap()
            .week
            .used,
        0,
        "gone, forgotten"
    );
}

#[test]
fn what_is_kept_only_its_owner_reads_and_a_broken_file_starts_afresh() {
    let p = profile();
    append(&p.transcript("a.jsonl"), &[used(p.ago(10), "m1", 7)]);
    limits::of(&p.home, &p.cache, p.now).unwrap();
    let dir = p.cache.join("limits");
    let kept: Vec<_> = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(
        fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(&kept[0]).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let text = fs::read_to_string(&kept[0]).unwrap();
    assert!(
        !text.contains("words said") && !text.contains("assistant"),
        "no message is kept: {text}"
    );
    fs::write(&kept[0], "{not json").unwrap();
    assert_eq!(limits::of(&p.home, &p.cache, p.now).unwrap().week.used, 7);
    let other = profile();
    assert_ne!(other.home, p.home);
    let elsewhere = limits::of(&p.world.home.join("other/.claude"), &p.cache, p.now);
    assert_eq!(elsewhere, None, "another profile has a file of its own");
}

#[test]
fn list_and_status_say_the_windows_of_a_claude_profile() {
    let world = World::new();
    write_account(&world, ".claude", "alice@example.com");
    let now = SystemTime::now() - Duration::from_secs(600);
    append(
        &world.home.join(".claude/projects/-work-app/a.jsonl"),
        &[used(now, "m1", 4200)],
    );
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_envai"))
            .args(args)
            .current_dir(world.root())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &world.home)
            .env("ENVAI_DIR", world.home.join(".envai"))
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    for args in [&["list"][..], &["status", "main"]] {
        let text = run(args);
        assert!(
            text.contains("5 h 4k tokens, resets in 4"),
            "{args:?}: {text}"
        );
        let week = "week 4k tokens, reset not known (tokens counted from its transcripts)";
        assert!(text.contains(week), "{args:?}: {text}");
    }
    assert!(run(&["status", "main"]).contains("Limits"));
    let json = run(&["list", "--json"]);
    assert!(
        !json.contains("tokens"),
        "the json says what it always said: {json}"
    );
}

fn kept(p: &Profile) -> Value {
    let dir = p.cache.join("limits");
    let file = fs::read_dir(&dir).unwrap().flatten().next().unwrap().path();
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

#[test]
fn the_store_keeps_only_the_week_and_the_transcripts_still_there_and_its_own_version() {
    let p = profile();
    let first = p.transcript("a.jsonl");
    let second = p.transcript("b.jsonl");
    append(
        &first,
        &[used(p.ago(9 * 24 * 60), "m0", 50), used(p.ago(10), "m1", 7)],
    );
    append(&second, &[used(p.ago(10), "m2", 1)]);
    limits::of(&p.home, &p.cache, p.now).unwrap();
    let files = kept(&p)["files"].clone();
    let minutes = &files[first.to_str().unwrap()]["minutes"];
    assert_eq!(
        minutes.as_object().unwrap().len(),
        1,
        "9 days back is not kept: {minutes}"
    );
    fs::remove_file(&second).unwrap();
    limits::of(&p.home, &p.cache, p.now + FRESH).unwrap();
    let files = kept(&p)["files"].clone();
    assert!(files.get(second.to_str().unwrap()).is_none(), "{files}");

    let dir = p.cache.join("limits");
    let file = fs::read_dir(&dir).unwrap().flatten().next().unwrap().path();
    let mut other = kept(&p);
    other["version"] = json!(0);
    other["limits"]["week"]["used"] = json!(999);
    fs::write(&file, other.to_string()).unwrap();
    let found = limits::of(&p.home, &p.cache, p.now + FRESH).unwrap();
    assert_eq!(found.week.used, 7, "another version's answer is not given");
}

#[test]
fn a_codex_homes_stamp_follows_its_newest_rollout_and_only_that() {
    use envai::core::usage::codex_stamp;
    let world = World::new();
    let home = world.home.join(".codex");
    assert_eq!(codex_stamp(&home), None, "no sessions folder");
    let older = world.write(".codex/sessions/2026/12/05/rollout-a.jsonl", "{}\n");
    let newer = world.write(".codex/sessions/2026/12/05/rollout-b.jsonl", "{}\n");
    written(&older, SystemTime::now() - Duration::from_secs(600));
    written(&newer, SystemTime::now() - Duration::from_secs(300));
    let first = codex_stamp(&home).unwrap();
    assert_eq!(first.path, newer);
    assert_eq!(codex_stamp(&home).unwrap(), first, "nothing written");

    written(&older, SystemTime::now() - Duration::from_secs(500));
    assert_eq!(
        codex_stamp(&home).unwrap(),
        first,
        "an older one touched, still older"
    );

    let mut text = fs::read_to_string(&newer).unwrap();
    text.push_str("{}\n");
    fs::write(&newer, text).unwrap();
    written(&newer, SystemTime::now() - Duration::from_secs(300));
    assert_ne!(codex_stamp(&home).unwrap(), first, "the newest grew");

    written(&older, SystemTime::now());
    assert_eq!(
        codex_stamp(&home).unwrap().path,
        older,
        "a resumed one is newest"
    );
}
