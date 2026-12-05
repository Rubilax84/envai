mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use envai::core::ide::{State, found, named_first, wrapper_file, write_wrapper};
use envai::core::os::Os;
use support::*;

/// Where this system keeps programs' settings.
fn support(world: &World) -> PathBuf {
    world.paths.places.settings.clone()
}

fn told(world: &World) -> Vec<(String, State)> {
    let found = found(&world.home, &support(world), &wrapper(world));
    found.into_iter().map(|ide| (ide.name, ide.state)).collect()
}

fn wrapper(world: &World) -> PathBuf {
    wrapper_file(&world.paths.config_dir)
}

fn vscode(world: &World, own: &str) {
    let dir = format!("{own}/extensions/anthropic.claude-code-2.1.330-darwin-arm64");
    fs::create_dir_all(world.home.join(dir)).unwrap();
}

fn plugin(world: &World, ide: &str) {
    let dir = format!("JetBrains/{ide}/plugins/claude-code-jetbrains-plugin");
    fs::create_dir_all(support(world).join(dir)).unwrap();
}

fn command(world: &World, ide: &str, xml: &str) {
    let file = format!("JetBrains/{ide}/options/claude-code-plugin-settings.xml");
    let file = support(world).join(file);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, xml).unwrap();
}

#[test]
fn only_those_with_claude_in_them_are_found() {
    let world = World::new();
    assert_eq!(told(&world), []);
    for dir in [
        ".cursor/extensions/other.claude",
        ".windsurf",
        ".vscode/extensions",
    ] {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
    fs::create_dir_all(support(&world).join("JetBrains/GoLand2026.3/plugins")).unwrap();
    assert_eq!(told(&world), []);
    for own in [
        ".vscode",
        ".vscode-insiders",
        ".vscode-oss",
        ".cursor",
        ".windsurf",
    ] {
        vscode(&world, own);
    }
    plugin(&world, "GoLand2026.3");
    let names: Vec<_> = told(&world).into_iter().map(|(name, _)| name).collect();
    let all = [
        "VS Code",
        "VS Code Insiders",
        "VSCodium",
        "Cursor",
        "Windsurf",
        "GoLand 2026.3",
    ];
    assert_eq!(names, all);
}

#[test]
fn an_editor_says_what_it_starts() {
    let world = World::new();
    vscode(&world, ".cursor");
    let state = || told(&world).remove(0).1;
    assert_eq!(state(), State::Unset, "no settings yet");
    let line = |value: &str| {
        let text = format!("{{\"claudeCode.claudeProcessWrapper\": {value}}}");
        let file = support(&world).join("Cursor/User/settings.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    };
    for value in ["\"\"", "null"] {
        line(value);
        assert_eq!(state(), State::Unset, "{value}");
    }
    for value in [
        format!("{:?}", wrapper(&world)),
        "\"~/.config/envai/ide/claude\"".into(),
    ] {
        line(&value);
        assert_eq!(state(), State::Ready, "{value}");
    }
    line("\"/else\"");
    assert_eq!(state(), State::Taken("/else".into()));
    line("{");
    assert!(matches!(state(), State::Unreadable(_)));
}

/// The settings of people who keep them in a repository are a link.
#[test]
fn settings_stay_the_file_and_as_readable_as_they_were() {
    let world = World::new();
    vscode(&world, ".vscode");
    let real = world.write("dotfiles/code.json", "{}");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o644)).unwrap();
    let user = support(&world).join("Code/User");
    let ide = || found(&world.home, &support(&world), &wrapper(&world)).remove(0);
    let link = user.join("settings.json");
    ide().set_up(&wrapper(&world)).unwrap();
    assert!(
        link.is_file() && ide().is_set_up(),
        "the folder is made too"
    );
    fs::remove_file(&link).unwrap();
    symlink(&real, &link).unwrap();
    assert!(ide().can_be_set_up() && !ide().is_set_up());
    ide().set_up(&wrapper(&world)).unwrap();
    assert!(ide().is_set_up() && !ide().can_be_set_up());
    assert!(link.symlink_metadata().unwrap().is_symlink());
    let mode = fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);
    ide().take_back().unwrap();
    assert!(ide().can_be_set_up());
    assert_eq!(leftovers(&user), [""; 0].map(PathBuf::from));
}

#[test]
fn jetbrains_types_claude_unless_it_was_told_otherwise() {
    let world = World::new();
    plugin(&world, "WebStorm2026.2");
    plugin(&world, "WebStorm2026.3");
    plugin(&world, "Daemon");
    fs::create_dir_all(support(&world).join("JetBrains/WebStorm2026.4")).unwrap();
    command(
        &world,
        "WebStorm2026.2",
        "<option name=\"claudeCommand\" value=\"/old\" />",
    );
    let state = || {
        let [(name, state)] = &told(&world)[..] else {
            panic!("{:?}", told(&world))
        };
        assert_eq!(name, "WebStorm 2026.3", "the newest that has the plugin");
        state.clone()
    };
    assert_eq!(state(), State::Ready);
    let option =
        |name: &str, value: &str| format!("<a><option name=\"{name}\" value=\"{value}\" /></a>");
    for (xml, expected) in [
        (option("other", "/x"), State::Ready),
        (option("claudeCommand", ""), State::Ready),
        (option("claudeCommand", "claude "), State::Ready),
        (option("claudeCommand", "envai run --"), State::Ready),
        (
            option("claudeCommand", "/opt/claude"),
            State::Taken("/opt/claude".into()),
        ),
    ] {
        command(&world, "WebStorm2026.3", &xml);
        assert_eq!(state(), expected, "{xml}");
        let ide = found(&world.home, &support(&world), &wrapper(&world)).remove(0);
        assert!(!ide.can_be_set_up() && !ide.is_set_up(), "{xml}");
    }
    let ide = found(&world.home, &support(&world), &wrapper(&world)).remove(0);
    ide.set_up(&wrapper(&world)).unwrap();
    ide.take_back().unwrap();
}

#[test]
fn the_program_is_for_its_owner_and_names_envai_whatever_it_is_called() {
    let world = World::new();
    let file = wrapper(&world);
    write_wrapper(&file, Path::new("/it's/envai")).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r"envai='/it'\''s/envai'"), "{text}");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!((mode(&file), mode(file.parent().unwrap())), (0o700, 0o700));
}

#[test]
fn only_a_program_with_its_whole_path_is_the_editors_own() {
    let world = World::new();
    let own = world.write("ext/own", "");
    let list = |first: &str| [OsString::from(first), "x".into()];
    let with_own = list(own.to_str().unwrap());
    assert_eq!(
        named_first(&with_own),
        (Some(own.as_path()), &with_own[1..])
    );
    for first in ["-p", "own", "Cargo.toml", "/gone/own", "/usr"] {
        let args = list(first);
        assert_eq!(named_first(&args), (None, &args[..]), "{first}");
    }
    assert_eq!(named_first(&[]), (None, &[][..]));
}

/// Each system keeps editors' settings in its own place: the editors and
/// JetBrains are looked for there, their extensions in the home folder.
#[test]
fn the_settings_are_looked_for_where_the_system_keeps_them() {
    for (os, place) in [
        (Os::Mac, "Library/Application Support"),
        (Os::Linux, ".config"),
    ] {
        let world = World::new();
        vscode(&world, ".vscode");
        let settings = world.paths_of(os).places.settings;
        assert_eq!(settings, world.home.join(place));
        let plugin = "JetBrains/GoLand2026.3/plugins/claude-code-jetbrains-plugin";
        fs::create_dir_all(settings.join(plugin)).unwrap();
        let found = found(&world.home, &settings, &wrapper(&world));
        let names: Vec<_> = found.iter().map(|ide| ide.name.as_str()).collect();
        assert_eq!(names, ["VS Code", "GoLand 2026.3"], "{os:?}");
        found[0].set_up(&wrapper(&world)).unwrap();
        assert!(settings.join("Code/User/settings.json").is_file(), "{os:?}");
    }
}
