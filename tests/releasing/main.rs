//! `scripts/release.sh`: a release goes out whole and in a safe order, only
//! what GitLab and this Mac made and checked is published and signed, and a
//! run that broke off is finished by the next one.

mod steps;
mod world;

use envai::core::release_key::ENVAI_FINGERPRINT;
use world::{NOTE, World, ok, refused};

/// Everything a release changes outside the checkout but what git pushes.
const WRITES: [&str; 13] = [
    "upload envai-macos",
    "upload envai-macos.sha256",
    "upload envai-linux-x64",
    "upload envai-linux-x64.sha256",
    "upload envai-linux-arm64",
    "upload envai-linux-arm64.sha256",
    "upload envai-macos.sha256.asc",
    "upload envai-linux-x64.sha256.asc",
    "upload envai-linux-arm64.sha256.asc",
    "release",
    "crate envai-embed",
    "crate envai",
    "upgrade",
];

/// crates.io takes nothing back, so it comes after the release was looked at;
/// people see a release once all of it is there and signed.
#[test]
fn a_release_goes_out_whole_and_in_order() {
    let world = World::new();
    ok(&world.release(&[]));
    world.asserts_released("at once");
    assert_eq!(world.lines("writes"), WRITES);
    let release: serde_json::Value = serde_json::from_str(&world.read("gitlab/release")).unwrap();
    assert_eq!(release["description"], NOTE);
    assert_eq!(world.sh("git rev-parse main").trim(), world.commit);
}

/// The step either was not made, or was made and its answer got lost.
#[test]
fn a_release_that_broke_off_is_finished_by_the_next_run() {
    std::thread::scope(|side_by_side| {
        for some in WRITES.chunks(2) {
            side_by_side.spawn(move || {
                for broken in some {
                    breaks_off_and_is_finished("FAILS", broken);
                    breaks_off_and_is_finished("LOST", broken);
                }
            });
        }
    });
}

fn breaks_off_and_is_finished(how: &str, broken: &str) {
    let world = World::new();
    let when = format!("{how} {broken}");
    assert!(!world.release(&[(how, broken)]).status.success(), "{when}");
    let made = world.at(&world.kept()).join("envai-macos");
    let changed = || std::fs::metadata(&made).unwrap().modified().unwrap();
    let before = changed();
    ok(&world.release(&[]));
    world.asserts_released(&when);
    assert_eq!(changed(), before, "{when}: built once");
    let mut writes = world.lines("writes");
    writes.dedup();
    assert_eq!(writes, WRITES, "{when}: each once");
    assert_eq!(world.lines("signed").len(), 3, "{when}: signed once");
}

#[test]
fn a_release_that_is_out_is_left_as_it_is() {
    let world = World::new();
    ok(&world.release(&[]));
    ok(&world.release(&[]));
    world.asserts_released("twice");
    let again = [&WRITES[..], &["upgrade"]].concat();
    assert_eq!(world.lines("writes"), again);
}

#[test]
fn a_rehearsal_checks_and_builds_and_publishes_nothing() {
    let world = World::new();
    let done = world.run("release.sh", &["1.2.3", "../note", "--rehearse"], &[]);
    ok(&done);
    assert_eq!(world.lines("writes"), [""; 0]);
    assert_eq!(world.lines("signed"), [""; 0]);
    assert_eq!(
        world.sh("git tag -l v1.2.3; git ls-remote origin 'refs/tags/v1.2.3'"),
        ""
    );
    assert!(world.at(&world.kept()).join("envai-linux-x64").exists());
}

#[test]
fn only_the_commit_that_was_used_by_hand_is_released() {
    let world = World::new();
    let run = |args: &[&str]| world.run("release.sh", &[&["1.2.3", "../note"], args].concat(), &[]);
    refused(
        &run(&["--live-checked", "HEAD~1"]),
        "the live check was of another commit",
    );
    refused(
        &run(&["--live-checked", "nothing"]),
        "the live check was of another commit",
    );
    refused(&run(&["--live-checked"]), "usage: ");
    refused(&run(&[]), "usage: ");
    refused(&world.run("release.sh", &["1.2.3"], &[]), "usage: ");
    refused(&world.run("release.sh", &[], &[]), "usage: ");
    assert_eq!(world.lines("cargo"), [""; 0]);
}

/// Nothing is named or published where either of the two checks fails.
#[test]
fn both_gitlab_and_this_mac_have_to_pass() {
    let red = World::new();
    red.pipelines(&["running", "failed"]);
    let done = red.release(&[]);
    refused(&done, "failed");
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(!said.contains("whole green"), "it went on: {said}");
    let broken = World::new();
    let done = broken.release(&[("CARGO_FAILS", "test")]);
    assert!(!done.status.success(), "{done:?}");
    for world in [red, broken] {
        assert_eq!(world.lines("writes"), [""; 0]);
        assert_eq!(world.sh("git tag -l v1.2.3"), "");
    }
}

#[test]
fn the_heavy_part_goes_through_what_the_user_names() {
    let world = World::new();
    world.write(
        "bin/calm",
        "#!/bin/sh\necho \"$1\" >>\"$WORLD/calm\"\nexec \"$@\"\n",
    );
    world.sh("chmod +x ../bin/calm");
    ok(&world.release(&[("ENVAI_HEAVY", "calm")]));
    assert_eq!(world.read("calm"), "scripts/release/mac.sh\n");
}

#[test]
fn the_scripts_sign_with_the_key_envai_believes() {
    let shared = include_str!("../../scripts/release/lib.sh");
    assert!(shared.contains(&format!("\nKEY={ENVAI_FINGERPRINT}\n")));
}
