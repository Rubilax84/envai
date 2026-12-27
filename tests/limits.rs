//! A Claude profile's five hours and week, end to end over transcripts on
//! disk: which files are read, what is kept between reads and for how
//! long, who may read what is kept, and the line `list` and `status` print.
mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use envai::core::limits::{self, ASKED_AGAIN, FRESH, Limits, Source};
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

/// Nobody is signed in: the transcripts are all there is.
struct Nobody;

impl Source for Nobody {
    fn has_account(&self, _: &Path) -> bool {
        false
    }

    fn limits(&self, _: &Path, _: i64) -> Option<Limits> {
        panic!("nobody is there to be asked")
    }
}

fn estimated(home: &Path, cache: &Path, now: SystemTime) -> Option<Limits> {
    limits::of(&Nobody, home, cache, now, ASKED_AGAIN)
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
    let found = estimated(&p.home, &p.cache, p.now).unwrap();
    assert_eq!(found.five_hours.used, 120);
    assert_eq!(
        found.week.used, 123,
        "a file untouched for 9 days is not read"
    );
    assert!(found.five_hours.resets.is_some() && !found.five_hours.reached);
    assert_eq!(
        estimated(&p.world.home.join(".nothing"), &p.cache, p.now),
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
    let found = estimated(&p.home, &p.cache, p.now).unwrap();
    assert!(found.five_hours.reached);
    assert_eq!(found.five_hours.resets, Some(resets_at as i64));
}

#[test]
fn an_answer_is_kept_briefly_and_only_what_was_written_since_is_read() {
    let p = profile();
    let file = p.transcript("a.jsonl");
    append(&file, &[used(p.ago(10), "m1", 7)]);
    assert_eq!(estimated(&p.home, &p.cache, p.now).unwrap().week.used, 7);
    append(&file, &[used(p.ago(5), "m2", 3)]);
    let soon = p.now + FRESH - Duration::from_secs(1);
    assert_eq!(
        estimated(&p.home, &p.cache, soon).unwrap().week.used,
        7,
        "still fresh"
    );
    let later = p.now + FRESH;
    assert_eq!(estimated(&p.home, &p.cache, later).unwrap().week.used, 10);
    // What was read is kept: a line rewritten in place is not read again.
    let kept = fs::read_to_string(&file)
        .unwrap()
        .replace("\"output_tokens\":7", "\"output_tokens\":9");
    fs::write(&file, kept).unwrap();
    let again = later + FRESH;
    assert_eq!(estimated(&p.home, &p.cache, again).unwrap().week.used, 10);
    let behind = p.now - Duration::from_secs(1);
    let found = estimated(&p.home, &p.cache, behind).unwrap();
    assert_eq!(found.week.used, 10, "a clock set back works it out again");
    fs::remove_file(&file).unwrap();
    assert_eq!(
        estimated(&p.home, &p.cache, again + FRESH)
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
    estimated(&p.home, &p.cache, p.now).unwrap();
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
    assert_eq!(estimated(&p.home, &p.cache, p.now).unwrap().week.used, 7);
    let other = profile();
    assert_ne!(other.home, p.home);
    let elsewhere = estimated(&p.world.home.join("other/.claude"), &p.cache, p.now);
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
    estimated(&p.home, &p.cache, p.now).unwrap();
    let files = kept(&p)["files"].clone();
    let minutes = &files[first.to_str().unwrap()]["minutes"];
    assert_eq!(
        minutes.as_object().unwrap().len(),
        1,
        "9 days back is not kept: {minutes}"
    );
    fs::remove_file(&second).unwrap();
    estimated(&p.home, &p.cache, p.now + FRESH).unwrap();
    let files = kept(&p)["files"].clone();
    assert!(files.get(second.to_str().unwrap()).is_none(), "{files}");

    let dir = p.cache.join("limits");
    let file = fs::read_dir(&dir).unwrap().flatten().next().unwrap().path();
    let mut other = kept(&p);
    other["version"] = json!(0);
    other["limits"]["week"]["used"] = json!(999);
    fs::write(&file, other.to_string()).unwrap();
    let found = estimated(&p.home, &p.cache, p.now + FRESH).unwrap();
    assert_eq!(found.week.used, 7, "another version's answer is not given");
}

#[test]
fn what_an_older_envai_read_of_the_transcripts_is_not_read_again() {
    let p = profile();
    append(&p.transcript("a.jsonl"), &[used(p.ago(10), "m1", 7)]);
    estimated(&p.home, &p.cache, p.now).unwrap();
    let file = limits::kept_at(&p.cache, &p.home);
    let mut older = kept(&p);
    assert!(older.as_object_mut().unwrap().remove("heard").is_some());
    older["limits"]["week"]["used"] = json!(8);
    fs::write(&file, older.to_string()).unwrap();
    let found = estimated(&p.home, &p.cache, p.now).unwrap();
    assert_eq!(found.week.used, 8, "its file is taken as it is");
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

/// `Dec 27 at 8:40pm`, as Claude Code writes a moment.
fn in_words(at: SystemTime) -> String {
    let written = envai::core::utc::written(at);
    let number = |range: std::ops::Range<usize>| written[range].parse::<usize>().unwrap();
    let months = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let month = &months[(number(5..7) - 1) * 3..][..3];
    let (hour, half) = match number(11..13) {
        hour @ 0..12 => (hour, "am"),
        hour => (hour - 12, "pm"),
    };
    let hour = if hour == 0 { 12 } else { hour };
    format!(
        "{month} {} at {hour}:{}{half}",
        number(8..10),
        &written[14..16]
    )
}

/// A Claude that says it used `five` and `week` percent, and writes down in
/// the home folder that it was asked.
fn claude_told(five: u8, week: u8) -> String {
    let after = |hours: u64| in_words(SystemTime::now() + Duration::from_secs(hours * 3600));
    let result = format!(
        "Current session: {five}% used · 1h of 5h · resets {} (UTC)\n\
         Current week (all models): {week}% used · resets {} (UTC)\n\
         Current week (Fable): 99% used",
        after(3),
        after(50)
    );
    let answer = json!({"is_error": false, "num_turns": 0, "result": result});
    format!(
        "#!/bin/sh\necho \"$0|${{CLAUDE_CONFIG_DIR-}}|$*\" >> \"$HOME/calls\"\nprintf '%s' '{answer}'\n"
    )
}

const ASKED: &str = "-p /usage --output-format json --no-session-persistence --safe-mode --tools ";

/// A home where `main` is signed in and its Claude is the one on `PATH`.
struct Asked {
    world: World,
}

impl Asked {
    fn new(claude: &str) -> Self {
        let world = World::new();
        write_account(&world, ".claude", "alice@example.com");
        let file = world.write("usual/claude", "");
        write_script(&file, claude);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        Self { world }
    }

    /// What envai printed, and what each Claude it started was told.
    fn run(&self, args: &[&str]) -> (String, Vec<String>) {
        let home = self.world.home.to_str().unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_envai"))
            .args(args)
            .current_dir(self.world.root())
            .env_clear()
            .env("PATH", format!(".:{home}/usual:/usr/bin:/bin"))
            .env("HOME", home)
            .env("ANTHROPIC_API_KEY", "a-key-of-the-shell")
            .env("HTTPS_PROXY", "http://proxy.example.com")
            .env("DISABLE_TELEMETRY", "1")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        let text = String::from_utf8(text).unwrap();
        assert!(out.status.success(), "{args:?}: {text}");
        let calls = self.world.home.join("calls");
        let told = fs::read_to_string(&calls).unwrap_or_default();
        let _ = fs::remove_file(calls);
        let told = told.lines().map(|line| line.replace(home, "~"));
        (text, told.collect())
    }

    /// The usage of the one profile called `name`.
    fn usage(&self, name: &str) -> (Value, Vec<String>) {
        let (text, calls) = self.run(&["limits", "--json"]);
        let rows: Value = serde_json::from_str(&text).unwrap();
        let mut rows = rows.as_array().unwrap().iter();
        let row = rows.find(|row| row["profile"] == name).unwrap();
        (row["usage"].clone(), calls)
    }

    /// A folder with a Claude of its own that says `script`, signed in.
    fn folder(&self, script: &str) -> envai::core::nest::Nest {
        let (nest, mut record) = self.world.installed(script);
        record.config.channel = "2.1.330".parse().unwrap();
        let registry = self.world.paths.registry_file();
        envai::core::registry::RegistryStore::new(registry)
            .update(|it| Ok(it.nests.insert(nest.root().into(), record)))
            .unwrap();
        let profile = self.world.under_home(&nest.profile());
        write_account(&self.world, &profile, "bob@example.com");
        nest
    }

    fn age(&self, by: Duration) {
        let file = limits::kept_at(
            &self.world.paths.cache_dir,
            &self.world.home.join(".claude"),
        );
        let mut kept: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        let earlier = kept["heard"]["asked"].as_u64().unwrap() - by.as_secs();
        kept["heard"]["asked"] = json!(earlier);
        kept["heard"]["told"]["observed"] = json!(earlier);
        fs::write(&file, kept.to_string()).unwrap();
    }
}

#[test]
fn claude_itself_tells_the_limits_and_is_asked_again_only_once_they_are_old() {
    let here = Asked::new(&claude_told(12, 34));
    let before = envai::core::utc::unix_seconds(SystemTime::now());
    let (usage, calls) = here.usage("main");
    assert_eq!(calls, [format!("~/usual/claude||{ASKED}")]);
    assert_eq!(usage["source"], "server");
    let windows = &usage["windows"];
    assert_eq!(windows["five_hours"]["reported"], 12);
    assert_eq!(windows["week"]["reported"], 34);
    assert_eq!(windows["five_hours"]["reached"], false);
    let resets = |name: &str| windows[name]["resets"].as_i64().unwrap() - before;
    assert!((3 * 3600 - 60..3 * 3600 + 60).contains(&resets("five_hours")));
    assert!((50 * 3600 - 60..50 * 3600 + 60).contains(&resets("week")));
    assert!(windows["observed"].as_i64().unwrap() >= before);

    let (text, calls) = here.run(&["limits"]);
    assert!(calls.is_empty(), "kept: {calls:?}");
    assert!(text.contains("5 h 12%, resets in 2"), "{text}");
    assert!(text.contains("(as Anthropic counts it)"), "{text}");
    here.age(ASKED_AGAIN);
    let (text, calls) = here.run(&["list"]);
    assert!(calls.is_empty(), "a list is not worth a wait: {calls:?}");
    let aged = "(as Anthropic counts it, 5\u{a0}min ago)";
    assert!(text.contains(aged), "{text}");
    let (text, calls) = here.run(&["status", "main"]);
    assert_eq!(calls.len(), 1, "old for one looked at: {text}");
    assert!(text.contains("(as Anthropic counts it)"), "{text}");
    here.age(limits::AT_A_GLANCE);
    assert_eq!(here.run(&["list"]).1.len(), 1, "old for a list too");
}

#[test]
fn a_profile_with_a_claude_of_its_own_is_asked_through_that_one() {
    let here = Asked::new(&claude_told(12, 34));
    let nest = here.folder(&claude_told(56, 78));
    let (usage, calls) = here.usage("app");
    assert_eq!(usage["windows"]["five_hours"]["reported"], 56);
    let own = "~/work/app/.envai/bin/claude|~/work/app/.envai/home|";
    assert!(calls.contains(&format!("{own}{ASKED}")), "{calls:?}");
    assert_eq!(calls.len(), 2, "each once: {calls:?}");
    let (usual, _) = here.usage("main");
    assert_eq!(usual["windows"]["five_hours"]["reported"], 12);

    // Another program in its place is not run, nor is another Claude.
    limits::forget(&here.world.paths.cache_dir, &nest.profile());
    write_script(&nest.binary(), &claude_told(1, 2));
    let (usage, calls) = here.usage("app");
    assert_eq!((usage, calls.len()), (json!({"source": "unavailable"}), 0));
}

#[test]
fn one_profile_looked_at_is_asked_through_its_own_claude_too() {
    let here = Asked::new(&claude_told(12, 34));
    here.folder(&claude_told(56, 78));
    let (text, calls) = here.run(&["status", "app"]);
    assert!(text.contains("5 h 56%"), "{text}");
    let asked = |call: &&String| call.ends_with(ASKED);
    let asked: Vec<_> = calls.iter().filter(asked).collect();
    assert_eq!(asked.len(), 1, "{calls:?}");
    assert!(asked[0].starts_with("~/work/app/.envai/bin/claude|"));
}

#[test]
fn a_claude_asked_gets_the_way_out_and_what_was_switched_off_and_no_key() {
    let here = Asked::new("#!/bin/sh\nenv > \"$HOME/env\"\n");
    here.usage("main");
    let env = fs::read_to_string(here.world.home.join("env")).unwrap();
    let has = |line: &str| env.lines().any(|it| it == line);
    assert!(has("HTTPS_PROXY=http://proxy.example.com"), "{env}");
    assert!(has("DISABLE_TELEMETRY=1"), "{env}");
    assert!(!env.contains("ANTHROPIC") && !env.contains(":.:"), "{env}");
}

#[test]
fn a_claude_of_a_folder_git_could_replace_is_not_asked() {
    let here = Asked::new(&claude_told(12, 34));
    let nest = here.folder(&claude_told(56, 78));
    git(nest.root(), &["init", "-q"]);
    git(nest.root(), &["add", "-f", ".envai/home/.claude.json"]);
    let (usage, calls) = here.usage("app");
    assert_eq!(usage, json!({"source": "unavailable"}));
    assert_eq!(calls.len(), 1, "the usual one alone: {calls:?}");
}

#[test]
fn nobody_signed_in_starts_no_claude() {
    let here = Asked::new(&claude_told(12, 34));
    here.world.write(".claude.json", "{}");
    let (usage, calls) = here.usage("main");
    assert_eq!((usage, calls.len()), (json!({"source": "unavailable"}), 0));
}
