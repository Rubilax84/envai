mod support;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use envai::core::sessions::{Processes, Ps, Session, at_work, live, passing_places};
use support::*;

const BEGAN: &str = "Tue Dec  1 13:15:00 2026";
const BEGAN_MILLIS: u64 = 1_796_130_900_000;

/// The processes that run, and how often they were asked for.
struct Running(BTreeMap<u32, String>, RefCell<Vec<Vec<u32>>>);

impl Running {
    fn of(list: &[(u32, &str)]) -> Self {
        let list = list.iter().map(|(n, at)| (*n, at.to_string())).collect();
        Self(list, RefCell::default())
    }
}

impl Processes for Running {
    fn started(&self, numbers: &[u32]) -> BTreeMap<u32, String> {
        self.1.borrow_mut().push(numbers.to_vec());
        self.0.clone()
    }
}

fn said(pid: u32, more: &str) -> String {
    format!(
        r#"{{"pid":{pid},"sessionId":"id-{pid}","cwd":"/w/{pid}","startedAt":{pid}000,"procStart":"{BEGAN}"{more}}}"#
    )
}

#[test]
fn who_runs_is_told_by_profile_the_oldest_first() {
    let world = World::new();
    world.write("a/sessions/9.json", &said(9, r#","status":"busy""#));
    world.write(
        "a/sessions/2.json",
        &said(2, r#","entrypoint":"claude-desktop""#),
    );
    world.write(
        "b/sessions/5.json",
        &said(5, r#","entrypoint":"claude-vscode""#),
    );
    world.write("b/sessions/6.json", &said(6, r#","entrypoint":"cli""#));
    let homes = ["a", "b", "none"].map(|name| world.home.join(name));
    let at = "Tue Dec 1 13:15:00 2026";
    let running = Running::of(&[(2, at), (5, at), (6, at), (9, at)]);
    let found = live(homes.iter().map(PathBuf::as_path), &running);
    let session = |n: u64, status: Option<&str>, from| Session {
        id: format!("id-{n}"),
        folder: format!("/w/{n}").into(),
        since: n * 1000,
        status: status.map(str::to_owned),
        from,
        version: None,
        restarts_into: None,
    };
    let expected = BTreeMap::from([
        (
            homes[0].clone(),
            vec![
                session(2, None, Some("desktop app")),
                session(9, Some("busy"), None),
            ],
        ),
        (
            homes[1].clone(),
            vec![session(5, None, Some("VS Code")), session(6, None, None)],
        ),
    ]);
    assert_eq!(found, expected);
    assert_eq!(running.1.borrow().len(), 1, "one look for all of them");
}

#[test]
fn one_that_ended_is_not_running_nor_is_another_with_its_number() {
    let world = World::new();
    world.write("a/sessions/2.json", &said(2, ""));
    let one = |running: &Running| live([world.home.join("a").as_path()].into_iter(), running);
    assert_eq!(one(&Running::of(&[])).len(), 0);
    let other = Running::of(&[(2, "Tue Dec 1 13:15:01 2026")]);
    assert_eq!(one(&other).len(), 0, "a number is used again");
    // An older Claude says no start: its process is one started before it.
    let older = |at: u64| {
        let said = format!(r#"{{"pid":2,"sessionId":"x","cwd":"/w","startedAt":{at}}}"#);
        world.write("a/sessions/2.json", &said);
    };
    let began = Running::of(&[(2, BEGAN)]);
    older(BEGAN_MILLIS + 400);
    assert_eq!(one(&began).len(), 1, "its own process");
    assert_eq!(one(&other).len(), 1, "within the second ps tells");
    older(BEGAN_MILLIS - 1);
    assert_eq!(one(&began).len(), 1, "the same second");
    older(BEGAN_MILLIS - 2_000);
    assert_eq!(one(&began).len(), 0, "a process started after it");
    assert_eq!(one(&Running::of(&[(2, "not a time")])).len(), 0);
}

#[test]
fn what_is_no_session_is_passed_by() {
    let world = World::new();
    world.write("a/sessions/2.key", &said(2, ""));
    world.write("a/sessions/6.txt", &said(6, ""));
    world.write("a/sessions/3.json", "{");
    world.write(
        "a/sessions/4.json",
        &said(4, &format!(r#","x":"{}""#, "x".repeat(70_000))),
    );
    fs::create_dir_all(world.home.join("a/sessions/5.json")).unwrap();
    let at = "Tue Dec 1 13:15:00 2026";
    let running = Running::of(&[(2, at), (3, at), (4, at), (5, at), (6, at)]);
    let home = world.home.join("a");
    assert_eq!(live([home.as_path()].into_iter(), &running).len(), 0);
    assert_eq!(
        running.1.borrow().len(),
        0,
        "with nobody to ask about, nobody is asked"
    );
}

#[test]
fn a_status_cannot_paint_the_screen() {
    let world = World::new();
    world.write(
        "a/sessions/2.json",
        &said(2, r#","status":"\u001b[2Jbusy""#),
    );
    let home = world.home.join("a");
    let running = Running::of(&[(2, "Tue Dec 1 13:15:00 2026")]);
    let found = live([home.as_path()].into_iter(), &running);
    assert_eq!(found[&home][0].status.as_deref(), Some("\u{FFFD}[2Jbusy"));
}

#[test]
fn the_system_says_who_runs_and_since_when() {
    let now = || {
        let date = Command::new("/bin/date")
            .args(["-u", "+%a %b %e %H:%M:%S %Y"])
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        let text = String::from_utf8(date.stdout).unwrap();
        let words: Vec<_> = text.split_whitespace().map(str::to_owned).collect();
        words.join(" ")
    };
    let before = now();
    let mut child = Command::new("/bin/sleep")
        .arg("60")
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let found = Ps.started(&[child.id(), 1]);
    let after = now();
    child.kill().unwrap();
    child.wait().unwrap();
    let hour = |at: &str| at.split(':').next().unwrap().to_owned();
    let began = hour(&found[&child.id()]);
    assert!([hour(&before), hour(&after)].contains(&began), "{found:?}");
    assert!(found[&child.id()].ends_with(&after[after.len() - 4..]));
    assert!(found.contains_key(&1));
    assert_eq!(Ps.started(&[child.id()]).len(), 0);
}

#[test]
fn a_claude_run_in_a_passing_place_is_not_at_work() {
    let session = |folder: &str| Session {
        id: folder.into(),
        folder: folder.into(),
        since: 1,
        status: None,
        from: None,
        version: None,
        restarts_into: None,
    };
    let live = BTreeMap::from([
        (
            PathBuf::from("/a"),
            vec![
                session("/w/app"),
                session("/t/summary"),
                session("/tmpfiles"),
                session("/t/home/app"),
            ],
        ),
        (PathBuf::from("/b"), vec![session("/t/check")]),
    ]);
    let passing = [PathBuf::from("/t"), PathBuf::from("/tmp")];
    let home = Path::new("/t/home");
    let expected = BTreeMap::from([(
        PathBuf::from("/a"),
        vec![
            session("/w/app"),
            session("/tmpfiles"),
            session("/t/home/app"),
        ],
    )]);
    assert_eq!(at_work(live.clone(), &passing, home), expected);
    assert_eq!(at_work(live.clone(), &[], home), live);
}

#[test]
fn the_passing_places_are_the_temporary_folders_by_their_real_names() {
    let places = passing_places();
    let temp = std::env::temp_dir().canonicalize().unwrap();
    assert!(places.contains(&temp), "{places:?}");
    let tmp = PathBuf::from("/tmp").canonicalize().unwrap();
    assert!(places.contains(&tmp), "{places:?}");
}
