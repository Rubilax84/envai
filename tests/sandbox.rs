//! A confined session stands inside Claude Code's own sandbox, which on
//! Linux needs bubblewrap and socat: without them it is refused, never
//! started unconfined.

mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;

use envai::core::doctor::{Examined, Finding, Verdict, examine};
use envai::core::launch::prepare;
use envai::core::os::Os;
use envai::core::paths::Paths;
use envai::core::registry::Record;
use envai::core::sandbox::{LINUX_NEEDS, advice, missing, refuse_if_missing};
use support::*;

/// A `PATH` of a folder that has `programs` in it.
fn path_with(world: &World, programs: &[&str]) -> Option<OsString> {
    let dir = world.home.join(format!("bin-{}", programs.len()));
    fs::create_dir_all(&dir).unwrap();
    for program in programs {
        let file = dir.join(program);
        fs::write(&file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    Some(dir.into_os_string())
}

#[test]
fn linux_needs_bubblewrap_and_socat_and_a_mac_nothing() {
    let world = World::new();
    assert_eq!(LINUX_NEEDS, ["bwrap", "socat"]);
    assert_eq!(missing(Os::Mac, None), [""; 0]);
    assert_eq!(missing(Os::Linux, None), ["bwrap", "socat"]);
    assert_eq!(
        missing(Os::Linux, path_with(&world, &[])),
        ["bwrap", "socat"]
    );
    assert_eq!(missing(Os::Linux, path_with(&world, &["bwrap"])), ["socat"]);
    let both = path_with(&world, &["bwrap", "socat"]);
    assert_eq!(missing(Os::Linux, both), [""; 0]);
}

#[test]
fn what_is_missing_is_named_with_how_to_install_it() {
    let world = World::new();
    assert_eq!(
        advice(&["socat"]),
        "socat is not installed; install it with apt install bubblewrap socat, \
         or dnf install bubblewrap socat"
    );
    let refused = refuse_if_missing(Os::Linux, path_with(&world, &["socat"])).unwrap_err();
    let said = refused.to_string();
    assert!(said.contains("bwrap is not installed"), "{said}");
    assert!(said.contains("Nothing was started"), "{said}");
    let refused = refuse_if_missing(Os::Linux, None).unwrap_err().to_string();
    let plural = "bwrap and socat are not installed; install them with";
    assert!(refused.contains(plural), "{refused}");
    refuse_if_missing(Os::Linux, path_with(&world, &["bwrap", "socat"])).unwrap();
    refuse_if_missing(Os::Mac, None).unwrap();
}

fn start(world: &World, paths: &Paths, record: &Record, path: Option<&str>) -> anyhow::Result<()> {
    let nest = world.nest();
    let outer = path.map_or_else(Vec::new, |path| env(&[("PATH", path)]));
    prepare(&nest, record, paths, nest.root(), &[], outer).map(drop)
}

/// The `PATH` Claude is started with is the one that counts.
#[test]
fn a_confined_session_on_linux_starts_only_with_its_walls() {
    let world = World::new();
    let (_, mut record) = world.installed("#!/bin/sh\n");
    let linux = world.paths_of(Os::Linux);
    start(&world, &linux, &record, None).expect("not confined");
    record.config.confine = true;
    let refused = start(&world, &linux, &record, Some("/nowhere")).unwrap_err();
    assert!(refused.to_string().contains("bwrap and socat"), "{refused}");
    assert!(
        start(&world, &linux, &record, None).is_err(),
        "no PATH at all"
    );
    start(&world, &linux, &record, Some(&world.sandbox_path())).unwrap();
    let mac = world.paths_of(Os::Mac);
    start(&world, &mac, &record, None).expect("macOS has its own");
    record.config.confine = false;
    record.config.sandbox_commands = true;
    let refused = start(&world, &linux, &record, None).unwrap_err();
    assert!(refused.to_string().contains("Nothing was started"));
    start(&world, &linux, &record, Some(&world.sandbox_path())).unwrap();
}

fn walls_finding(world: &World, record: &Record, os: Os, path: Option<OsString>) -> Finding {
    let nest = world.nest();
    let paths = world.paths_of(os);
    let findings = examine(&Examined {
        nest: &nest,
        record,
        paths: &paths,
        terminal: None,
        sandboxed: false,
        path,
    });
    let found = findings
        .into_iter()
        .find(|f| f.title.contains("sandbox can be built"));
    found.unwrap()
}

#[test]
fn the_doctor_says_whether_the_walls_can_stand() {
    let world = World::new();
    let mut record = Record::default();
    let open = walls_finding(&world, &record, Os::Linux, None);
    assert_eq!(open.verdict, Verdict::Good);
    assert!(open.detail.contains("not needed"), "{}", open.detail);
    record.config.sandbox_commands = true;
    let held = walls_finding(&world, &record, Os::Linux, None);
    assert_eq!(held.verdict, Verdict::Broken, "commands are held too");
    record.config.sandbox_commands = false;
    record.config.confine = true;
    let mac = walls_finding(&world, &record, Os::Mac, None);
    assert_eq!(
        (mac.verdict, mac.detail.as_str()),
        (Verdict::Good, "macOS has it built in")
    );
    let both = path_with(&world, &["bwrap", "socat"]);
    let ready = walls_finding(&world, &record, Os::Linux, both);
    assert_eq!(ready.verdict, Verdict::Good);
    assert!(ready.detail.contains("installed"), "{}", ready.detail);
    let half = path_with(&world, &["bwrap"]);
    let broken = walls_finding(&world, &record, Os::Linux, half);
    assert_eq!(broken.verdict, Verdict::Broken);
    assert_eq!(broken.detail, advice(&["socat"]));
}

/// A folder that sets its own `PATH` starts Claude with that one.
#[test]
fn the_folders_own_path_is_the_one_looked_in() {
    let world = World::new();
    let (_, mut record) = world.installed("#!/bin/sh\n");
    let linux = world.paths_of(Os::Linux);
    record.config.confine = true;
    let ready = world.sandbox_path();
    record.config.env.insert("PATH".into(), "/nowhere".into());
    assert!(start(&world, &linux, &record, Some(&ready)).is_err());
    record.config.env.insert("PATH".into(), ready.clone());
    start(&world, &linux, &record, Some("/nowhere")).unwrap();
}
