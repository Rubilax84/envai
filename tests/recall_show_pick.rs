//! `envai recall --show` with entries it cannot find, spans and tails: what
//! exists is printed under the line that says what was searched, what does
//! not is a warning on stderr, and only an output with nothing in it fails.
//! Synthetic only.
#[allow(dead_code)]
mod codex_rollouts;
#[allow(dead_code)]
mod commit_fixture;
mod support;

use std::path::{Path, PathBuf};
use std::process::Output;

use commit_fixture::*;
use support::*;

const SESSION: &str = "5a0e0001-0000-4000-8000-00000000aaaa";
const ENTRIES: u32 = 12;

/// A session of `ENTRIES` user turns, `step 01` to `step 12`.
fn session() -> (World, PathBuf) {
    let world = World::new();
    let app = world.root();
    write_account(&world, ".claude", "alice@example.com");
    let lines: Vec<String> = (1..=ENTRIES)
        .map(|n| said("user", n, &format!("step {n:02}")))
        .collect();
    write(&world, ".claude", &app, SESSION, &lines);
    (world, app)
}

fn show(world: &World, app: &Path, addresses: &[&str]) -> Output {
    let mut args = vec!["recall", "--show"];
    args.extend(addresses);
    run_envai(world, app, &args)
}

/// The entry numbers an output shows, in order.
fn numbers(out: &str) -> Vec<u32> {
    out.lines()
        .filter_map(|line| line.strip_prefix("5a0e0001  #"))
        .map(|rest| rest.split_whitespace().next().unwrap().parse().unwrap())
        .collect()
}

#[test]
fn entries_past_the_end_are_a_warning_beside_those_that_exist() {
    let (world, app) = session();
    let out = show(&world, &app, &["5a0e0001#11", "5a0e0001#12", "5a0e0001#13"]);
    let stdout = stdout_of(&out);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(numbers(&stdout), [11, 12], "{stdout}");
    assert!(stdout.starts_with("searched: ~/.claude (the default profile)\n"));
    assert_eq!(
        stderr.trim(),
        "envai: no entry #13 in 5a0e0001: the transcript has 12"
    );
}

#[test]
fn an_unknown_address_is_a_warning_beside_one_that_is_found() {
    let (world, app) = session();
    let out = show(&world, &app, &["0bad0bad#1", "5a0e0001#2"]);
    assert_eq!(numbers(&stdout_of(&out)), [2]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let mut lines = stderr.lines();
    assert_eq!(lines.next(), Some("envai: unknown address '0bad0bad#1'"));
    assert!(lines.next().unwrap().contains("--everywhere"), "{stderr}");
    let out = show(&world, &app, &["0bad0bad#1", "5a0e0001#2", "--everywhere"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(stderr.trim(), "envai: unknown address '0bad0bad#1'");
}

#[test]
fn another_folders_entry_is_shown_only_with_everywhere() {
    let (world, _) = session();
    let other = world.home.join("work/other");
    std::fs::create_dir_all(&other).unwrap();
    let refused = stderr_of(&show(&world, &other, &["5a0e0001#2"]));
    assert!(
        refused.contains("unknown address") && refused.contains("--everywhere"),
        "{refused}"
    );
    let out = show(&world, &other, &["5a0e0001#2", "--everywhere"]);
    assert_eq!(numbers(&stdout_of(&out)), [2]);
}

#[test]
fn nothing_found_fails_and_says_what_was_searched() {
    let (world, app) = session();
    let stderr = stderr_of(&show(&world, &app, &["5a0e0001#13", "0bad0bad#1"]));
    assert!(stderr.contains("no entry #13 in 5a0e0001"), "{stderr}");
    assert!(stderr.contains("unknown address '0bad0bad#1'"), "{stderr}");
    assert!(
        stderr.contains("nothing to show; searched: ~/.claude (the default profile)"),
        "{stderr}"
    );
}

#[test]
fn an_address_that_does_not_parse_fails_before_anything_is_shown() {
    let (world, app) = session();
    for bad in ["5a0e0001#0", "5a0e0001#5-3", "5a0e0001#x", "5a0e0001"] {
        let out = show(&world, &app, &["5a0e0001#1", bad]);
        let stderr = stderr_of(&out);
        assert!(stderr.contains(bad), "{bad}: {stderr}");
        assert!(out.stdout.is_empty(), "{bad}");
    }
}

#[test]
fn a_span_shows_its_entries_and_warns_for_the_part_past_the_end() {
    let (world, app) = session();
    let out = show(&world, &app, &["5a0e0001#3-5"]);
    assert_eq!(numbers(&stdout_of(&out)), [3, 4, 5]);
    assert!(out.stderr.is_empty());
    let out = show(&world, &app, &["5a0e0001#10-15"]);
    assert_eq!(numbers(&stdout_of(&out)), [10, 11, 12]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(
        stderr.trim(),
        "envai: no entry #13-15 in 5a0e0001: the transcript has 12"
    );
}

#[test]
fn a_tail_shows_the_last_entries_and_at_most_all_of_them() {
    let (world, app) = session();
    let out = show(&world, &app, &["5a0e0001#-3"]);
    assert_eq!(numbers(&stdout_of(&out)), [10, 11, 12]);
    assert!(out.stderr.is_empty());
    let out = show(&world, &app, &["5a0e0001#-50"]);
    assert_eq!(numbers(&stdout_of(&out)), (1..=ENTRIES).collect::<Vec<_>>());
    assert!(out.stderr.is_empty());
}
