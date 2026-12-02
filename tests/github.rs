mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use envai::core::github::{self, Login};
use envai::core::nest::Nest;
use support::*;

const HOSTS: &str = "github.com:\n    users:\n        octo:\n            oauth_token: gho_x\n    git_protocol: https\n    oauth_token: gho_x\n    user: octo\n";

fn signed_in(nest: &Nest, hosts: &str) -> Login {
    fs::create_dir_all(github::dir(nest)).unwrap();
    fs::write(github::dir(nest).join("hosts.yml"), hosts).unwrap();
    Login::of(nest).unwrap()
}

fn pairs(login: &Login, count: Option<&str>) -> Vec<(String, String)> {
    let text = |value: std::ffi::OsString| value.to_string_lossy().into_owned();
    login
        .env(count)
        .into_iter()
        .map(|(name, value)| (text(name), text(value)))
        .collect()
}

#[test]
fn the_login_lives_beside_the_profile() {
    let world = World::new();
    let own = world.nest();
    assert_eq!(github::dir(&own), own.dir().join("gh"));
    let home = world.paths.profiles_dir().join("work/home");
    let shared = Nest::on_profile(&world.root(), &home, &world.paths);
    assert_eq!(
        github::dir(&shared),
        world.paths.profiles_dir().join("work/gh")
    );
}

#[test]
fn a_login_is_there_once_gh_wrote_it_down() {
    let world = World::new();
    let nest = world.nest();
    assert!(Login::of(&nest).is_none());
    fs::create_dir_all(github::dir(&nest)).unwrap();
    assert!(
        Login::of(&nest).is_none(),
        "an empty folder of a login that failed"
    );
    let login = signed_in(&nest, HOSTS);
    assert_eq!(login.dir(), github::dir(&nest));
    assert_eq!(login.user().as_deref(), Some("octo"));
}

#[test]
fn the_user_is_read_as_it_can_be_shown() {
    let world = World::new();
    let nest = world.nest();
    let login = signed_in(&nest, "github.com:\n    user: oc\u{1b}[2Jto\n");
    assert_eq!(login.user().as_deref(), Some("oc\u{fffd}[2Jto"));
    for hosts in ["github.com:\n    git_protocol: https\n", "    user:   \n"] {
        assert_eq!(signed_in(&nest, hosts).user(), None, "{hosts:?}");
    }
}

#[test]
fn claude_gets_the_login_and_git_pushes_with_it() {
    let world = World::new();
    let nest = world.nest();
    let login = signed_in(&nest, HOSTS);
    let dir = github::dir(&nest).display().to_string();
    let helper = "credential.https://github.com.helper";
    let rewrite = "url.https://github.com/.insteadOf";
    let wanted = |first: usize| {
        let mut wanted = vec![("GH_CONFIG_DIR".to_string(), dir.clone())];
        let settings = [
            (helper, ""),
            (helper, "!gh auth git-credential"),
            (rewrite, "git@github.com:"),
            (rewrite, "ssh://git@github.com/"),
        ];
        for (at, (key, value)) in settings.iter().enumerate() {
            wanted.push((format!("GIT_CONFIG_KEY_{}", first + at), key.to_string()));
            wanted.push((
                format!("GIT_CONFIG_VALUE_{}", first + at),
                value.to_string(),
            ));
        }
        wanted.push(("GIT_CONFIG_COUNT".into(), (first + 4).to_string()));
        wanted
    };
    assert_eq!(pairs(&login, None), wanted(0));
    assert_eq!(pairs(&login, Some("2")), wanted(2), "after the shell's own");
    assert_eq!(pairs(&login, Some("two")), wanted(0));
}

#[test]
fn another_login_of_the_shell_is_held_back() {
    for name in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GH_ENTERPRISE_TOKEN",
        "GITHUB_ENTERPRISE_TOKEN",
        "GH_CONFIG_DIR",
    ] {
        assert!(Login::hides(name), "{name}");
    }
    for name in ["PATH", "GH_PAGER", "GIT_CONFIG_COUNT", "gh_token"] {
        assert!(!Login::hides(name), "{name}");
    }
}

#[test]
fn forgetting_takes_the_login_off_this_mac() {
    let world = World::new();
    let nest = world.nest();
    assert!(!github::forget(&nest).unwrap(), "nothing to forget");
    signed_in(&nest, HOSTS);
    assert!(github::forget(&nest).unwrap());
    assert!(!github::dir(&nest).exists() && Login::of(&nest).is_none());
    signed_in(&nest, HOSTS);
    let shut = |mode| fs::set_permissions(github::dir(&nest), fs::Permissions::from_mode(mode));
    shut(0o500).unwrap();
    let refused = github::forget(&nest);
    shut(0o700).unwrap();
    assert!(refused.is_err());
    assert!(Login::of(&nest).is_some(), "kept when it cannot be removed");
}

#[test]
fn a_list_of_sites_says_what_github_needs() {
    let sites = |list: &[&str]| list.iter().map(|site| site.to_string()).collect::<Vec<_>>();
    let both = ["github.com", "api.github.com"];
    assert_eq!(github::unreachable(&sites(&[])), both);
    assert_eq!(github::unreachable(&sites(&["*.npmjs.org"])), both);
    assert_eq!(
        github::unreachable(&sites(&["github.com", "api.github.com"])),
        Vec::<&str>::new()
    );
    assert_eq!(
        github::unreachable(&sites(&["*.github.com"])),
        ["github.com"]
    );
    assert_eq!(
        github::unreachable(&sites(&["github.com", "*.github.com"])),
        Vec::<&str>::new()
    );
    assert_eq!(
        github::unreachable(&sites(&["notgithub.com", "*.api.github.com"])),
        both
    );
}
