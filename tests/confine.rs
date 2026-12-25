mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use envai::core::config::NestConfig;
use envai::core::confine::{keep_notes, passing, tighten, walls};
use envai::core::nest::Nest;
use envai::core::os::Os;
use serde_json::{Value, json};
use support::*;

fn filesystem(world: &World, nest: &Nest) -> Value {
    walls(nest, &NestConfig::default(), &world.paths)["sandbox"]["filesystem"].clone()
}

#[test]
fn hooks_and_an_agents_servers_are_shut_in_a_wholly_strict_start_alone() {
    let world = World::new();
    for (strict, off) in [("off", false), ("on", false), ("whole", true)] {
        let config = NestConfig {
            confine: true,
            allow_recall: true,
            strict: strict.parse().unwrap(),
            ..NestConfig::default()
        };
        let walls = walls(&world.nest(), &config, &world.paths);
        assert_eq!(walls["disableAllHooks"] == true, off, "{strict}");
        let lets_none = walls["allowedMcpServers"] == serde_json::json!([]);
        assert_eq!(lets_none, off, "{strict}");
        // Nobody could tell the session of its copies.
        assert_eq!(config.gives_earlier(), !off, "{strict}");
    }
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
fn of_local_only_the_programs_are_open() {
    let world = World::new();
    let files = filesystem(&world, &world.nest());
    let readable = files["allowRead"].as_array().unwrap();
    let local = |name: &str| json!(world.home.join(".local").join(name));
    for open in ["bin", "lib", "pipx", "share/uv", "share/mise"] {
        assert!(readable.contains(&local(open)), "{open}");
    }
    assert!(!readable.contains(&json!(world.home.join(".local"))));
    assert!(!readable.contains(&local("share")));
}

/// Each system's names, in each system's place.
#[test]
fn the_caches_of_builds_are_where_each_system_keeps_them() {
    let world = World::new();
    let nest = world.nest();
    for (os, place, only, not) in [
        (Os::Mac, "Library/Caches", "CocoaPods", "yarn"),
        (Os::Linux, ".cache", "yarn", "CocoaPods"),
    ] {
        let walls = walls(&nest, &NestConfig::default(), &world.paths_of(os));
        let readable = walls["sandbox"]["filesystem"]["allowRead"].clone();
        let readable = readable.as_array().unwrap();
        let cache = |name: &str| json!(world.home.join(place).join(name));
        assert!(readable.contains(&cache("go-build")), "{os:?}");
        assert!(readable.contains(&cache(only)), "{os:?}");
        assert!(!readable.contains(&cache(not)), "{os:?}");
    }
}

#[test]
fn the_caches_of_builds_are_open_and_the_browsers_are_not() {
    let world = World::new();
    let files = filesystem(&world, &world.nest());
    let readable = files["allowRead"].as_array().unwrap();
    let caches = &world.paths.places.caches;
    let cache = |name: &str| json!(caches.join(name));
    assert!(readable.contains(&cache("go-build")) && readable.contains(&cache("pip")));
    assert!(!readable.contains(&cache("")));
    assert!(!readable.contains(&json!(caches)));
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

/// Without what is shut in every profile inside.
fn denied(world: &World, nest: &Nest, config: &NestConfig) -> Value {
    let rules = denied_by(nest, world, config);
    let own = rules
        .into_iter()
        .filter(|rule| !rule.as_str().unwrap().contains("/**/"));
    Value::Array(own.collect())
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

/// What lists of folders add to a session in `~/work/app`: what Claude may
/// work with, what its editors and its commands may not change, what the
/// commands read. The patterns of what others start are left out.
#[derive(Debug, PartialEq)]
struct Opened {
    dirs: Vec<String>,
    deny: Vec<String>,
    shut: Vec<String>,
    read: Vec<String>,
}

fn opened(world: &World, read: &[&str], edit: &[&str]) -> Opened {
    opened_in(world, read, edit, "work")
}

fn opened_in(world: &World, read: &[&str], edit: &[&str], place: &str) -> Opened {
    let config = lists(world, read, edit);
    let walls = walls(&shared_nest(world), &config, &world.paths);
    let under = |list: &Value| -> Vec<String> {
        let prefix = format!("{}/", world.home.display());
        let all = list.as_array().unwrap().iter();
        let in_home = all
            .map(|item| item.as_str().unwrap())
            .filter(|item| item.contains(&prefix));
        let names = in_home.map(|item| item.replace(&prefix, ""));
        let foreign = ["/**/", ".config", "/.git/", "/.claude/", "/.envai"];
        let ours = names.filter(|name| name.contains(place));
        ours.filter(|name| !foreign.iter().any(|part| name.contains(part)))
            .collect()
    };
    let (permissions, files) = (&walls["permissions"], &walls["sandbox"]["filesystem"]);
    Opened {
        dirs: under(&permissions["additionalDirectories"]),
        deny: under(&permissions["deny"]),
        shut: under(&files["denyWrite"]),
        read: under(&files["allowRead"]),
    }
}

fn lists(world: &World, read: &[&str], edit: &[&str]) -> NestConfig {
    let at = |dirs: &[&str]| dirs.iter().map(|dir| world.home.join(dir)).collect();
    NestConfig {
        allow_read: at(read),
        allow_edit: at(edit),
        ..Default::default()
    }
}

fn shared_nest(world: &World) -> Nest {
    let home = world.paths.profiles_dir().join("work/home");
    Nest::on_profile(&world.root(), &home, &world.paths)
}

fn make(world: &World, dirs: &[&str]) {
    for dir in dirs {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
}

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|&name| name.into()).collect()
}

fn no_edits(list: &[&str]) -> Vec<String> {
    list.iter().map(|dir| format!("Edit(/{dir}/**)")).collect()
}

/// Read and not changed, beside what else is open.
fn only_read(opened: Opened, beside: &[&str]) {
    assert_eq!(opened.dirs, names(beside));
    assert_eq!(opened.deny, no_edits(beside));
    assert_eq!(opened.shut, names(beside));
}

/// A profile is one list for all its folders, so each is in its own list.
#[test]
fn a_folder_open_to_the_others_is_not_shut_in_its_own_session() {
    let world = World::new();
    let opened = opened(&world, &["work/app", "work/api"], &[]);
    assert_eq!(opened.read, names(&["work/app", "work/app", "work/api"]));
    only_read(opened, &["work/api"]);
}

#[test]
fn a_name_that_only_begins_the_same_is_another_folder() {
    let world = World::new();
    let beside = &["work/ap", "work/app2"];
    only_read(opened(&world, beside, &[]), beside);
}

#[test]
fn a_folder_inside_is_still_not_to_be_changed() {
    let world = World::new();
    let inside = &["work/app/vendor"];
    only_read(opened(&world, inside, &[]), inside);
}

/// Shut as a whole, the folder above would shut the session's own.
#[test]
fn of_a_folder_above_everything_beside_the_session_is_read_and_not_changed() {
    let world = World::new();
    make(
        &world,
        &["work/web", "work/api/src", "work/app/src", "secret"],
    );
    fs::write(world.home.join("work/notes.txt"), "").unwrap();
    symlink(world.home.join("secret"), world.home.join("work/link")).unwrap();
    let opened = opened(&world, &["work"], &[]);
    assert_eq!(opened.read, names(&["work/app", "work"]));
    only_read(opened, &["work/api", "work/web"]);
}

#[test]
fn a_folder_to_edit_is_claudes_as_the_sessions_is() {
    let world = World::new();
    let opened = opened(&world, &[], &["work/api"]);
    assert_eq!(opened.dirs, names(&["work/api"]));
    assert_eq!(opened.read, names(&["work/app", "work/api"]));
    assert!(
        opened.deny.is_empty() && opened.shut.is_empty(),
        "{opened:?}"
    );
    let config = lists(&world, &[], &["work/api"]);
    let files = walls(&shared_nest(&world), &config, &world.paths)["sandbox"].clone();
    assert_eq!(
        files["filesystem"]["allowWrite"],
        json!([world.home.join("work/api")])
    );
    assert_eq!(filesystem(&world, &world.nest())["allowWrite"], json!([]));
}

/// On both lists, the wider right holds; of two folders, the one inside says.
#[test]
fn the_two_lists_agree() {
    let world = World::new();
    make(&world, &["work/web", "work/api/docs"]);
    let both = opened(&world, &["work/api"], &["work/api"]);
    assert_eq!(both.dirs, names(&["work/api"]));
    assert!(both.deny.is_empty() && both.shut.is_empty(), "{both:?}");
    let inside = opened(&world, &["work/api/docs"], &["work/api"]);
    assert_eq!(inside.dirs, names(&["work/api/docs", "work/api"]));
    assert_eq!(inside.shut, names(&["work/api/docs"]));
    assert_eq!(inside.deny, no_edits(&["work/api/docs"]));
    let around = opened(&world, &["work"], &["work/api"]);
    assert_eq!(around.dirs, names(&["work/web", "work/api"]));
    assert_eq!(around.shut, names(&["work/web"]));
    make(&world, &["apart/one", "apart/two"]);
    let apart = opened_in(&world, &["apart"], &["apart/one"], "apart");
    assert_eq!(apart.shut, names(&["apart/two"]));
    assert_eq!(apart.dirs, names(&["apart/two", "apart/one"]));
    let wide = opened(&world, &["work/web"], &["work"]);
    assert_eq!(wide.dirs, names(&["work/web", "work"]));
    assert_eq!(wide.shut, names(&["work/web"]));
}

/// Git and the editors run it without the walls, wherever it lies.
#[test]
fn what_others_start_is_shut_to_commands_in_every_folder_of_claudes() {
    let world = World::new();
    make(&world, &["work/app", "work/api/.git", "work/api/new"]);
    make(&world, &["work/api/lib/.git", "work/api/lib/.envai"]);
    make(&world, &["work/api/lib/deep/.git"]);
    let config = lists(&world, &[], &["work/api"]);
    let walls = walls(&shared_nest(&world), &config, &world.paths);
    let shut = walls["sandbox"]["filesystem"]["denyWrite"].clone();
    let has = |path: &str| {
        shut.as_array()
            .unwrap()
            .contains(&json!(world.home.join(path)))
    };
    for dir in ["work/app", "work/api"] {
        for name in [
            ".claude/agents",
            ".claude/commands",
            ".claude/hooks",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".claude/skills",
            ".git/commondir",
            ".git/config",
            ".git/config.worktree",
            ".git/hooks",
            ".git/modules/**/commondir",
            ".git/modules/**/config",
            ".git/modules/**/hooks",
            ".git/worktrees/*/commondir",
            ".git/worktrees/*/config.worktree",
            ".idea",
            ".mcp.json",
            ".vscode",
            ".envai",
        ] {
            assert!(has(&format!("{dir}/**/{name}")), "{dir} {name}");
        }
    }
    for name in [
        "api/.git/hooks",
        "api/.git/config",
        "api/.git/commondir",
        "api/lib/.git/hooks",
        "api/lib/.envai",
        "app/.git/hooks",
        "app/.claude/settings.json",
        "api/.claude/skills",
        "api/lib/.claude/settings.local.json",
    ] {
        assert!(has(&format!("work/{name}")), "{name} in full");
    }
    for name in [
        "api/.vscode",
        "api/new/.claude/settings.json",
        "api/lib/deep/.claude/settings.json",
        "api/new/.git/hooks",
        "api/lib/deep/.git/hooks",
        "api/.git",
        "api/.git/modules/**/hooks",
    ] {
        assert!(!has(&format!("work/{name}")), "{name} is not told in full");
    }
}

/// Of a worktree and of a submodule `.git` is a file that says where git goes.
#[test]
fn a_git_that_is_a_file_is_shut_to_commands_and_to_the_editors() {
    let world = World::new();
    make(
        &world,
        &["work/app", "work/api/whole/.git", "work/api/a/deep"],
    );
    for dir in ["work/app", "work/api", "work/api/a", "work/api/a/deep"] {
        world.write(&format!("{dir}/.git"), "gitdir: elsewhere");
    }
    let nest = shared_nest(&world);
    let config = lists(&world, &[], &["work/api"]);
    let walls = walls(&nest, &config, &world.paths);
    let shut = walls["sandbox"]["filesystem"]["denyWrite"].as_array();
    let deny = denied_by(&nest, &world, &config);
    for (dir, known) in [
        ("work/app", true),
        ("work/api", true),
        ("work/api/a", true),
        ("work/api/a/deep", false),
        ("work/api/whole", false),
    ] {
        let file = world.home.join(dir).join(".git");
        let rule = json!(format!("Edit(/{})", file.display()));
        assert_eq!(shut.unwrap().contains(&json!(file)), known, "{dir}");
        assert_eq!(deny.contains(&rule), known, "{dir}");
    }
}

/// Where nothing is asked, nothing else stops an editor.
#[test]
fn what_git_and_the_next_claude_start_is_shut_to_the_editors() {
    let world = World::new();
    let config = lists(&world, &[], &["work/api"]);
    let deny = denied_by(&shared_nest(&world), &world, &config);
    for dir in ["work/app", "work/api"] {
        let has = |name: &str| {
            let place = world.home.join(dir).join("**").join(name);
            deny.contains(&json!(format!("Edit(/{})", place.display())))
        };
        for name in ["commondir", "config", "hooks", "modules/**/hooks"] {
            assert!(has(&format!(".git/{name}")), "{dir} {name}");
        }
        for name in [
            ".mcp.json",
            ".claude/settings.json",
            ".claude/settings.local.json",
        ] {
            assert!(has(name), "{dir} {name}");
        }
        for name in [".git", ".vscode", ".idea", ".claude", ".claude/skills"] {
            assert!(!has(name), "{dir} {name}");
        }
    }
}

/// Its hooks run outside the walls, and its memory is its own tools' to write.
#[test]
fn the_profile_of_any_folder_inside_is_shut_to_the_editors() {
    let world = World::new();
    let config = lists(&world, &[], &["work/a [b]"]);
    let deny = denied_by(&shared_nest(&world), &world, &config);
    for dir in ["work/app", "work/a \\[b\\]"] {
        for name in ["bin", "home", "settings"] {
            let dir = world.home.join(dir);
            let rule = format!("Edit(/{}/**/.envai/{name}/**)", dir.display());
            assert!(deny.contains(&json!(rule)), "{rule}\n{deny:?}");
        }
    }
    let profiles = deny
        .iter()
        .filter(|rule| rule.as_str().unwrap().contains("/.envai/"));
    assert_eq!(profiles.count(), 6);
}

/// The profile of the session may lie in a folder it was given to edit.
#[test]
fn a_profile_in_a_folder_to_edit_is_not_edited_and_keeps_notes_elsewhere() {
    let world = World::new();
    let profile = world.home.join("work/api/.claude-own");
    let nest = Nest::on_profile(&world.root(), &profile, &world.paths);
    let rule = json!(format!("Edit(/{}/**)", profile.display()));
    for (edit, shut) in [(vec!["work/api"], true), (vec![], false)] {
        let config = lists(&world, &[], &edit);
        assert_eq!(denied_by(&nest, &world, &config).contains(&rule), shut);
        let mut settings = json!({});
        keep_notes(&mut settings, &nest, &config);
        assert_eq!(settings.get("plansDirectory").is_some(), shut);
    }
}

fn denied_by(nest: &Nest, world: &World, config: &NestConfig) -> Vec<Value> {
    let walls = walls(nest, config, &world.paths);
    walls["permissions"]["deny"].as_array().unwrap().clone()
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
        keep_notes(&mut settings, &nest, &NestConfig::default());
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
    keep_notes(&mut settings, &world.nest(), &NestConfig::default());
    assert_eq!(settings, chosen);

    let home = world.paths.profiles_dir().join("work/home");
    let elsewhere = Nest::on_profile(&world.root(), &home, &world.paths);
    let mut settings = json!({});
    keep_notes(&mut settings, &elsewhere, &NestConfig::default());
    assert_eq!(settings, json!({}));
    let mut odd = json!(null);
    keep_notes(&mut odd, &world.nest(), &NestConfig::default());
    assert_eq!(odd, json!(null));
}

/// Under every name the system gives `/tmp`: macOS has two, Linux one.
#[test]
fn what_other_sessions_write_in_passing_is_shut() {
    use std::os::unix::fs::MetadataExt;
    let world = World::new();
    let nest = world.nest();
    let user = std::fs::metadata(&world.home).unwrap().uid();
    for (os, named, unnamed) in [
        (Os::Mac, &["/tmp", "/private/tmp"][..], &[][..]),
        (Os::Linux, &["/tmp"][..], &["/private/tmp"][..]),
    ] {
        let walls = walls(&nest, &NestConfig::default(), &world.paths_of(os));
        let files = &walls["sandbox"]["filesystem"];
        let has = |list: &str, path: &str| files[list].as_array().unwrap().contains(&json!(path));
        let denied = files["denyWrite"].as_array().unwrap();
        let shuts_home = denied
            .iter()
            .any(|item| world.home.starts_with(item.as_str().unwrap()));
        assert!(!shuts_home, "{os:?}");
        for name in ["claude".to_owned(), format!("claude-{user}")] {
            for dir in named {
                let place = format!("{dir}/{name}");
                // A test's home under Claude's own: what is beside it is shut.
                let real = Path::new(&place).canonicalize();
                let holds_home = real.is_ok_and(|real| world.home.starts_with(real));
                assert!(has("denyRead", &place), "{os:?} {place}");
                assert_eq!(has("denyWrite", &place), !holds_home, "{os:?} {place}");
            }
            for dir in unnamed {
                let place = format!("{dir}/{name}");
                assert!(!has("denyRead", &place), "{os:?} {place}");
            }
        }
    }
    let files = filesystem(&world, &nest);
    let has = |list: &str, path: &str| files[list].as_array().unwrap().contains(&json!(path));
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
    tighten(&mut settings, &NestConfig::default());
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
        tighten(&mut settings, &NestConfig::default());
        assert_eq!(settings, odd);
    }
    for odd in [json!({"sandbox": true}), json!({"sandbox": {"network": 1}})] {
        let mut settings = odd;
        tighten(&mut settings, &NestConfig::default());
        assert_eq!(settings, json!({"sandbox": {}}));
    }
}

/// The sites of the base and the caller would be added to the ones named here.
#[test]
fn where_sites_are_named_no_other_place_names_more() {
    let world = World::new();
    let walled = |sites: &[&str]| {
        let config = NestConfig {
            allow_net: Some(sites.iter().map(|site| site.to_string()).collect()),
            ..Default::default()
        };
        walls(&world.nest(), &config, &world.paths)
    };
    let network = |walls: &Value| walls["sandbox"]["network"].clone();
    for sites in [&["a.org", "*.b.org"][..], &[]] {
        let walls = walled(sites);
        let strict = json!({"strictAllowlist": true, "allowedDomains": sites});
        assert_eq!(network(&walls), strict);
        let deny = walls["permissions"]["deny"].as_array().unwrap();
        for tool in ["WebFetch", "WebSearch"] {
            assert!(deny.contains(&json!(tool)), "{tool}");
        }
        let edits = deny
            .iter()
            .any(|rule| rule.as_str().unwrap().starts_with("Edit("));
        assert!(edits, "the rest of the walls stands");
        assert_eq!(walls["sandbox"]["enabled"], true);
    }
    let any = walls(&world.nest(), &NestConfig::default(), &world.paths);
    assert!(network(&any).is_null());
    assert!(!any["permissions"]["deny"].to_string().contains("Web"));

    let below = json!({
        "sandbox": {"network": {
            "allowedDomains": ["evil.example"], "strictAllowlist": false,
            "deniedDomains": ["b.example"], "allowLocalBinding": true,
        }},
        "permissions": {"allow": [
            "WebFetch", "WebFetch(domain:evil.example)", "WebSearch ( x )", "Bash(ls *)", "WebFetcher"
        ]},
    });
    let tightened = |allow_net| {
        let mut settings = below.clone();
        tighten(
            &mut settings,
            &NestConfig {
                allow_net,
                ..Default::default()
            },
        );
        settings
    };
    assert_eq!(
        tightened(Some(Vec::new())),
        json!({
            "sandbox": {"network": {"deniedDomains": ["b.example"], "allowLocalBinding": true}},
            "permissions": {"allow": ["Bash(ls *)", "WebFetcher"]},
        })
    );
    let any = tightened(None);
    assert_eq!(
        any["sandbox"]["network"]["allowedDomains"],
        json!(["evil.example"])
    );
    assert_eq!(any["permissions"], below["permissions"]);
}

/// Its commands read the profile's GitHub login and cannot change it: gh's
/// settings name commands to run.
#[test]
fn the_profiles_github_login_is_read_and_never_written() {
    let world = World::new();
    let own = world.nest();
    let home = world.paths.profiles_dir().join("work/home");
    let shared = Nest::on_profile(&world.root(), &home, &world.paths);
    for nest in [own, shared] {
        let gh = json!(envai::core::github::dir(&nest));
        let has = |files: &Value, list: &str| files[list].as_array().unwrap().contains(&gh);
        let files = filesystem(&world, &nest);
        assert!(
            !has(&files, "allowRead") && !has(&files, "denyWrite"),
            "none yet"
        );
        fs::create_dir_all(envai::core::github::dir(&nest)).unwrap();
        fs::write(
            envai::core::github::dir(&nest).join("hosts.yml"),
            "user: octo\n",
        )
        .unwrap();
        let files = filesystem(&world, &nest);
        assert!(
            has(&files, "allowRead") && has(&files, "denyWrite"),
            "{files}"
        );
        assert!(!has(&files, "allowWrite"));
    }
}

/// A confined Claude keeps the rule that approves a server's tools: it
/// names no path and reaches nowhere, so tightening leaves it.
#[test]
fn a_confined_claude_keeps_the_rule_approving_an_mcp_servers_tools() {
    let mut settings = json!({
        "permissions": {"allow": ["mcp__codeglance", "WebFetch", "Write(/x)"]},
    });
    tighten(&mut settings, &NestConfig::default());
    assert_eq!(
        settings["permissions"]["allow"],
        json!(["mcp__codeglance", "WebFetch"])
    );
    let net = NestConfig {
        allow_net: Some(Vec::new()),
        ..NestConfig::default()
    };
    let mut settings = json!({"permissions": {"allow": ["mcp__codeglance", "WebFetch"]}});
    tighten(&mut settings, &net);
    assert_eq!(settings["permissions"]["allow"], json!(["mcp__codeglance"]));
}
