mod support;

use std::fs;
use std::os::unix::fs::symlink;

use envai::core::config::NestConfig;
use envai::core::confine::{keep_notes, passing, tighten, walls};
use envai::core::nest::Nest;
use serde_json::{Value, json};
use support::*;

fn filesystem(world: &World, nest: &Nest) -> Value {
    walls(nest, &NestConfig::default(), &world.paths)["sandbox"]["filesystem"].clone()
}

#[test]
fn a_login_among_the_toolchains_stays_shut() {
    let world = World::new();
    let files = filesystem(&world, &world.nest());
    for name in [
        ".cargo/credentials",
        ".cargo/credentials.toml",
        ".config/git/credentials",
        ".local/share/keyrings",
    ] {
        let unreadable = files["denyRead"].as_array().unwrap();
        assert!(unreadable.contains(&json!(world.home.join(name))), "{name}");
    }
}

#[test]
fn the_caches_of_builds_are_open_and_the_browsers_are_not() {
    let world = World::new();
    let files = filesystem(&world, &world.nest());
    let readable = files["allowRead"].as_array().unwrap();
    let cache = |name: &str| json!(world.home.join("Library/Caches").join(name));
    assert!(readable.contains(&cache("go-build")) && readable.contains(&cache("pip")));
    assert!(!readable.contains(&cache("")));
    let whole = json!(world.home.join("Library/Caches"));
    assert!(!readable.contains(&whole));
}

#[test]
fn what_claude_is_started_from_cannot_be_written() {
    let world = World::new();
    let own = world.nest();
    let home = world.paths.profiles_dir().join("work/home");
    let shared = Nest::on_profile(&world.root(), &home, &world.paths);
    for nest in [own, shared] {
        let shut = filesystem(&world, &nest)["denyWrite"].clone();
        for dir in [
            nest.dir().join("bin"),
            nest.dir().join("settings"),
            nest.profile(),
        ] {
            assert!(shut.as_array().unwrap().contains(&json!(dir)), "{dir:?}");
        }
    }
}

fn denied(world: &World, nest: &Nest, config: &NestConfig) -> Value {
    walls(nest, config, &world.paths)["permissions"]["deny"].clone()
}

/// The sandbox stops commands only: the tools that edit files are told apart.
#[test]
fn the_tools_that_edit_leave_what_is_shared_alone() {
    let world = World::new();
    let config = NestConfig {
        base: Some("/srv/team [a]".into()),
        allow_read: vec!["/srv/docs".into()],
        ..Default::default()
    };
    let home = world.paths.profiles_dir().join("work/home");
    let elsewhere = Nest::on_profile(&world.root(), &home, &world.paths);
    let shared = json!(["Edit(//srv/team \\[a\\]/**)", "Edit(//srv/docs/**)"]);
    assert_eq!(denied(&world, &elsewhere, &config), shared);
    let none = NestConfig::default();
    assert_eq!(denied(&world, &elsewhere, &none), json!([]));
}

/// What a list of folders adds to a session in `~/work/app`: what Claude may
/// work with, what its editors and its commands may not change, what they read.
fn opened(world: &World, dirs: &[&str]) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    let config = NestConfig {
        allow_read: dirs.iter().map(|dir| world.home.join(dir)).collect(),
        ..Default::default()
    };
    let home = world.paths.profiles_dir().join("work/home");
    let nest = Nest::on_profile(&world.root(), &home, &world.paths);
    let walls = walls(&nest, &config, &world.paths);
    let under = |list: &Value| -> Vec<String> {
        let prefix = format!("{}/", world.home.display());
        let all = list.as_array().unwrap().iter();
        let names = all.map(|item| item.as_str().unwrap().replace(&prefix, ""));
        let ours = names.filter(|name| name.contains("work") && !name.contains(".config"));
        ours.collect()
    };
    let (permissions, files) = (&walls["permissions"], &walls["sandbox"]["filesystem"]);
    (
        under(&permissions["additionalDirectories"]),
        under(&permissions["deny"]),
        under(&files["denyWrite"]),
        under(&files["allowRead"]),
    )
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|&name| name.into()).collect()
}

fn no_edits(list: &[&str]) -> Vec<String> {
    list.iter().map(|dir| format!("Edit(/{dir}/**)")).collect()
}

/// A profile is one list for all its folders, so each is in its own list.
#[test]
fn a_folder_open_to_the_others_is_not_shut_in_its_own_session() {
    let world = World::new();
    let beside = &["work/api"];
    let (dirs, deny, shut, read) = opened(&world, &["work/app", "work/api"]);
    assert_eq!(dirs, names(beside));
    assert_eq!(deny, no_edits(beside));
    assert_eq!(shut, names(beside));
    assert_eq!(read, names(&["work/app", "work/app", "work/api"]));
}

#[test]
fn a_name_that_only_begins_the_same_is_another_folder() {
    let world = World::new();
    let (dirs, _, shut, _) = opened(&world, &["work/ap", "work/app2"]);
    assert_eq!(dirs, names(&["work/ap", "work/app2"]));
    assert_eq!(shut, dirs);
}

#[test]
fn a_folder_inside_is_still_not_to_be_changed() {
    let world = World::new();
    let (_, deny, shut, _) = opened(&world, &["work/app/vendor"]);
    assert_eq!(deny, no_edits(&["work/app/vendor"]));
    assert_eq!(shut, names(&["work/app/vendor"]));
}

/// Shut as a whole, the folder above would shut the session's own.
#[test]
fn of_a_folder_above_everything_beside_the_session_is_read_and_not_changed() {
    let world = World::new();
    let outside = world.home.join("secret");
    for dir in ["work/web", "work/api/src", "work/app/src"] {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
    fs::create_dir_all(&outside).unwrap();
    fs::write(world.home.join("work/notes.txt"), "").unwrap();
    symlink(&outside, world.home.join("work/link")).unwrap();
    let beside = &["work/api", "work/web"];
    let (dirs, deny, shut, read) = opened(&world, &["work"]);
    assert_eq!(dirs, names(beside));
    assert_eq!(deny, no_edits(beside));
    assert_eq!(shut, names(beside));
    assert_eq!(read, names(&["work/app", "work"]));
}

#[test]
fn every_level_above_the_session_counts() {
    let world = World::new();
    let top = world.home.join("work");
    for dir in ["app/one/two", "app/beside", "other"] {
        fs::create_dir_all(top.join(dir)).unwrap();
    }
    let config = NestConfig {
        allow_read: vec![top.clone()],
        ..Default::default()
    };
    let home = world.paths.profiles_dir().join("work/home");
    let nest = Nest::on_profile(&top.join("app/one/two"), &home, &world.paths);
    let dirs = walls(&nest, &config, &world.paths)["permissions"]["additionalDirectories"].clone();
    assert_eq!(dirs, json!([top.join("app/beside"), top.join("other")]));
}

#[test]
fn a_folder_above_that_cannot_be_listed_opens_nothing_to_claude() {
    let world = World::new();
    let gone = World::new().home.join("gone");
    let config = NestConfig {
        allow_read: vec![gone.clone()],
        ..Default::default()
    };
    let nest = Nest::on_profile(&gone.join("app"), &world.home, &world.paths);
    let walls = walls(&nest, &config, &world.paths);
    assert_eq!(walls["permissions"]["additionalDirectories"], json!([]));
}

/// Its hooks run outside the walls.
#[test]
fn a_base_is_not_to_be_changed_wherever_it_lies() {
    let world = World::new();
    let config = NestConfig {
        base: Some(world.root()),
        allow_read: vec![world.root()],
        ..Default::default()
    };
    let home = world.paths.profiles_dir().join("work/home");
    let nest = Nest::on_profile(&world.root(), &home, &world.paths);
    let rule = format!("Edit(/{}/**)", world.root().display());
    assert_eq!(denied(&world, &nest, &config), json!([rule]));
}

/// Its hooks and plugins run outside the walls at the next start.
#[test]
fn a_profile_inside_the_folder_is_not_edited_wherever_it_lies() {
    let world = World::new();
    let hand_made = world.root().join(".claude-own");
    let nests = [
        world.nest(),
        Nest::on_profile(&world.root(), &hand_made, &world.paths),
    ];
    for nest in nests {
        let rule = format!("Edit(/{}/**)", nest.profile().display());
        assert_eq!(denied(&world, &nest, &NestConfig::default()), json!([rule]));
        let mut settings = json!({});
        keep_notes(&mut settings, &nest);
        assert_eq!(
            settings,
            json!({
                "autoMemoryDirectory": nest.dir().join("memory"),
                "plansDirectory": ".claude/plans",
            })
        );
    }
}

#[test]
fn notes_stay_where_they_are_when_nothing_shuts_them_or_the_person_chose() {
    let world = World::new();
    let chosen = json!({"autoMemoryDirectory": "/a", "plansDirectory": "b"});
    let mut settings = chosen.clone();
    keep_notes(&mut settings, &world.nest());
    assert_eq!(settings, chosen);

    let home = world.paths.profiles_dir().join("work/home");
    let elsewhere = Nest::on_profile(&world.root(), &home, &world.paths);
    let mut settings = json!({});
    keep_notes(&mut settings, &elsewhere);
    assert_eq!(settings, json!({}));
    let mut odd = json!(null);
    keep_notes(&mut odd, &world.nest());
    assert_eq!(odd, json!(null));
}

#[test]
fn what_other_sessions_write_in_passing_is_shut() {
    use std::os::unix::fs::MetadataExt;
    let world = World::new();
    let nest = world.nest();
    let files = filesystem(&world, &nest);
    let has = |list: &str, path: &str| files[list].as_array().unwrap().contains(&json!(path));
    let user = std::fs::metadata(&world.home).unwrap().uid();
    for name in ["claude".to_owned(), format!("claude-{user}")] {
        for dir in ["/tmp", "/private/tmp"] {
            let place = format!("{dir}/{name}");
            assert!(
                has("denyRead", &place) && has("denyWrite", &place),
                "{place}"
            );
        }
    }
    let own = passing(&nest);
    let any = own.with_file_name("envai-*");
    assert!(has("denyRead", any.to_str().unwrap()));
    assert!(has("allowRead", own.to_str().unwrap()));
}

/// Claude silently falls back to the common place for a longer path.
#[test]
fn the_place_of_its_own_is_short_and_nobody_elses() {
    let world = World::new();
    let nest = world.nest();
    let place = passing(&nest);
    assert!(place.join("claude-4294967295").as_os_str().len() <= 44);
    let tmp = std::path::Path::new("/tmp").canonicalize().unwrap();
    assert_eq!(place.parent(), Some(tmp.as_path()));
    assert_eq!(place, passing(&nest));
    let other = world.paths.profiles_dir().join("work/home");
    for nest in [
        Nest::at(&world.home.join("work")),
        Nest::on_profile(&world.root(), &other, &world.paths),
    ] {
        assert_ne!(passing(&nest), place);
    }
    let here = Nest::on_profile(&world.root(), &other, &world.paths);
    let there = Nest::on_profile(&world.home.join("work"), &other, &world.paths);
    assert_ne!(passing(&here), passing(&there), "one profile, two folders");
}

#[test]
fn nothing_underneath_opens_the_walls() {
    let mut settings = json!({
        "model": "kept",
        "sandbox": {
            "enabled": false,
            "excludedCommands": ["docker"],
            "network": {
                "allowedDomains": ["a.example"],
                "deniedDomains": ["b.example"],
                "allowLocalBinding": true,
                "allowUnixSockets": ["/var/run/docker.sock"],
                "httpProxyPort": 1,
            },
            "filesystem": {
                "allowRead": ["/"], "allowWrite": ["/"],
                "denyRead": ["/x"], "denyWrite": ["/y"],
            },
        },
        "permissions": {
            "additionalDirectories": ["/"],
            "deny": ["Bash(rm *)"],
            "allow": [
                "Bash(ls *)", "Bash(/bin/ls *)", "Edit", "Edit(src/**)", "Read(a..b)",
                "Read(//etc/**)", "Edit(~/x)", "Write(/x)", "Glob(../**)", "Grep(a/../../b)",
                "MultiEdit(~)", "NotebookEdit( //x )", 7
            ],
        },
    });
    tighten(&mut settings);
    assert_eq!(
        settings,
        json!({
            "model": "kept",
            "sandbox": {
                "network": {
                    "allowedDomains": ["a.example"],
                    "deniedDomains": ["b.example"],
                    "allowLocalBinding": true,
                },
                "filesystem": { "denyRead": ["/x"], "denyWrite": ["/y"] },
            },
            "permissions": {
                "deny": ["Bash(rm *)"],
                "allow": [
                    "Bash(ls *)", "Bash(/bin/ls *)", "Edit", "Edit(src/**)", "Read(a..b)", 7
                ],
            },
        })
    );
}

#[test]
fn settings_of_an_odd_shape_are_left_to_claude() {
    for odd in [
        json!({}),
        json!({"permissions": {}}),
        json!({"permissions": [1], "model": "x"}),
        json!({"permissions": {"allow": "x"}}),
        json!(null),
    ] {
        let mut settings = odd.clone();
        tighten(&mut settings);
        assert_eq!(settings, odd);
    }
    for odd in [json!({"sandbox": true}), json!({"sandbox": {"network": 1}})] {
        let mut settings = odd;
        tighten(&mut settings);
        assert_eq!(settings, json!({"sandbox": {}}));
    }
}
