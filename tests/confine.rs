mod support;

use envai::core::config::NestConfig;
use envai::core::confine::{tighten, walls};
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
        let files = filesystem(&world, &nest);
        assert_eq!(
            files["denyWrite"],
            json!([nest.dir().join("bin"), nest.dir().join("settings")])
        );
    }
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
