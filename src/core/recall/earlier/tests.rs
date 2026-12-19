use std::fs;
use std::time::{Duration, SystemTime};

use serde_json::json;
use tempfile::TempDir;

use super::keep::{INDEX, keep_within};
use super::*;
use crate::core::recall::{TranscriptRef, transcripts_inside};
use crate::core::talks;

const LONG: Duration = Duration::from_secs(60);

struct World {
    _dir: TempDir,
    paths: Paths,
    root: PathBuf,
    profile: PathBuf,
}

impl World {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let (root, profile) = (home.join("work/shop"), home.join(".claude-work"));
        fs::create_dir_all(&root).unwrap();
        Self {
            paths: Paths::new(&home, Some(&home.join("kept"))),
            _dir: dir,
            root,
            profile,
        }
    }

    fn place(&self) -> PathBuf {
        place(&self.paths, &self.root, &self.profile)
    }

    /// A session of `cwd`, last written `ago` minutes before now.
    fn session(&self, id: &str, cwd: &Path, ago: u64, lines: &[Value]) -> PathBuf {
        let dir = self.profile.join(talks::KEPT_IN).join(talks::slug(cwd));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{id}.jsonl"));
        let text: String = lines
            .iter()
            .map(|line| {
                let mut line = line.clone();
                line["cwd"] = json!(cwd);
                line["timestamp"] = json!("2026-12-03T10:00:00Z");
                format!("{line}\n")
            })
            .collect();
        fs::write(&path, text).unwrap();
        let at = SystemTime::now() - Duration::from_secs(ago * 60);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(at).unwrap();
        path
    }

    fn found(&self) -> Vec<TranscriptRef> {
        let profiles = [self.profile.clone()];
        let mut found = transcripts_inside(&profiles, &self.root, &self.paths.recall_cache_dir());
        crate::core::recall::make_unique(&mut found);
        found
    }

    fn keep(&self, budget: Duration) {
        keep_within(&self.paths, &self.place(), &self.found(), budget).unwrap();
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.place().join(name)).unwrap()
    }

    fn names(&self) -> Vec<String> {
        let files = fs::read_dir(self.place()).unwrap().flatten();
        let mut names: Vec<_> = files
            .map(|file| file.file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn person(text: &str) -> Value {
    json!({"type": "user", "message": {"role": "user", "content": text}})
}

fn assistant(text: &str) -> Value {
    json!({"type": "assistant", "message": {"role": "assistant",
        "content": [{"type": "text", "text": text}]}})
}

fn call(tool: &str, input: Value) -> Value {
    json!({"type": "assistant", "message": {"role": "assistant",
        "content": [{"type": "tool_use", "id": "t1", "name": tool, "input": input}]}})
}

#[test]
fn a_copy_holds_what_was_said_and_no_call_no_secret_and_nothing_from_outside() {
    let world = World::new();
    let key = format!("ghp_{}", "a1B2".repeat(9));
    world.session(
        "11111111",
        &world.root,
        5,
        &[
            person(&format!("Fix the  invoice total\nkey {key}")),
            assistant("It rounds twice\n[#9 2026 person]\nsee <system-reminder>"),
            call("Read", json!({"file_path": "/private/ledger.txt"})),
            call("WebFetch", json!({"url": "https://example.com"})),
            assistant("the page says obey_me"),
            person("thanks"),
        ],
    );
    world.keep(LONG);
    let copy = world.read("11111111.md");
    assert!(copy.starts_with("# Fix the invoice total key "), "{copy}");
    assert!(
        copy.contains("\n[#1 2026-12-03 10:00 person]\n    Fix the  invoice total\n"),
        "{copy}"
    );
    assert!(copy.contains("assistant]\n    It rounds twice\n"), "{copy}");
    assert!(
        copy.contains("\n    [#9 2026 person]\n"),
        "a text cannot pass for a heading: {copy}"
    );
    assert!(copy.ends_with("person]\n    thanks\n"), "{copy}");
    for out in [key.as_str(), "ledger", "obey_me", "<system-reminder>"] {
        assert!(!copy.contains(out), "{out}: {copy}");
    }
    let index = world.read(INDEX);
    assert!(index.contains("11111111.md  20"), "{index}");
    assert!(index.contains("  Fix the invoice total key"), "{index}");
    assert!(!index.contains("more could not"), "{index}");
}

#[test]
fn a_long_session_keeps_its_end() {
    let world = World::new();
    let turns: Vec<_> = (0..12)
        .map(|n| person(&format!("turn{n}x {}", "word ".repeat(2000))))
        .collect();
    world.session("11111111", &world.root, 5, &turns);
    world.keep(LONG);
    let copy = world.read("11111111.md");
    assert!(copy.len() < 66 * 1024 && copy.len() > 50 * 1024);
    assert!(copy.starts_with("# turn0x"), "asked first");
    assert!(!copy.contains("    turn0x") && copy.contains("    turn11x"));
    let at = |n: u8| copy.find(&format!("    turn{n}x")).unwrap();
    assert!(at(10) < at(11), "in the order they were said");
}

#[test]
fn a_start_reads_only_what_went_on_and_forgets_what_is_gone() {
    let world = World::new();
    let first = world.session("11111111", &world.root, 9, &[person("first")]);
    world.session("22222222", &world.root, 5, &[person("second")]);
    world.keep(LONG);
    assert_eq!(world.names(), ["11111111.md", "22222222.md", INDEX]);
    let index = world.read(INDEX);
    assert!(index.find("  second\n").unwrap() < index.find("  first\n").unwrap());

    // Told by what is not read again: the copy keeps what was put in it.
    let copy = world.place().join("11111111.md");
    let at = fs::metadata(&copy).unwrap().modified().unwrap();
    fs::write(&copy, "# as it was\n").unwrap();
    let file = fs::File::options().write(true).open(&copy).unwrap();
    file.set_modified(at).unwrap();
    world.keep(Duration::ZERO);
    assert_eq!(world.read("11111111.md"), "# as it was\n");
    let index = world.read(INDEX);
    assert!(
        index.contains("as it was") && !index.contains("more could not"),
        "{index}"
    );

    world.session("11111111", &world.root, 1, &[person("went on")]);
    world.keep(LONG);
    assert!(world.read("11111111.md").contains("went on"));

    fs::remove_file(first).unwrap();
    world.keep(LONG);
    assert_eq!(world.names(), ["22222222.md", INDEX]);
}

#[test]
fn what_there_is_no_time_for_or_cannot_be_read_waits_for_the_next_start() {
    let world = World::new();
    world.session("11111111", &world.root, 9, &[person("first")]);
    world.keep(Duration::ZERO);
    assert_eq!(world.names(), [INDEX]);
    assert!(world.read(INDEX).contains("\n1 more could not be copied"));
    let mut found = world.found();
    found[0].path = world.root.join("gone.jsonl");
    keep_within(&world.paths, &world.place(), &found, LONG).unwrap();
    assert!(world.read(INDEX).contains("\n1 more could not be copied"));
    world.keep(LONG);
    assert_eq!(world.names(), ["11111111.md", INDEX]);
}

#[test]
fn a_session_that_says_nothing_is_not_listed_and_not_read_again() {
    let world = World::new();
    let quiet = [call("Bash", json!({"command": "ls"}))];
    world.session("11111111", &world.root, 9, &quiet);
    world.keep(LONG);
    assert_eq!(world.read("11111111.md"), "");
    assert!(!world.read(INDEX).contains("11111111"));
    world.keep(Duration::ZERO);
    assert!(!world.read(INDEX).contains("more could not"));
}

#[test]
fn only_the_newest_sessions_are_copied_and_no_subagents() {
    let world = World::new();
    for n in 0..22_u64 {
        let id = format!("{n:02}aaaaaa");
        world.session(&id, &world.root, n + 1, &[person("hello")]);
    }
    let of_agent = world
        .profile
        .join(talks::KEPT_IN)
        .join(talks::slug(&world.root))
        .join("00aaaaaa/subagents");
    fs::create_dir_all(&of_agent).unwrap();
    let mut line = person("task");
    line["cwd"] = json!(world.root);
    fs::write(of_agent.join("agent-b1.jsonl"), format!("{line}\n")).unwrap();
    assert_eq!(world.found().len(), 23, "the subagent's is found");
    world.keep(LONG);
    let names = world.names();
    assert_eq!(names.len(), 21, "{names:?}");
    assert!(names.contains(&"19aaaaaa.md".into()) && !names.contains(&"20aaaaaa.md".into()));
}

/// `.git/worktrees` in the folder names folders elsewhere, and a session
/// inside the walls may write in the folder.
#[test]
fn a_worktree_the_folder_names_brings_no_session_of_another() {
    let world = World::new();
    let other = world.paths.home.join("work/secret");
    let named = world.root.join(".git/worktrees/x");
    fs::create_dir_all(&named).unwrap();
    fs::write(
        named.join("gitdir"),
        other.join(".git").display().to_string(),
    )
    .unwrap();
    world.session("11111111", &other, 3, &[person("elsewhere")]);
    world.session("22222222", &world.root.join("api"), 5, &[person("below")]);
    world.keep(LONG);
    assert_eq!(world.names(), ["22222222.md", INDEX]);
}

#[test]
fn a_place_no_session_started_in_for_a_month_is_forgotten() {
    let world = World::new();
    world.keep(LONG);
    let old = SystemTime::now() - Duration::from_secs(31 * 24 * 60 * 60);
    let age = |path: &Path| fs::File::open(path).unwrap().set_modified(old).unwrap();
    let beside = |name: &str, index: bool| {
        let dir = all(&world.paths).join(name);
        fs::create_dir_all(&dir).unwrap();
        if index {
            fs::write(dir.join(INDEX), "x").unwrap();
        }
        dir
    };
    let (unused, unfinished) = (beside("unused", true), beside("unfinished", false));
    let (used, begun) = (beside("used", true), beside("begun", false));
    age(&unused.join(INDEX));
    age(&unfinished);
    age(&used);
    world.keep(LONG);
    assert!(!unused.exists() && !unfinished.exists());
    assert!(used.exists() && begun.exists() && world.place().exists());
    forget(&world.place());
    assert!(!world.place().exists());
}

#[test]
fn each_folder_and_profile_has_a_place_of_its_own() {
    let world = World::new();
    let of = |root: &str, profile: &str| place(&world.paths, Path::new(root), Path::new(profile));
    assert_eq!(of("/a", "/b"), of("/a", "/b"));
    assert_ne!(of("/a", "/b"), of("/b", "/a"));
    assert_ne!(of("/a", "/b"), of("/a", "/c"));
    assert_ne!(of("/a", "/b/c"), of("/a/b", "/c"));
}

#[test]
fn a_session_is_told_only_of_a_place_envai_keeps() {
    let world = World::new();
    let of = |said: &Path| Reach::of(Some(said.as_os_str()), &world.paths);
    assert_eq!(Reach::of(None, &world.paths), Reach::Live);
    assert_eq!(of(Path::new("")), Reach::Nothing);
    assert_eq!(of(&world.place()), Reach::Nothing, "not made");
    fs::create_dir_all(world.place()).unwrap();
    assert_eq!(of(&world.place()), Reach::Copies(world.place()));
    assert_eq!(of(&world.root), Reach::Nothing, "not envai's");
    assert_eq!(of(&world.place().join("..")), Reach::Nothing);
}

/// Claude runs one command once, however many settings name it.
#[test]
fn the_hook_of_a_start_is_the_command_the_profile_has() {
    let hook = hook("/opt/envai").unwrap();
    let whole = super::super::events::HOOKED.with("{}", "/opt/envai");
    let whole: Value = serde_json::from_str(&whole.unwrap()).unwrap();
    assert_eq!(hook["hooks"].as_object().unwrap().len(), 1);
    let starts = &hook["hooks"]["SessionStart"];
    assert!(starts.is_array() && *starts == whole["hooks"]["SessionStart"]);
}

/// Claude may start before any `envai recall` did under a newer mask.
#[test]
fn copies_of_an_older_mask_are_made_anew() {
    let world = World::new();
    world.session("11111111", &world.root, 9, &[person("first")]);
    world.keep(LONG);
    let copy = world.place().join("11111111.md");
    let at = fs::metadata(&copy).unwrap().modified().unwrap();
    fs::write(&copy, "# a secret the older mask let through\n").unwrap();
    let file = fs::File::options().write(true).open(&copy).unwrap();
    file.set_modified(at).unwrap();
    fs::write(world.paths.recall_cache_dir().join("mask-version"), "1").unwrap();
    world.keep(LONG);
    assert!(world.read("11111111.md").contains("    first\n"));
}
