//! What Tab offers, as the shells get it.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use envai::core::agent::AgentKind;
use envai::core::folders::Folders;
use envai::core::registry::{Record, RegistryStore};
use envai::core::room::entry::{Member, Setup};
use envai::core::room::store::Rooms;
use envai::core::shell::Shell;
use support::*;

/// Two profiles made by hand, and a folder that was told to use one.
fn world() -> World {
    let world = World::new();
    for name in [".claude-hand", ".claude-$(touch ran)"] {
        world.write(&format!("{name}/.claude.json"), "{}");
    }
    let hand = world.home.join(".claude-hand");
    let store = RegistryStore::new(world.paths.registry_file());
    let told = store.update(|registry| {
        let group = Folders {
            read: vec![world.home.join("docs")],
            edit: vec![world.home.join("api")],
        };
        let mut record = Record::default();
        for name in ["back", "$(touch ran)"] {
            record.config.groups.insert(name.into(), group.clone());
        }
        registry.profiles.insert(hand.clone(), record);
        registry.folders.insert(world.root(), hand);
        Ok(())
    });
    told.unwrap();
    // A Claude envai keeps, and a file there that is no version.
    world.write(&world.cache("2.1.330"), "claude");
    world.write(&world.cache("2.1.330.partial"), "");
    let rooms = Rooms::at(world.paths.rooms_dir());
    for name in ["plan", "talk"] {
        let members = ["a", "b"].map(|name| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        });
        let setup = Setup {
            topic: "t".into(),
            members: members.into(),
            rounds: 1,
            turn_limit: 5,
            review: None,
        };
        rooms.open_new(name, setup).unwrap();
    }
    // The other way round than by name.
    let setup = world.paths.rooms_dir().join("plan/room.json");
    let plan = fs::File::options().append(true).open(setup).unwrap();
    plan.set_modified(std::time::UNIX_EPOCH).unwrap();
    let moved = r#"{"original": "/x", "time": "t", "files": {}, "findings": []}"#;
    let quarantine = world
        .paths
        .config_dir
        .join("scan/quarantine/20260101-000000-1");
    fs::create_dir_all(&quarantine).unwrap();
    fs::write(quarantine.join("manifest.json"), moved).unwrap();
    world
}

fn envai(world: &World, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(args)
        .current_dir(world.root())
        .env_clear()
        .env("HOME", &world.home)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

/// The skins there are, however many.
fn skins() -> String {
    let names: Vec<_> = envai::ui::dashboard::SKINS
        .iter()
        .map(|skin| skin.name)
        .collect();
    names.join(" ")
}

/// The names alone, on one line.
fn offered(world: &World, line: &str) -> String {
    let words: Vec<_> = line.split(' ').collect();
    let output = envai(world, &[&["complete", "--"], &words[..]].concat());
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{line}"
    );
    let text = String::from_utf8(output.stdout).unwrap();
    let names = text.lines().map(|line| line.split('\t').next().unwrap());
    names.collect::<Vec<_>>().join(" ")
}

#[test]
fn every_place_of_a_line_has_its_own_offer() {
    let world = world();
    for (line, expected) in [
        ("u", "use unuse update upgrade uninstall"),
        ("ins", "install"),
        (
            "install ",
            "claude codex agy codeglance claude@stable claude@latest",
        ),
        ("install claude@", "claude@stable claude@latest"),
        ("install codex ", ""),
        ("uninstall ", "claude@2.1.330 codex agy codeglance"),
        ("uninstall c", "claude@2.1.330 codex codeglance"),
        ("uninstall --y", "--yes"),
        ("ls-remote ", "claude codex agy codeglance"),
        ("ls", "ls ls-remote"),
        ("shell", ""),
        ("use ", "main touch-ran- hand"),
        ("use ha", "hand"),
        ("codeglance ", "on off"),
        ("codeglance off ", "main touch-ran- hand"),
        ("use hand ", ":dirs"),
        ("use hand x ", ""),
        ("unuse x", ":dirs"),
        ("rm h", "hand"),
        ("alias h", "hand"),
        ("alias hand ", ""),
        ("add ", ""),
        ("add --b", "--base"),
        ("add x --base ", ":dirs"),
        ("config con", "confine"),
        ("config confine ", "on off"),
        ("config inherit o", "on off"),
        ("config channel ", "usual stable latest"),
        ("config base ", ":dirs"),
        ("config allow-read ", ":dirs"),
        ("config allow-edit ", ":dirs"),
        ("config allow-recall ", "on off"),
        ("config judge l", "local"),
        ("config allow-net a", "any"),
        ("config allow-mcp ", "any none"),
        ("config env ", ""),
        ("config nope ", ""),
        ("config --profile ", "main touch-ran- hand"),
        ("config --profile hand confine ", "on off"),
        ("config confine --profile hand o", "on off"),
        ("config -profile conf", "confine"),
        ("status --json h", "hand"),
        ("rm -y h", "hand"),
        ("rm --y", "--yes"),
        ("update --to l", "latest"),
        ("group ", "$(touch ran) back"),
        ("group x", ""),
        ("group --profile hand ", "$(touch ran) back"),
        ("group --profile main ", ""),
        ("group back ", ":dirs"),
        ("group back x ", ":dirs"),
        ("group back x --read ", ":dirs"),
        ("skin ", &skins()),
        ("skin cl", "classic"),
        ("skin classic ", ""),
        ("why ", ":files"),
        ("why --profile hand ", ":files"),
        ("run ", ""),
        ("run --", "--profile --agent"),
        ("run --agent ", "claude codex agy"),
        ("add x --agent a", "agy"),
        ("add x --agent c", "claude codex"),
        ("run -- -", ""),
        ("run --profile hand -- --", ""),
        ("ide --", "--undo"),
        ("nope ", ""),
        ("room ", "list open start show say reopen decision"),
        ("room s", "start show say"),
        ("room show ", "talk plan"),
        ("room show p", "plan"),
        ("room show plan ", ""),
        ("room open ", ""),
        ("room open x --t", "--topic --turn-limit"),
        ("room nope ", ""),
        ("copy ", "start open list diff take drop"),
        ("copy start --agent c", "claude codex"),
        ("copy start --profile h", "hand"),
        ("copy open ", ""),
        ("copy diff --only ", ":files"),
        ("copy start -- ", ""),
        ("watch ", "on off restore forget"),
        ("watch --d", ""),
        ("watch restore ", "20260101-000000-1"),
        ("--version", ""),
    ] {
        assert_eq!(offered(&world, line), expected, "{line:?}");
    }
    assert!(offered(&world, "").starts_with("list ls current use"));
    assert!(
        !offered(&world, "").contains("which"),
        "hidden ones are not for hands"
    );
    assert!(!offered(&world, "run --").contains("--ide"));
    let none = envai(&world, &["complete"]);
    assert!(none.status.success() && none.stdout.is_empty());
}

/// A disk gives the names of a folder in an order of its own, so there are
/// enough of them that it is not theirs by chance.
#[test]
fn rooms_and_versions_come_in_their_order() {
    let world = world();
    for number in (10..40).rev() {
        world.write(&world.cache(&format!("3.0.{number}")), "claude");
        fs::create_dir_all(world.paths.rooms_dir().join(format!("r{number}"))).unwrap();
    }
    let all = |name: &str| {
        let names = (10..40).map(|number| format!("{name}{number}"));
        names.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(offered(&world, "room show r"), all("r"));
    assert_eq!(offered(&world, "uninstall claude@3"), all("claude@3.0."));
}

#[test]
fn a_name_comes_with_what_it_is() {
    let world = world();
    let lines = |words: &[&str]| {
        let output = envai(&world, &[&["complete", "--"], words].concat());
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(lines(&["use", "ha"]), "hand\t~/.claude-hand\n");
    assert_eq!(lines(&["group", "b"]), "back\t~/api; to read ~/docs\n");
    assert_eq!(lines(&["upg"]), "upgrade\tBring the newest envai itself\n");
    assert_eq!(
        lines(&["config", "conf"]),
        "confine\tkeep Claude's file access inside the folder\n"
    );
    world.write(".claude-a\u{1b}[2Jb/.claude.json", "{}");
    assert!(!lines(&["use", ""]).contains('\u{1b}'));
}

/// A list can be written by hand.
#[test]
fn a_name_that_would_not_be_shown_as_it_is_is_not_offered() {
    let world = world();
    let store = RegistryStore::new(world.paths.registry_file());
    let hand = world.home.join(".claude-hand");
    let told = store.update(|registry| {
        let groups = &mut registry.profiles.get_mut(&hand).unwrap().config.groups;
        groups.insert("a\u{1b}[2Jb".into(), Folders::default());
        Ok(())
    });
    told.unwrap();
    assert_eq!(
        offered(&world, "group --profile hand "),
        "$(touch ran) back"
    );
}

#[test]
fn a_list_that_cannot_be_read_offers_no_names() {
    let world = world();
    world.write(".config/envai/nests.json", "{");
    assert_eq!(offered(&world, "use "), "");
    assert_eq!(offered(&world, "group "), "");
    assert_eq!(offered(&world, "upg"), "upgrade");
}

/// A shell that has what `envai shell` prints, then `script`.
fn shell(world: &World, program: &str, shell: &str, script: &str) -> String {
    fs::create_dir_all(world.home.join("bin")).unwrap();
    let link = world.home.join("bin/envai");
    let _ = std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_envai"), &link);
    let hook = envai(world, &["shell", shell]).stdout;
    let text = format!("{}\n{script}\n", String::from_utf8(hook).unwrap());
    let file = world.write("script", &text);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    let output = Command::new(program)
        .arg(file)
        .current_dir(world.root())
        .env_clear()
        .env("HOME", &world.home)
        .env(
            "PATH",
            format!("{}/bin:/usr/bin:/bin", world.home.display()),
        )
        .output()
        .unwrap();
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// What a folder is called is never a command to a shell.
#[test]
fn bash_takes_the_names_as_they_are() {
    let world = world();
    let script = r#"
COMP_WORDS=(envai use '') COMP_CWORD=2; _envai; printf '[%s]' "${COMPREPLY[@]}"
COMP_WORDS=(envai group '') COMP_CWORD=2; _envai; printf '[%s]' "${COMPREPLY[@]}"
COMP_WORDS=(envai use hand x) COMP_CWORD=2; _envai; printf '[%s]' "${COMPREPLY[@]}"
COMP_WORDS=(envai use hand '') COMP_CWORD=3; _envai; echo "${#COMPREPLY[@]}"
complete -p envai"#;
    let said = shell(&world, "/bin/bash", "bash", script);
    let expected = "[main][touch-ran-][hand][$(touch ran)][back][hand]0\ncomplete -o bashdefault -o default -F _envai envai\n";
    assert_eq!(said, expected);
    assert!(!world.root().join("ran").exists());
}

#[test]
fn zsh_takes_the_names_as_they_are() {
    let world = world();
    if !Path::new("/bin/zsh").exists() {
        return;
    }
    let script = r#"
_envai_ask use ''; printf '[%s]' $names
_envai_ask group ''; printf '[%s]' $names
_envai_ask use hand ''; echo $kind $#names
compctl -L | grep envai
compdef() { echo compdef $* }
eval "$(envai shell zsh)""#;
    let said = shell(&world, "/bin/zsh", "zsh", script);
    let expected = "[main][touch-ran-][hand][$(touch ran)][back]:dirs 0\ncompctl -K _envai_older + -f envai\ncompdef _envai envai\n";
    assert_eq!(said, expected);
    assert!(!world.root().join("ran").exists());
}

/// What zsh says to `script`, where there is one.
fn zsh(world: &World, script: &str) -> Option<String> {
    let there = Path::new("/bin/zsh").exists();
    there.then(|| shell(world, "/bin/zsh", "zsh", script))
}

/// The list as zsh is given it: whole names in envai's order, each on a line
/// of its own that fits.
#[test]
fn zsh_lists_whole_names_in_lines_that_fit() {
    let script = r#"
compadd() { print -r -- "$*"; print -rl -- $shown }
_files() { echo files $* }
list() { words=(envai "$@") CURRENT=$(( $# + 1 )) PREFIX=$argv[-1]; _envai }
COLUMNS=60
list scan --judge
COLUMNS=0
list room s
list copy diff --only ''
list use hand ''"#;
    let Some(said) = zsh(&world(), script) else {
        return;
    };
    let lines: Vec<&str> = said.lines().collect();
    assert_eq!(lines[0], "-l -V envai -d shown -a names");
    assert!(
        lines[1].starts_with("--judge          Ask a small"),
        "{said}"
    );
    assert!(lines[2].starts_with("--judge-preview  Show what"), "{said}");
    for line in &lines[1..3] {
        assert!(line.len() == 59 && line.ends_with("..."), "{line:?}");
    }
    assert!(lines[4].starts_with("start  Start each remaining"));
    assert!(
        lines[4].ends_with("until it closes"),
        "no width, nothing cut"
    );
    assert_eq!(lines[5], "show   Show what was said in a room");
    assert_eq!(lines[7..], ["files", "files -/"]);
}

/// The hint only ever adds to what was typed, and is not run by being shown.
#[test]
fn zsh_hints_the_rest_of_one_call_of_envai() {
    let world = world();
    let hints = [
        ("envai ro", "envai room"),
        ("envai ", "envai list"),
        ("envai room sh", "envai room show"),
        ("envai room show ", "envai room show talk"),
        ("envai room show p", "envai room show plan"),
        ("envai  use  ha", "envai  use  hand"),
        ("envai group ", "envai group '$(touch ran)'"),
        ("envai group '$(to", ""),
        ("envai group \\$", ""),
        ("envai use \"ha", ""),
        ("envai group 'x ", ""),
        ("envai scan --profile x ", "envai scan --profile x claude"),
        ("envai scan --profile x\\ ", ""),
        ("envai use hand ", ""),
        ("envai nope", ""),
        ("envai", ""),
        ("envaix ro", ""),
        ("git ro", ""),
        ("envai scan --judge-p", "envai scan --judge-preview"),
        ("envai scan; --judge-p", ""),
        ("envai scan && --judge-p", ""),
        ("envai scan || --judge-p", ""),
        ("envai scan | --judge-p", ""),
        ("envai scan & --judge-p", ""),
        ("envai scan > --judge-p", ""),
        ("envai scan\n--judge-p", ""),
    ];
    let quoted = |line: &str| line.replace('\'', r"'\''");
    let asked = hints.map(|(line, _)| {
        format!(
            "suggestion=old; _zsh_autosuggest_strategy_envai '{}'; print -r -- \"[$suggestion]\"",
            quoted(line)
        )
    });
    let Some(said) = zsh(&world, &asked.join("\n")) else {
        return;
    };
    let said: Vec<&str> = said.lines().collect();
    assert_eq!(said.len(), hints.len());
    for ((line, hint), said) in hints.iter().zip(said) {
        assert_eq!(said, format!("[{hint}]"), "{line:?}");
    }
    assert!(!world.root().join("ran").exists());
}

/// Added after what the person chose, once, and only to a plugin that is there.
#[test]
fn zsh_adds_the_hint_to_the_plugin_that_shows_it() {
    let script = r#"
echo "[$ZSH_AUTOSUGGEST_STRATEGY]"
_zsh_autosuggest_start() { }
ZSH_AUTOSUGGEST_STRATEGY=(history completion)
eval "$(envai shell zsh)"
eval "$(envai shell zsh)"
echo "[$ZSH_AUTOSUGGEST_STRATEGY]""#;
    if let Some(said) = zsh(&world(), script) {
        assert_eq!(said, "[]\n[history completion envai]\n");
    }
}

#[test]
fn fish_takes_the_names_as_they_are() {
    let world = world();
    if !Path::new("/usr/bin/fish").exists() {
        return;
    }
    let script = "complete -C 'envai use ha'\ncomplete -C 'envai upg'";
    let said = shell(&world, "/usr/bin/fish", "fish", script);
    assert_eq!(
        said,
        "hand\t~/.claude-hand\nupgrade\tBring the newest envai itself\n"
    );
}

#[test]
fn each_shell_gets_its_own() {
    assert!(Shell::Zsh.tab().contains("compdef _envai envai"));
    assert!(Shell::Bash.tab().contains("complete -o bashdefault"));
    assert!(Shell::Fish.tab().contains("complete -c envai -f"));
}
