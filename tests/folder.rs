mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use claude_nest::core::config::{Key, NestConfig};
use claude_nest::core::doctor::{Examined, Finding, Verdict, examine};
use claude_nest::core::fsutil::{expand_home, pasteable, tilde};
use claude_nest::core::nest::{Nest, checked_root};
use claude_nest::core::registry::{Record, Registry, RegistryStore};
use claude_nest::core::shell::Shell;
use claude_nest::ui::report;
use support::*;

#[test]
fn a_nest_is_private_and_ignores_itself() {
    let world = World::new();
    let nest = world.nest();
    nest.create().unwrap();
    assert_eq!(
        fs::read_to_string(nest.dir().join(".gitignore")).unwrap(),
        "*\n"
    );
    for dir in [nest.dir(), nest.profile(), nest.settings_dir()] {
        assert_eq!(
            fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
    }
}

#[test]
fn a_link_in_place_of_the_nest_is_refused() {
    let world = World::new();
    fs::create_dir_all(world.home.join("elsewhere")).unwrap();
    symlink(
        world.home.join("elsewhere"),
        world.root().join(".claude-nest"),
    )
    .unwrap();
    assert!(Nest::at(&world.root()).create().is_err());
}

#[test]
fn only_a_project_folder_can_be_nested() {
    let world = World::new();
    let nest = world.nest();
    assert_eq!(
        checked_root(&world.root(), &world.paths).unwrap(),
        world.root()
    );
    symlink(world.root(), world.home.join("alias")).unwrap();
    assert_eq!(
        checked_root(&world.home.join("alias"), &world.paths).unwrap(),
        world.root()
    );
    let file = world.write("note.txt", "x");
    for bad in [
        world.home.clone(),
        "/".into(),
        world.home.join("gone"),
        file,
        nest.profile(),
    ] {
        assert!(checked_root(&bad, &world.paths).is_err(), "{bad:?}");
    }
}

#[test]
fn removal_goes_to_the_trash_and_never_over_another() {
    let world = World::new();
    fs::create_dir_all(world.home.join(".Trash")).unwrap();
    let first = world.nest().move_to_trash(&world.home).unwrap().unwrap();
    let second = world.nest().move_to_trash(&world.home).unwrap().unwrap();
    assert_ne!(first, second);
    assert!(first.join("home").is_dir() && second.join("home").is_dir());
    assert_eq!(
        Nest::at(&world.root()).move_to_trash(&world.home).unwrap(),
        None
    );
}

#[test]
fn the_innermost_registered_folder_wins_and_an_unregistered_one_is_nothing() {
    let mut registry = Registry::default();
    for root in ["/w/app", "/w/app/inner"] {
        registry.nests.insert(root.into(), Record::default());
    }
    let find = |dir: &str| {
        registry
            .containing(Path::new(dir))
            .map(|(nest, _)| nest.root().to_path_buf())
    };
    assert_eq!(find("/w/app/src"), Some("/w/app".into()));
    assert_eq!(find("/w/app/inner/x"), Some("/w/app/inner".into()));
    assert_eq!(find("/w/app2"), None);
    assert_eq!(find("/w"), None);
}

#[test]
fn the_nests_below_come_nearest_first_and_only_living_ones() {
    let world = World::new();
    let dir = |name: &str| world.home.join(name);
    let mut registry = Registry::default();
    for name in ["w", "w/a/deep/er", "w/b/one", "w/z", "w-two/x", "w/gone"] {
        fs::create_dir_all(dir(name)).unwrap();
        registry.nests.insert(dir(name), Record::default());
    }
    fs::remove_dir(dir("w/gone")).unwrap();
    assert_eq!(
        registry.below(&dir("w")),
        [dir("w/z"), dir("w/b/one"), dir("w/a/deep/er")]
    );
    assert!(
        registry.below(&dir("w/z")).is_empty(),
        "a nest is not below itself"
    );
}

#[test]
fn a_suggested_path_survives_the_shell() {
    let home = Path::new("/Users/x");
    for (path, shown) in [
        ("/Users/x/work/app-1.0_b", "~/work/app-1.0_b"),
        ("/Users/x", "~"),
        ("/Users/x/проект", "~/проект"),
        ("/opt/app", "/opt/app"),
        ("/Users/x/my app", "'/Users/x/my app'"),
        ("/Users/x/a~b", "'/Users/x/a~b'"),
        ("/Users/x/$(id)", "'/Users/x/$(id)'"),
        ("/Users/x/it's", r"'/Users/x/it'\''s'"),
    ] {
        assert_eq!(pasteable(Path::new(path), home), shown);
    }
    for path in ["/Users/x/it's; $(id) `x` \"q\" \\", "/opt/a b"] {
        let command = format!("printf %s {}", pasteable(Path::new(path), home));
        for shell in ["zsh", "bash"] {
            let output = std::process::Command::new(shell)
                .args(["-c", &command])
                .output()
                .unwrap();
            assert_eq!(String::from_utf8(output.stdout).unwrap(), path, "{shell}");
        }
    }
}

#[test]
fn the_registry_survives_two_writers_and_refuses_a_broken_file() {
    let world = World::new();
    let file = world.paths.registry_file();
    assert_eq!(
        RegistryStore::new(file.clone()).load().unwrap(),
        Registry::default()
    );
    std::thread::scope(|scope| {
        for n in 0..8 {
            let file = file.clone();
            scope.spawn(move || {
                RegistryStore::new(file)
                    .update(|registry| {
                        registry
                            .nests
                            .insert(format!("/n/{n}").into(), Record::default());
                        Ok(())
                    })
                    .unwrap();
            });
        }
    });
    let store = RegistryStore::new(file.clone());
    assert_eq!(store.load().unwrap().nests.len(), 8);
    assert!(
        store
            .update(|registry| -> anyhow::Result<()> {
                registry.nests.clear();
                anyhow::bail!("no")
            })
            .is_err()
    );
    assert_eq!(
        store.load().unwrap().nests.len(),
        8,
        "a failed change is not kept"
    );
    fs::write(&file, "{").unwrap();
    assert!(store.update(|_| Ok(())).is_err());
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{",
        "a broken registry is not overwritten"
    );
}

#[test]
fn every_setting_reads_back_as_it_was_set() {
    let world = World::new();
    for dir in ["base", "docs", "media"] {
        fs::create_dir_all(world.home.join(dir)).unwrap();
    }
    let mut config = NestConfig::default();
    for (key, raw) in [
        ("base", "~/base"),
        ("channel", "2.1.330"),
        ("confine", "on"),
        ("allow-read", "~/docs,~/media"),
        ("inherit", "on"),
        ("env", "A=1,B=x=y"),
        ("env-keep", "ANTHROPIC_BASE_URL"),
        ("args", "--model,opus"),
    ] {
        let key = Key::parse(key).unwrap();
        config.set(key, raw, &world.home).unwrap();
        assert_eq!(config.get(key, &world.home), raw);
    }
    let json = serde_json::to_string(&config).unwrap();
    assert_eq!(serde_json::from_str::<NestConfig>(&json).unwrap(), config);
    for (key, raw, shown) in [
        ("base", "none", "none"),
        ("confine", "no", "off"),
        ("allow-read", "none", "none"),
        ("env", "", "none"),
        ("args", " a , , b ", "a,b"),
    ] {
        let key = Key::parse(key).unwrap();
        config.set(key, raw, &world.home).unwrap();
        assert_eq!(config.get(key, &world.home), shown);
    }
}

#[test]
fn a_bad_setting_is_refused() {
    let world = World::new();
    let file = world.write("file", "x");
    let mut config = NestConfig::default();
    for (key, raw) in [
        ("base", "~/gone"),
        ("base", file.to_str().unwrap()),
        ("channel", "nightly"),
        ("confine", "maybe"),
        ("allow-read", "~/gone"),
        ("inherit", ""),
        ("env", "NAME"),
        ("env", "1A=x"),
        ("env", "=x"),
        ("env", "A-B=x"),
        ("env", "CLAUDE_CONFIG_DIR=/x"),
        ("env-keep", "CLAUDE_CONFIG_DIR"),
    ] {
        assert!(
            config
                .set(Key::parse(key).unwrap(), raw, &world.home)
                .is_err(),
            "{key}={raw}"
        );
    }
    assert_eq!(config, NestConfig::default());
    assert!(
        Key::parse("colour")
            .unwrap_err()
            .to_string()
            .contains("env-keep")
    );
}

#[test]
fn paths_read_the_way_people_write_them() {
    let home = Path::new("/Users/x");
    assert_eq!(expand_home("~", home), home);
    assert_eq!(expand_home("~/a b", home), Path::new("/Users/x/a b"));
    assert_eq!(expand_home("~other/a", home), Path::new("~other/a"));
    assert_eq!(expand_home("/a", home), Path::new("/a"));
    assert_eq!(tilde(home, home), "~");
    assert_eq!(tilde(Path::new("/Users/x/a"), home), "~/a");
    assert_eq!(tilde(Path::new("/Users/xy"), home), "/Users/xy");
}

#[test]
fn the_hook_is_added_once_and_keeps_the_file() {
    let world = World::new();
    for (shell, rc) in [
        (Shell::Zsh, ".zshrc"),
        (Shell::Bash, ".bash_profile"),
        (Shell::Fish, ".config/fish/config.fish"),
    ] {
        world.write(rc, "mine=1");
        assert!(!shell.is_hooked(&world.home));
        assert!(shell.add_hook(&world.home).unwrap());
        assert!(!shell.add_hook(&world.home).unwrap());
        let text = fs::read_to_string(world.home.join(rc)).unwrap();
        assert_eq!(text, format!("mine=1\n{}\n", shell.rc_line()));
        assert!(shell.is_hooked(&world.home));
    }
    let empty = World::new();
    assert!(Shell::Fish.add_hook(&empty.home).unwrap());
    assert_eq!(Shell::parse("/bin/zsh").unwrap(), Shell::Zsh);
    assert_eq!(Shell::parse("bash").unwrap(), Shell::Bash);
    assert_eq!(Shell::parse("/opt/fish").unwrap(), Shell::Fish);
    assert!(Shell::parse("tcsh").is_err());
    assert!(Shell::parse("").is_err());
}

/// The line a person is told to paste is the one the hook is known by.
#[test]
fn until_the_shell_has_the_hook_the_person_is_told() {
    let world = World::new();
    let home = &world.home;
    let root = home.join("work/app");
    assert_eq!(
        report::start(&root, None, home),
        "Start it in ~/work/app with claude-nest run"
    );
    let said = report::without_hook(None, home).unwrap();
    assert!(said.ends_with("your usual one"), "{said}");
    for shell in [Shell::Zsh, Shell::Bash, Shell::Fish] {
        assert!(report::start(&root, Some(shell), home).ends_with("with claude-nest run"));
        let said = report::without_hook(Some(shell), home).unwrap();
        let command = said.lines().nth(1).unwrap().trim();
        let rc = shell.rc_file(home);
        fs::create_dir_all(rc.parent().unwrap()).unwrap();
        fs::write(&rc, "mine=1\n").unwrap();
        let ran = std::process::Command::new("sh")
            .args(["-c", command])
            .env("HOME", home)
            .status();
        assert!(ran.unwrap().success(), "{command}");
        assert!(
            fs::read_to_string(&rc).unwrap().starts_with("mine=1\n"),
            "{command}"
        );
        assert!(
            report::without_hook(Some(shell), home).is_none(),
            "{command}"
        );
        assert!(report::start(&root, Some(shell), home).ends_with("with claude"));
    }
}

/// The real hook in a real shell, with stand-ins for both programs. The
/// script is read line by line, as a terminal reads it, so aliases count.
#[test]
fn the_hook_sends_claude_to_the_nest_only_inside_one() {
    for (shell, args, aliases) in [
        ("zsh", ["-f", "-s"], "setopt aliases"),
        ("bash", ["--norc", "-s"], "shopt -s expand_aliases"),
    ] {
        let world = World::new();
        world.write("bin/claude", "#!/bin/sh\necho \"global $*\"\n");
        world.write(
            "bin/claude-nest",
            "#!/bin/sh\ncase $1 in which) [ -f here ];; run) shift 2; for a in \"$@\"; do printf '[%s]' \"$a\"; done;; esac\n",
        );
        for name in ["claude", "claude-nest"] {
            let file = world.home.join("bin").join(name);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let hook = Shell::parse(shell).unwrap().hook();
        let script = world.write(
            "script",
            &format!("{aliases}\nalias claude=nothing\n{hook}\nclaude 'a b' -p\ntouch here\nclaude 'a b' -p\n"),
        );
        let path = format!("{}:/usr/bin:/bin", world.home.join("bin").display());
        let output = std::process::Command::new(shell)
            .args(args)
            .stdin(fs::File::open(script).unwrap())
            .current_dir(world.root())
            .env("PATH", path)
            .output()
            .unwrap();
        let errors = String::from_utf8_lossy(&output.stderr);
        let text = String::from_utf8(output.stdout).unwrap();
        assert_eq!(text, "global a b -p\n[a b][-p]", "{shell}: {errors}");
    }
}

fn verdict(findings: &[Finding], title: &str) -> Verdict {
    findings
        .iter()
        .find(|f| f.title.starts_with(title))
        .unwrap_or_else(|| panic!("{title}"))
        .verdict
}

#[test]
fn the_doctor_tells_well_from_broken() {
    let world = World::new();
    let (nest, mut record) = world.installed("claude");
    let shell = Some(Shell::Zsh);
    let look = |record: &Record, shell| {
        examine(&Examined {
            nest: &nest,
            record,
            paths: &world.paths,
            shell,
        })
    };

    let findings = look(&record, shell);
    assert_eq!(verdict(&findings, "Claude is the one"), Verdict::Good);
    assert_eq!(
        verdict(&findings, "Signed"),
        Verdict::Broken,
        "a script has no signature"
    );
    assert_eq!(verdict(&findings, "Out of git"), Verdict::Good);
    assert_eq!(verdict(&findings, "Profile"), Verdict::Good);
    assert_eq!(verdict(&findings, "Base"), Verdict::Good);
    assert_eq!(verdict(&findings, "Typing"), Verdict::Attention);
    assert_eq!(verdict(&findings, "No skills"), Verdict::Good);

    Shell::Zsh.add_hook(&world.home).unwrap();
    world.write("work/.claude/skills/x/SKILL.md", "x");
    record.config.base = Some(world.home.join("gone"));
    fs::set_permissions(nest.profile(), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(nest.binary(), "evil").unwrap();
    let findings = look(&record, shell);
    assert_eq!(verdict(&findings, "Claude is the one"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Profile"), Verdict::Attention);
    assert_eq!(verdict(&findings, "Base"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Typing"), Verdict::Good);
    assert_eq!(verdict(&findings, "No skills"), Verdict::Attention);

    git(nest.root(), &["init", "-q"]);
    git(nest.root(), &["add", "-f", ".claude-nest/bin/claude"]);
    world.write("base/settings.json", "{");
    record.config.base = Some(world.home.join("base"));
    fs::remove_file(nest.binary()).unwrap();
    let findings = look(&record, None);
    assert_eq!(verdict(&findings, "Claude is the one"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Out of git"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Base"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Typing"), Verdict::Attention);
    assert_eq!(
        verdict(&findings, "No skills"),
        Verdict::Good,
        "they stop at the repository root"
    );

    world.write("base/settings.json", "{}");
    fs::remove_dir_all(nest.profile()).unwrap();
    record.installed = None;
    let findings = look(&record, shell);
    assert_eq!(verdict(&findings, "Claude is the one"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Profile"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Base"), Verdict::Good);
}

#[test]
fn parent_skills_stop_at_the_repository_above() {
    let world = World::new();
    fs::create_dir_all(world.home.join("work/repo/app")).unwrap();
    let nest = Nest::at(&world.home.join("work/repo/app"));
    nest.create().unwrap();
    world.write("work/.claude/skills/x/SKILL.md", "x");
    let record = Record::default();
    let look = || {
        examine(&Examined {
            nest: &nest,
            record: &record,
            paths: &world.paths,
            shell: None,
        })
    };
    assert_eq!(verdict(&look(), "No skills"), Verdict::Attention);
    git(&world.home.join("work/repo"), &["init", "-q"]);
    assert_eq!(verdict(&look(), "No skills"), Verdict::Good);
}
