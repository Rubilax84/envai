mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use envai::core::agent::AgentKind;
use envai::core::config::{Key, NestConfig};
use envai::core::doctor::{Examined, Finding, Verdict, examine};
use envai::core::fsutil::{expand_home, pasteable, tilde};
use envai::core::fsutil::{lock_file, own_dir, private_dir};
use envai::core::nest::{Nest, checked_root};
use envai::core::os::Os;
use envai::core::registry::{Record, Registry, RegistryStore};
use envai::core::shell::{Shell, Terminal};
use envai::core::typing::{Typing, set_up};
use envai::ui::report;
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
    symlink(world.home.join("elsewhere"), world.root().join(".envai")).unwrap();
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
    let first = world.nest().move_to_trash(world.trash()).unwrap().unwrap();
    let second = world.nest().move_to_trash(world.trash()).unwrap().unwrap();
    assert_ne!(first, second);
    assert!(first.join("home").is_dir() && second.join("home").is_dir());
    assert_eq!(
        Nest::at(&world.root())
            .move_to_trash(world.trash())
            .unwrap(),
        None
    );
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
        registry.below(AgentKind::Claude, &dir("w")),
        [dir("w/z"), dir("w/b/one"), dir("w/a/deep/er")]
    );
    assert!(
        registry.below(AgentKind::Claude, &dir("w/z")).is_empty(),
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
        ("allow-edit", "~/media,~/docs"),
        ("allow-recall", "on"),
        ("judge", "local"),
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
        ("allow-edit", "none", "none"),
        ("judge", " none ", "unset"),
        ("env", "", "none"),
        ("args", " a , , b ", "a,b"),
    ] {
        let key = Key::parse(key).unwrap();
        config.set(key, raw, &world.home).unwrap();
        assert_eq!(config.get(key, &world.home), shown);
    }
}

#[test]
fn the_secrets_of_the_arguments_are_never_shown_but_kept() {
    let home = Path::new("/nowhere");
    let random = concat!("Q7f", "Kp2Lm9Xw4Rt8Vb3Nc6Hy1Jd5Gs0Za");
    let mut config = NestConfig::default();
    let raw = format!("--model,opus,--password,hunter2,--api-key={random},--verbose");
    config.set(Key::Args, &raw, home).unwrap();
    let masked = "--model,opus,--password,[masked],--api-key=[masked],--verbose";
    // Asked by name, in the settings, and to a script: masked, the rest as set.
    assert_eq!(config.get(Key::Args, home), masked);
    assert_eq!(config.shown(Key::Args, home), masked);
    let for_script = config.without_values();
    assert_eq!(for_script.args.join(","), masked);
    // What Claude is started with is what was set.
    assert_eq!(config.args.join(","), raw);
    assert_eq!(for_script.env, config.env);

    // An argument with a tab in it blurs where one ends: every one is hidden.
    config.args = vec!["--x".into(), "a\tb".into()];
    assert_eq!(config.get(Key::Args, home), "hidden,hidden");
    assert_eq!(config.without_values().args, ["hidden", "hidden"]);

    config.args = Vec::new();
    assert_eq!(config.get(Key::Args, home), "none");
    assert!(config.without_values().args.is_empty());
}

#[test]
fn the_lock_of_the_list_is_the_owner_s_alone_even_one_made_wider_before() {
    let world = World::new();
    let store = RegistryStore::new(world.paths.registry_file());
    let lock = world.paths.registry_file().with_file_name("nests.lock");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;

    store.update(|_| Ok(())).unwrap();
    assert_eq!(mode(&lock), 0o600, "a new one");

    fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
    store.update(|_| Ok(())).unwrap();
    assert_eq!(mode(&lock), 0o600, "one an older envai made");
}

#[test]
fn a_lock_file_is_made_private_and_keeps_what_it_holds() {
    let world = World::new();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let new = world.home.join("new.lock");
    drop(lock_file(&new).unwrap());
    assert_eq!(mode(&new), 0o600);

    for before in [0o644, 0o640, 0o600] {
        let old = world.write("old.lock", "kept");
        fs::set_permissions(&old, fs::Permissions::from_mode(before)).unwrap();
        drop(lock_file(&old).unwrap());
        assert_eq!(mode(&old), 0o600, "{before:o}");
        assert_eq!(fs::read_to_string(&old).unwrap(), "kept");
    }
    assert!(lock_file(&world.home.join("gone/x.lock")).is_err());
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
        ("allow-edit", "~/gone"),
        ("allow-edit", "~"),
        ("allow-edit", "/"),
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

fn terminal(shell: Shell, world: &World) -> Terminal {
    Terminal::new(shell, &world.home, None)
}

#[test]
fn the_terminal_is_set_up_once_and_keeps_its_file() {
    for (shell, rc) in [
        (Shell::Zsh, ".zshrc"),
        (Shell::Bash, ".bash_profile"),
        (Shell::Fish, ".config/fish/config.fish"),
    ] {
        let world = World::new();
        world.write(rc, "mine=1");
        let terminal = terminal(shell, &world);
        assert!(!terminal.is_hooked());
        assert!(terminal.add_hook().unwrap());
        assert!(!terminal.add_hook().unwrap());
        let text = fs::read_to_string(world.home.join(rc)).unwrap();
        assert_eq!(text, format!("mine=1\n{}\n", shell.rc_line()));
        let others = [Shell::Zsh, Shell::Bash, Shell::Fish];
        for other in others.into_iter().filter(|other| *other != shell) {
            assert!(
                !Terminal {
                    shell: other,
                    rc_file: terminal.rc_file.clone()
                }
                .is_hooked()
            );
        }
    }
    let empty = World::new();
    assert!(terminal(Shell::Fish, &empty).add_hook().unwrap());
    assert_eq!(Shell::parse("/bin/zsh").unwrap(), Shell::Zsh);
    assert_eq!(Shell::parse("bash").unwrap(), Shell::Bash);
    assert_eq!(Shell::parse("/opt/fish").unwrap(), Shell::Fish);
    assert!(Shell::parse("tcsh").is_err());
    assert!(Shell::parse("").is_err());
}

#[test]
fn a_line_of_an_older_version_counts_and_a_comment_does_not() {
    let world = World::new();
    let zsh = terminal(Shell::Zsh, &world);
    for (line, known) in [
        ("eval \"$(envai shell zsh)\"", true),
        ("  eval \"$(command envai shell zsh)\" # mine", true),
        ("# eval \"$(envai shell zsh)\"", false),
        ("eval \"$(envai shell bash)\"", false),
        ("  # eval \"$(envai shell zsh)\"", false),
        ("", false),
    ] {
        world.write(".zshrc", &format!("a=1\n{line}\n"));
        assert_eq!(zsh.is_hooked(), known, "{line}");
    }
}

#[test]
fn the_file_is_the_one_the_shell_reads() {
    let world = World::new();
    let home = &world.home;
    let away = home.join("zsh");
    let at = |shell, dir| Terminal::new(shell, home, dir).rc_file;
    assert_eq!(at(Shell::Zsh, Some(away.as_path())), away.join(".zshrc"));
    assert_eq!(at(Shell::Zsh, Some(Path::new(""))), home.join(".zshrc"));
    assert_eq!(
        at(Shell::Fish, Some(away.as_path())),
        home.join(".config/fish/config.fish")
    );
    assert_eq!(
        at(Shell::Bash, Some(away.as_path())),
        home.join(".bash_profile")
    );
    for name in [".profile", ".bash_login", ".bash_profile"] {
        world.write(name, "");
        assert_eq!(
            at(Shell::Bash, None),
            home.join(name),
            "a new file would hide it"
        );
    }
}

#[test]
fn typing_is_made_to_work_only_where_it_may_and_can() {
    let world = World::new();
    let zsh = terminal(Shell::Zsh, &world);
    assert_eq!(set_up(None, true), Typing::OpensAnother);
    assert_eq!(set_up(Some(&zsh), false), Typing::OpensAnother);
    assert!(!zsh.rc_file.exists());
    assert_eq!(set_up(Some(&zsh), true), Typing::WorksInNewTerminals);
    assert_eq!(set_up(Some(&zsh), true), Typing::Works);
    assert_eq!(set_up(Some(&zsh), false), Typing::Works);
    let stuck = Terminal {
        shell: Shell::Zsh,
        rc_file: world.home.join("work"),
    };
    assert_eq!(set_up(Some(&stuck), true), Typing::OpensAnother);
}

#[test]
fn the_person_is_told_what_to_type() {
    let world = World::new();
    let say = |typing| {
        report::start(
            &world.home.join("work/app"),
            &typing,
            &world.home,
            AgentKind::Claude,
        )
    };
    assert_eq!(say(Typing::Works), "Type claude in ~/work/app to start it");
    assert_eq!(
        say(Typing::WorksInNewTerminals),
        "Open a new terminal and type claude in ~/work/app"
    );
    assert_eq!(
        say(Typing::OpensAnother),
        "Type envai run in ~/work/app to start it. Plain claude opens your other one"
    );
    let codex = |typing| {
        let root = world.home.join("work/app");
        report::start(&root, &typing, &world.home, AgentKind::Codex)
    };
    assert_eq!(codex(Typing::Works), "Type codex in ~/work/app to start it");
    assert_eq!(
        codex(Typing::WorksInNewTerminals),
        "Open a new terminal and type codex in ~/work/app"
    );
    assert_eq!(
        codex(Typing::OpensAnother),
        "Type envai run --agent codex in ~/work/app to start it. Plain codex opens your other one"
    );
}

/// The line itself, in the shells of this Mac: it sets `claude` up where
/// envai is, and says nothing where it is not.
#[test]
fn the_line_is_quiet_without_the_program() {
    let world = World::new();
    let program = world.write("bin/envai", "#!/bin/sh\necho 'ready=yes'\n");
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    for (name, shell) in [("zsh", Shell::Zsh), ("bash", Shell::Bash)] {
        for (path, expected) in [
            ("/usr/bin:/bin".to_owned(), "[]"),
            (
                format!("{}/bin:/usr/bin:/bin", world.home.display()),
                "[yes]",
            ),
        ] {
            let output = std::process::Command::new(format!("/bin/{name}"))
                .args(["-c", &format!("{}\necho \"$? [$ready]\"", shell.rc_line())])
                .env("PATH", path)
                .output()
                .unwrap();
            assert_eq!(
                String::from_utf8(output.stdout).unwrap(),
                format!("0 {expected}\n")
            );
            assert!(output.stderr.is_empty(), "{name}");
        }
    }
}

/// The real hook in a real shell, with stand-ins for both programs. The
/// script is read line by line, as a terminal reads it, so aliases count.
#[test]
fn the_hook_sends_claude_to_the_nest_only_inside_one() {
    for (shell, args, aliases) in [
        ("zsh", ["-f", "-s"], "setopt aliases"),
        ("bash", ["--norc", "-s"], "shopt -s expand_aliases"),
        ("fish", ["--no-config", "--private"], "true"),
    ] {
        if shell == "fish"
            && std::process::Command::new(shell)
                .arg("-v")
                .output()
                .is_err()
        {
            eprintln!("no fish here; GitLab has one");
            continue;
        }
        let world = World::new();
        world.write("bin/claude", "#!/bin/sh\necho \"global $*\"\n");
        world.write(
            "bin/envai",
            "#!/bin/sh\ncase $1 in which) [ -f broken ] && { echo broken >&2; exit 2; }; [ -f here ];; run) shift 2; for a in \"$@\"; do printf '[%s]' \"$a\"; done;; esac\n",
        );
        for name in ["claude", "envai"] {
            let file = world.home.join("bin").join(name);
            fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        let hook = Shell::parse(shell).unwrap().hook();
        let script = world.write(
            "script",
            &format!("{aliases}\nalias claude=nothing\n{hook}\nclaude 'a b' -p\ntouch here\nclaude 'a b' -p\ntouch broken\nclaude || echo ' stopped'\n"),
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
        assert_eq!(
            text, "global a b -p\n[a b][-p] stopped\n",
            "{shell}: {errors}"
        );
        assert!(errors.contains("broken"), "{shell} says why: {errors}");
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
    let shell = Some(terminal(Shell::Zsh, &world));
    let mac = world.paths_of(Os::Mac);
    let look = |record: &Record, terminal| {
        examine(&Examined {
            nest: &nest,
            record,
            paths: &mac,
            terminal,
            sandboxed: false,
            path: None,
        })
    };

    let findings = look(&record, shell.clone());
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

    shell.as_ref().unwrap().add_hook().unwrap();
    world.write("work/.claude/skills/x/SKILL.md", "x");
    record.config.base = Some(world.home.join("gone"));
    fs::set_permissions(nest.profile(), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(nest.binary(), "evil").unwrap();
    let findings = look(&record, shell.clone());
    assert_eq!(verdict(&findings, "Claude is the one"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Profile"), Verdict::Attention);
    assert_eq!(verdict(&findings, "Base"), Verdict::Broken);
    assert_eq!(verdict(&findings, "Typing"), Verdict::Good);
    assert_eq!(verdict(&findings, "No skills"), Verdict::Attention);

    git(nest.root(), &["init", "-q"]);
    git(nest.root(), &["add", "-f", ".envai/bin/claude"]);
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
    let findings = look(&record, shell.clone());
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
            terminal: None,
            sandboxed: false,
            path: None,
        })
    };
    assert_eq!(verdict(&look(), "No skills"), Verdict::Attention);
    git(&world.home.join("work/repo"), &["init", "-q"]);
    assert_eq!(verdict(&look(), "No skills"), Verdict::Good);
}

#[test]
fn a_place_of_ones_own_is_a_real_folder_that_only_its_owner_enters() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = tempfile::tempdir().unwrap();
    let me = fs::metadata(dir.path()).unwrap().uid();
    let place = dir.path().join("place");
    own_dir(&place, me).unwrap();
    own_dir(&place, me).expect("made before, by the same person");
    let mode = fs::metadata(&place).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    assert!(own_dir(&place, me + 1).is_err(), "made by somebody else");

    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&place, &link).unwrap();
    assert!(own_dir(&link, me).is_err(), "a link to somewhere");
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(own_dir(&file, me).is_err(), "a file");
    fs::set_permissions(&place, fs::Permissions::from_mode(0o770)).unwrap();
    assert!(own_dir(&place, me).is_err(), "open to a group");
    let nowhere = own_dir(&dir.path().join("no/place"), me).unwrap_err();
    assert!(nowhere.to_string().contains("cannot create"), "{nowhere}");
}

#[test]
fn a_private_folder_made_wider_before_is_narrowed_and_a_link_is_left() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mode =
        |path: &std::path::Path| fs::symlink_metadata(path).unwrap().permissions().mode() & 0o777;
    let new = dir.path().join("a/b");
    private_dir(&new).unwrap();
    assert_eq!(mode(&new), 0o700, "made");
    for wider in [0o755, 0o770, 0o701] {
        fs::set_permissions(&new, fs::Permissions::from_mode(wider)).unwrap();
        private_dir(&new).unwrap();
        assert_eq!(mode(&new), 0o700, "{wider:o}");
    }
    fs::set_permissions(&new, fs::Permissions::from_mode(0o500)).unwrap();
    private_dir(&new).unwrap();
    assert_eq!(mode(&new), 0o500, "narrower stays");
    let shared = dir.path().join("shared");
    fs::create_dir(&shared).unwrap();
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o750)).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&shared, &link).unwrap();
    private_dir(&link).unwrap();
    assert_eq!(mode(&shared), 0o750, "a link's folder");
    let file = dir.path().join("file");
    fs::write(&file, "").unwrap();
    assert!(private_dir(&file).is_err(), "a file");
}

/// Inside Claude's sandbox every signature looks broken. The sum still tells
/// a binary that was replaced.
#[test]
fn a_signature_that_cannot_be_checked_is_not_called_broken() {
    let world = World::new();
    let (nest, record) = world.installed("#!/bin/sh\n");
    let mac = world.paths_of(Os::Mac);
    let look = |sandboxed| {
        examine(&Examined {
            nest: &nest,
            record: &record,
            paths: &mac,
            terminal: None,
            sandboxed,
            path: None,
        })
    };
    assert_eq!(verdict(&look(false), "Signed"), Verdict::Broken);
    assert_eq!(verdict(&look(true), "Signed"), Verdict::Attention);
    fs::write(nest.binary(), "replaced").unwrap();
    assert_eq!(verdict(&look(true), "Claude is the one"), Verdict::Broken);
}

fn json_of(config: &NestConfig) -> serde_json::Value {
    serde_json::to_value(config).unwrap()
}

/// A list kept before there was a second one is still read, and one that does
/// not use it is read by what does not know it.
#[test]
fn the_folders_to_edit_are_kept_only_when_there_are_some() {
    let mut config = NestConfig::default();
    let json = serde_json::to_value(&config).unwrap();
    assert!(json.get("allow_edit").is_none() && json.get("allow_read").is_some());
    assert_eq!(serde_json::from_value::<NestConfig>(json).unwrap(), config);
    assert!(
        json_of(&NestConfig::default())
            .get("allow_recall")
            .is_none()
    );
    config.allow_recall = true;
    config.allow_edit = vec!["/a".into()];
    let json = serde_json::to_value(&config).unwrap();
    assert_eq!(serde_json::from_value::<NestConfig>(json).unwrap(), config);
}

#[test]
fn the_sites_are_kept_only_when_they_were_named() {
    let home = Path::new("/Users/x");
    let mut config = NestConfig::default();
    let json = serde_json::to_value(&config).unwrap();
    assert!(json.get("allow_net").is_none());
    assert_eq!(config.get(Key::AllowNet, home), "any");
    for (raw, shown) in [
        ("none", "none"),
        ("b.org,a.org", "a.org,b.org"),
        ("any", "any"),
    ] {
        config.set(Key::AllowNet, raw, home).unwrap();
        assert_eq!(config.get(Key::AllowNet, home), shown);
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json.get("allow_net").is_some(), shown != "any");
        assert_eq!(serde_json::from_value::<NestConfig>(json).unwrap(), config);
    }
    config.set(Key::AllowNet, "none", home).unwrap();
    assert!(config.set(Key::AllowNet, "*", home).is_err());
    assert_eq!(config.get(Key::AllowNet, home), "none", "kept as it was");
}

#[test]
fn the_servers_are_kept_only_when_they_were_named() {
    let home = Path::new("/Users/x");
    let mut config = NestConfig::default();
    let json = serde_json::to_value(&config).unwrap();
    assert!(json.get("allow_mcp").is_none());
    assert_eq!(config.get(Key::AllowMcp, home), "any");
    for (raw, shown) in [("none", "none"), ("b,a", "a,b"), ("any", "any")] {
        config.set(Key::AllowMcp, raw, home).unwrap();
        assert_eq!(config.get(Key::AllowMcp, home), shown);
        let json = serde_json::to_value(&config).unwrap();
        assert_eq!(json.get("allow_mcp").is_some(), shown != "any");
        assert_eq!(serde_json::from_value::<NestConfig>(json).unwrap(), config);
    }
    config.set(Key::AllowMcp, "none", home).unwrap();
    assert!(config.set(Key::AllowMcp, "*", home).is_err());
    assert_eq!(config.get(Key::AllowMcp, home), "none", "kept as it was");
}
