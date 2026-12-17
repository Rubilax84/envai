//! What others wrote, and must not act: a repository, a name, a terminal.

mod support;

use std::fs;
use std::path::Path;
use std::process::Command;

use envai::core::account;
use envai::core::claude::identity;
use envai::core::fsutil::{pasteable, tilde};
use envai::core::git::tracks;
use envai::core::identity::{Login, Logins};
use envai::core::shell::Shell;
use envai::core::text::{printable, printable_lines};
use support::*;

fn repository(world: &World, name: &str) -> std::path::PathBuf {
    let root = world.home.join(name);
    fs::create_dir_all(&root).unwrap();
    git(&root, &["init", "-q"]);
    root
}

fn asked(root: &Path, more: &[(&str, &str)]) -> bool {
    let mut vars = vec![("PATH", "/usr/bin:/bin")];
    vars.extend(more);
    tracks(root, ".envai", env(&vars)).unwrap()
}

#[test]
fn a_commit_is_seen_however_its_name_is_written() {
    let world = World::new();
    for (n, name) in [".envai", ".ENVAI", ".EnvAI"].iter().enumerate() {
        let root = repository(&world, &format!("r{n}"));
        assert!(!asked(&root, &[]), "nothing is committed yet");
        fs::create_dir_all(root.join(name)).unwrap();
        fs::write(root.join(name).join("x"), "x").unwrap();
        assert!(!asked(&root, &[]), "only a commit can come with a pull");
        git(&root, &["add", "-f", name]);
        assert!(asked(&root, &[]), "{name}");
    }
    let other = repository(&world, "other");
    fs::write(other.join(".envair"), "x").unwrap();
    git(&other, &["add", "."]);
    assert!(!asked(&other, &[]), "another name");
    assert!(!asked(&world.root(), &[]), "no repository");
    assert!(
        tracks(&other, ".envai", env(&[("PATH", "/nowhere")])).is_err(),
        "no git in a repository is not a no"
    );
}

#[test]
fn the_terminal_cannot_turn_the_question_away() {
    let world = World::new();
    let root = repository(&world, "r");
    fs::create_dir_all(root.join(".envai")).unwrap();
    fs::write(root.join(".envai/x"), "x").unwrap();
    git(&root, &["add", "-f", ".envai"]);
    for (name, value) in [
        ("GIT_DIR", "/nowhere"),
        ("GIT_INDEX_FILE", "/nowhere"),
        ("GIT_LITERAL_PATHSPECS", "1"),
    ] {
        assert!(asked(&root, &[(name, value)]), "{name}");
    }
}

#[test]
fn the_repositorys_own_programs_do_not_run() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let root = repository(&world, "r");
    let program = world.write(
        "program",
        &format!("#!/bin/sh\ntouch {}/ran\n", world.home.display()),
    );
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    git(
        &root,
        &["config", "core.fsmonitor", program.to_str().unwrap()],
    );
    asked(&root, &[]);
    assert!(!world.home.join("ran").exists());
}

const CODES: &str = "a\u{1b}]52;c;eA==\u{7}\u{1b}[2J\r\n\u{9b}2J\u{202e}b";

#[test]
fn no_code_reaches_the_terminal() {
    let clean = printable(CODES);
    assert!(clean.starts_with('a') && clean.ends_with('b'), "{clean}");
    assert!(
        !clean.contains(|c: char| c.is_control() || c == '\u{202e}'),
        "{clean:?}"
    );
    assert_eq!(printable("Ångström 東京 é 👩‍💻"), "Ångström 東京 é 👩‍💻");
    for c in [
        '\u{200e}', '\u{200f}', '\u{202a}', '\u{2066}', '\u{2069}', '\u{7f}',
    ] {
        assert_eq!(printable(&c.to_string()), "\u{fffd}", "{c:?}");
    }
    assert_eq!(printable_lines("one\n\ttwo\n"), "one\n\u{fffd}two\n");
}

#[test]
fn neither_an_error_nor_its_cause_carries_codes() {
    let error = anyhow::anyhow!("cause {CODES}").context(format!("error\n{CODES}"));
    let said = envai::ui::theme::said(&error);
    let clean = [
        format!("error\n{}", printable_lines(CODES)),
        format!("cause {}", printable_lines(CODES)),
    ];
    assert_eq!(said, clean);
    assert!(!said.concat().contains(['\u{1b}', '\u{202e}', '\r']));
}

struct Nobody;

impl Logins for Nobody {
    fn find(&self, _: &str, _: Option<&str>) -> Login {
        Login::Absent
    }
}

#[test]
fn names_from_files_are_cleaned_where_they_are_read() {
    let world = World::new();
    let account = serde_json::json!({"oauthAccount": {
        "emailAddress": CODES, "organizationName": CODES, "organizationType": "claude_team",
    }});
    world.write(".claude-x/.claude.json", &account.to_string());
    let who = identity(&world.home.join(".claude-x"), &world.home, &Nobody);
    assert_eq!(who.email, Some(printable(CODES)));
    assert_eq!(who.company, Some(printable(CODES)));

    let answer = serde_json::json!({
        "loggedIn": true, "email": CODES, "orgName": CODES, "subscriptionType": CODES,
        "authMethod": CODES,
    });
    let account = account::parse(answer.to_string().as_bytes()).unwrap();
    for text in [
        account.email,
        account.org_name,
        account.subscription_type,
        account.auth_method,
    ] {
        assert_eq!(text, Some(printable(CODES)));
    }

    for folder in [world.home.join(CODES), Path::new("/x").join(CODES)] {
        for text in [tilde(&folder, &world.home), pasteable(&folder, &world.home)] {
            assert!(
                text.contains('a') && !text.contains(char::is_control),
                "{text:?}"
            );
        }
    }
}

/// `claude` in a terminal where `envai which` ends with `status`.
fn typed(shell: Shell, program: &str, status: &str) -> (bool, String) {
    typed_with(shell, program, status, false)
}

/// The same, where `envai scan --guard` finds a danger or does not.
fn typed_with(shell: Shell, program: &str, status: &str, danger: bool) -> (bool, String) {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let bin = world.home.join("bin");
    if danger {
        world.write("danger", "");
    }
    let scan = r#"case "$*" in "scan --guard --"*) [ -f "$HOME/danger" ] && { echo stopped >&2; exit 1; }; exit 0 ;; esac"#;
    for (name, text) in [
        ("claude", "echo usual".to_owned()),
        (
            "envai",
            format!("[ $1 = which ] && {{ {status}; }}\n{scan}\necho own"),
        ),
    ] {
        let file = world.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{text}\n"));
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let script = world.write("script", &format!("{}\nclaude", shell.hook()));
    let output = Command::new(program)
        .arg(script)
        .env_clear()
        .env("HOME", &world.home)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .output()
        .unwrap();
    let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
    (output.status.success(), said)
}

#[test]
fn only_a_no_starts_the_usual_claude() {
    let shells = [
        (Shell::Bash, "/bin/bash"),
        (Shell::Zsh, "/bin/zsh"),
        (Shell::Fish, "/usr/bin/fish"),
    ];
    for (shell, program) in shells {
        if shell != Shell::Bash && !Path::new(program).exists() {
            continue;
        }
        let of = |status| typed(shell, program, status);
        assert_eq!(of("exit 0"), (true, "own\n".into()));
        assert_eq!(of("exit 1"), (true, "usual\n".into()));
        assert_eq!(of("exit 127"), (true, "usual\n".into()), "envai is gone");
        let guarded = |status| typed_with(shell, program, status, true);
        assert_eq!(
            guarded("exit 1"),
            (false, "stopped\n".into()),
            "a danger keeps the usual Claude from starting"
        );
        assert_eq!(guarded("exit 127"), (true, "usual\n".into()));
        let (_, said) = of("exit 2");
        assert!(!said.contains("usual") && !said.contains("own"), "{said}");
        assert!(!said.contains("no Claude"), "envai itself says why: {said}");
        for crash in ["kill -9 $$", "exit 101", "exit 126"] {
            let (went, said) = of(crash);
            assert!(
                !went && said.contains("no Claude was started"),
                "{crash}: {said}"
            );
            assert!(
                !said.contains("usual") && !said.contains("own\n"),
                "{crash}: {said}"
            );
        }
    }
}

#[test]
fn where_no_profile_is_used_envai_scans_before_the_agent_starts() {
    for shell in [Shell::Zsh, Shell::Bash] {
        let hook = shell.hook();
        assert!(
            hook.contains("    1) command envai scan --guard -- \"$@\" && command claude \"$@\" ;;\n    127) command claude \"$@\" ;;"),
            "{hook}"
        );
        assert!(
            hook.contains(
                "1) command envai scan codex --guard -- \"$@\" && command codex \"$@\" ;;"
            )
        );
        assert!(
            hook.contains("1) command envai scan agy --guard -- \"$@\" && command agy \"$@\" ;;")
        );
    }
    let fish = Shell::Fish.hook();
    assert!(fish.contains("command envai scan codex --guard -- $argv; and command codex $argv"));
}

#[test]
fn fish_tells_a_no_from_a_crash_too() {
    let hook = Shell::Fish.hook();
    assert!(
        hook.contains(
            "case 1\n      command envai scan --guard -- $argv; and command claude $argv\n    case 127\n      command claude $argv"
        ),
        "{hook}"
    );
    let other = hook.split("case '*'").nth(1).unwrap();
    assert!(!other.contains("command claude") && other.contains("return $answer"));
}

/// What is single-quoted reaches the shell as it was, quotes and all.
#[test]
fn single_quoted_text_is_read_back_unchanged() {
    use envai::core::text::single_quoted;
    for text in ["plain", "it's", "''", "a b $(x) `y` \\ \"z\"", ""] {
        let echoed = Command::new("/bin/sh")
            .arg("-c")
            .arg(format!("printf %s {}", single_quoted(text)))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8(echoed.stdout).unwrap(), text, "{text}");
    }
}
