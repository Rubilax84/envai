//! Which GitHub account gh uses with a folder of logins, as doctor tells it.
mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use envai::core::doctor::Verdict;
use envai::core::gh_account::{Account, ask, default_dir, finding, holds_login, login_command};
use support::*;

const WAIT: Duration = Duration::from_secs(5);

/// A gh that answers `api user` with the login written in the folder, and
/// tells when it was handed a token or asked anything else.
const FAKE_GH: &str = r#"#!/bin/sh
[ -n "$GH_TOKEN$GITHUB_TOKEN" ] && { echo token-leaked; exit 0; }
[ "$*" = "api user --jq .login" ] || { echo "asked: $*"; exit 2; }
cat "$GH_CONFIG_DIR/answer" 2>/dev/null || exit 1
"#;

fn gh(world: &World, text: &str) -> PathBuf {
    let file = world.write("brew/gh", text);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

fn signed_in(world: &World, answer: Option<&str>) -> PathBuf {
    let dir = world.home.join(".config/gh-work");
    world.write(".config/gh-work/hosts.yml", "github.com:\n    user: x\n");
    if let Some(answer) = answer {
        world.write(".config/gh-work/answer", answer);
    }
    dir
}

#[test]
fn gh_finds_its_folder_where_xdg_says_or_in_the_home() {
    let home = Path::new("/Users/me");
    assert_eq!(default_dir(home, None), home.join(".config/gh"));
    assert_eq!(default_dir(home, Some("/xdg".into())), Path::new("/xdg/gh"));
    assert_eq!(
        default_dir(home, Some("relative".into())),
        home.join(".config/gh"),
        "gh takes a full path alone"
    );
}

#[test]
fn a_folder_with_no_login_is_told_without_asking() {
    let world = World::new();
    let dir = world.home.join(".config/gh-work");
    let never = gh(&world, "#!/bin/sh\necho asked\n");
    assert!(!holds_login(&dir));
    assert_eq!(ask(Some(&never), &dir, WAIT), Account::NoLogin);
    fs::create_dir_all(&dir).unwrap();
    assert_eq!(
        ask(Some(&never), &dir, WAIT),
        Account::NoLogin,
        "an empty folder"
    );
}

#[test]
fn gh_names_the_account() {
    let world = World::new();
    let dir = signed_in(&world, Some("AndriiDriahlin\n"));
    let account = ask(Some(&gh(&world, FAKE_GH)), &dir, WAIT);
    assert_eq!(account, Account::Login("AndriiDriahlin".into()));
}

#[test]
fn an_account_is_shown_as_it_can_be_printed() {
    let world = World::new();
    let dir = signed_in(&world, Some("oc\u{1b}[2Jto\n"));
    let account = ask(Some(&gh(&world, FAKE_GH)), &dir, WAIT);
    assert_eq!(account, Account::Login("oc\u{fffd}[2Jto".into()));
}

#[test]
fn no_gh_is_told_apart_from_no_answer() {
    let world = World::new();
    let dir = signed_in(&world, None);
    assert_eq!(ask(None, &dir, WAIT), Account::NoGh);
    let gone = world.home.join("brew/none");
    assert_eq!(ask(Some(&gone), &dir, WAIT), Account::NoGh);
    let program = gh(&world, FAKE_GH);
    assert_eq!(
        ask(Some(&program), &dir, WAIT),
        Account::NoAnswer,
        "gh failed"
    );
    world.write(".config/gh-work/answer", "  \n");
    assert_eq!(
        ask(Some(&program), &dir, WAIT),
        Account::NoAnswer,
        "said nothing"
    );
}

#[test]
fn gh_is_not_waited_on_past_the_time() {
    let world = World::new();
    let dir = signed_in(&world, None);
    let slow = gh(&world, "#!/bin/sh\nsleep 5\necho late\n");
    let started = std::time::Instant::now();
    let account = ask(Some(&slow), &dir, Duration::from_millis(300));
    assert_eq!(account, Account::NoAnswer);
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn the_line_names_the_account_or_says_how_to_sign_in() {
    let home = Path::new("/Users/me");
    let work = home.join(".config/gh-work");
    let own = home.join(".config/gh");
    let line = |account: &Account, dir: &Path, is_own: bool| {
        let found = finding(account, dir, is_own, home);
        (found.verdict, found.detail)
    };
    let login = Account::Login("octo".into());
    assert_eq!(
        line(&login, &work, false),
        (Verdict::Good, "octo, ~/.config/gh-work".into())
    );
    assert_eq!(
        line(&login, &own, true),
        (Verdict::Good, "octo, gh's own login".into())
    );
    assert_eq!(
        line(&Account::NoLogin, &work, false),
        (
            Verdict::Attention,
            "none in ~/.config/gh-work; sign in: GH_CONFIG_DIR=~/.config/gh-work gh auth login"
                .into()
        )
    );
    assert_eq!(
        line(&Account::NoLogin, &own, true),
        (
            Verdict::Attention,
            "none in ~/.config/gh; sign in: gh auth login".into()
        )
    );
    assert_eq!(line(&Account::NoGh, &own, true).0, Verdict::Attention);
    let (verdict, detail) = line(&Account::NoAnswer, &work, false);
    assert_eq!(verdict, Verdict::Attention);
    assert_eq!(
        detail,
        "gh did not tell within 5s; check: GH_CONFIG_DIR=~/.config/gh-work gh auth status"
    );
    assert!(
        line(&Account::NoAnswer, &own, true)
            .1
            .ends_with("check: gh auth status")
    );
    assert_eq!(
        login_command(&home.join("my gh"), home),
        "GH_CONFIG_DIR='/Users/me/my gh' gh auth login"
    );
}
