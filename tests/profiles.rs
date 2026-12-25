//! Which profiles there are, what they are called and what starts where.
mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use envai::core::agent::AgentKind;
use envai::core::claude::{account_file, account_key, identity};
use envai::core::direnv::{self, allowance};
use envai::core::identity::{Identity, Keychain, Login, Logins};
use envai::core::nest::Nest;
use envai::core::profile::{Kind, Link, Profile, Profiles};
use envai::core::registry::{Place, Record, Registry, Why};
use sha2::{Digest, Sha256};
use support::*;

#[derive(Default)]
struct FakeLogins {
    held: Vec<String>,
    shut: bool,
    asked: Mutex<Vec<String>>,
}

impl Logins for FakeLogins {
    fn find(&self, service: &str, account: Option<&str>) -> Login {
        let name = match account {
            Some(account) => format!("{service}/{account}"),
            None => service.to_string(),
        };
        let found = self.held.contains(&name);
        self.asked.lock().unwrap().push(name);
        match found {
            true => Login::Held,
            false if self.shut => Login::Unseen,
            false => Login::Absent,
        }
    }
}

fn account(kind: &str, tier: &str) -> String {
    format!(
        r#"{{"other":1,"oauthAccount":{{"emailAddress":"a@b.c","organizationName":"Acme","organizationType":"{kind}","organizationRateLimitTier":"{tier}","new":[]}}}}"#
    )
}

fn who(world: &World, dir: &str, held: &[&str]) -> Identity {
    let logins = FakeLogins {
        held: held.iter().map(|name| name.to_string()).collect(),
        ..Default::default()
    };
    identity(&world.home.join(dir), &world.home, &logins)
}

fn envrc(world: &World, folder: &str, text: &str) {
    let file = world.write(&format!("{folder}/.envrc"), text);
    let list = format!(
        ".local/share/direnv/allow/{}",
        allowance(&file, text.as_bytes())
    );
    world.write(&list, file.to_str().unwrap());
}

fn names(registry: &Registry, world: &World) -> Vec<(String, Kind)> {
    let list = Profiles::names(registry, &world.paths).list;
    list.into_iter().map(|p| (p.name, p.kind)).collect()
}

fn named<'a>(profiles: &'a Profiles, name: &str) -> &'a Profile {
    profiles.named(name).unwrap()
}

/// The usual profile keeps its account beside it and its login under a plain
/// name; every other one inside it and under a name made from its place.
#[test]
fn the_login_is_looked_for_where_claude_keeps_it() {
    let world = World::new();
    world.write(".claude.json", &account("claude_pro", ""));
    world.write(".claude-work/.claude.json", &account("claude_pro", ""));
    let dir = world.home.join(".claude-work");
    let hash = hex::encode(Sha256::digest(dir.as_os_str().as_encoded_bytes()));
    let own = format!("Claude Code-credentials-{}", &hash[..8]);
    let usual = "Claude Code-credentials";
    for (dir, held, signed_in) in [
        (".claude", usual, true),
        (".claude", own.as_str(), false),
        (".claude-work", own.as_str(), true),
        (".claude-work", usual, false),
    ] {
        assert_eq!(
            who(&world, dir, &[held]).signed_in(),
            signed_in,
            "{dir} {held}"
        );
    }
    world.write(".claude-work/.credentials.json", "{}");
    assert!(
        who(&world, ".claude-work", &[]).signed_in(),
        "kept in a file"
    );
    assert_eq!(account_file(&dir, &world.home), dir.join(".claude.json"));
}

#[test]
fn a_profile_without_an_account_is_not_even_asked_about() {
    let world = World::new();
    for text in ["", "{", "{}", r#"{"oauthAccount":null}"#] {
        world.write(".claude-x/.claude.json", text);
        let logins = FakeLogins::default();
        let found = identity(&world.home.join(".claude-x"), &world.home, &logins);
        assert_eq!(found, Identity::default(), "{text}");
        assert!(logins.asked.lock().unwrap().is_empty(), "{text}");
    }
    assert_eq!(who(&world, ".claude-none", &[]), Identity::default());
}

#[test]
fn the_plan_is_named_as_its_owner_knows_it() {
    let world = World::new();
    for (kind, tier, plan, company) in [
        ("claude_pro", "default_claude_ai", Some("Pro"), None),
        ("claude_max", "default_claude_max_5x", Some("Max 5x"), None),
        (
            "claude_max",
            "default_claude_max_20x",
            Some("Max 20x"),
            None,
        ),
        ("claude_max", "default_x", Some("Max"), None),
        ("claude_max", "default_raven", Some("Max"), None),
        (
            "claude_team",
            "default_claude_max_5x",
            Some("Team"),
            Some("Acme"),
        ),
        ("claude_enterprise", "", Some("Enterprise"), Some("Acme")),
        ("api", "", None, None),
    ] {
        world.write(".claude-x/.claude.json", &account(kind, tier));
        let found = who(&world, ".claude-x", &[]);
        assert_eq!(found.plan.as_deref(), plan, "{kind} {tier}");
        assert_eq!(found.company.as_deref(), company, "{kind}");
        assert_eq!(found.email.as_deref(), Some("a@b.c"));
    }
}

#[test]
fn an_envrc_is_read_and_never_run() {
    let world = World::new();
    let home = &world.home;
    let at = |dir: &str| home.join(dir);
    for (n, (text, profile)) in [
        (
            "export CLAUDE_CONFIG_DIR=\"$HOME/.claude-a\"",
            Some(at(".claude-a")),
        ),
        (
            "export CLAUDE_CONFIG_DIR=${HOME}/.claude-a/",
            Some(at(".claude-a")),
        ),
        ("CLAUDE_CONFIG_DIR=~/.claude-a", Some(at(".claude-a"))),
        (
            "  export   CLAUDE_CONFIG_DIR='/opt/claude'",
            Some("/opt/claude".into()),
        ),
        (
            "CLAUDE_CONFIG_DIR=/a\nexport CLAUDE_CONFIG_DIR=/b",
            Some("/b".into()),
        ),
        ("# export CLAUDE_CONFIG_DIR=/a", None),
        ("export CLAUDE_CONFIG_DIRECTORY=/a", None),
        ("export CLAUDE_CONFIG_DIR", None),
        ("export CLAUDE_CONFIG_DIR=relative/~/x", None),
        ("export CLAUDE_CONFIG_DIR=", None),
        ("CLAUDE_CONFIG_DIR=/a/~/x", Some("/a/~/x".into())),
        ("touch ran; export X=1", None),
    ]
    .into_iter()
    .enumerate()
    {
        let folder = format!("w{n}");
        envrc(&world, &folder, text);
        assert_eq!(
            direnv::folders(home).get(&at(&folder)),
            profile.as_ref(),
            "{text}"
        );
        assert!(!at(&folder).join("ran").exists());
    }
    world.write(".local/share/direnv/allow/gone", "/nowhere/.envrc");
    world.write(".local/share/direnv/allow/odd", "");
    assert_eq!(direnv::folders(home).len(), 6);
    // Changed since it was allowed: direnv would not load it.
    let changed = world.write("w0/.envrc", "export CLAUDE_CONFIG_DIR=~/.claude-x\n");
    assert_eq!(direnv::folders(home).get(&at("w0")), None);
    let named = allowance(&changed, &fs::read(&changed).unwrap());
    world.write(
        &format!(".local/share/direnv/allow/{named}"),
        changed.to_str().unwrap(),
    );
    assert_eq!(
        direnv::folders(home).get(&at("w0")),
        Some(&home.join(".claude-x")),
        "allowed again"
    );
    let elsewhere = world.write("w9/.envrc", "export CLAUDE_CONFIG_DIR=~/.claude-x\n");
    world.write(
        &format!(".local/share/direnv/allow/{named}"),
        elsewhere.to_str().unwrap(),
    );
    assert_eq!(
        direnv::folders(home).get(&at("w9")),
        None,
        "the allowance of another file"
    );
    for profile in direnv::folders(home).values() {
        assert!(
            !profile.to_str().unwrap().ends_with('/'),
            "the Keychain goes by its spelling"
        );
    }
    assert!(direnv::folders(Path::new("/nowhere")).is_empty());
}

#[test]
fn every_profile_on_the_mac_is_found() {
    let world = World::new();
    for dir in [".claude-work", ".claude-personal", "elsewhere/claude"] {
        world.write(&format!("{dir}/.claude.json"), "{}");
    }
    world.write(".claude-empty/x", "");
    world.write(".claude-/.claude.json", "{}");
    world.write(".claudette/.claude.json", "{}");
    envrc(&world, "w", "CLAUDE_CONFIG_DIR=~/elsewhere/claude");
    envrc(&world, "v", "CLAUDE_CONFIG_DIR=~/nothing/there");
    world.write(".claude/.claude.json", "{}");
    envrc(&world, "u", "CLAUDE_CONFIG_DIR=~/.claude");
    let mut registry = Registry::default();
    let made = world.paths.profiles_dir().join("client/home");
    registry.profiles.insert(made.clone(), Record::default());
    registry
        .profiles
        .insert(world.home.join(".claude-work"), Record::default());
    registry.nests.insert(world.root(), Record::default());
    assert_eq!(
        names(&registry, &world),
        [
            ("main".into(), Kind::Usual),
            ("personal".into(), Kind::Found),
            ("work".into(), Kind::Found),
            ("claude".into(), Kind::Found),
            ("client".into(), Kind::Made),
            ("app".into(), Kind::Own),
        ]
    );
    let profiles = Profiles::names(&registry, &world.paths);
    assert_eq!(profiles.at(&made).unwrap().name, "client");
    assert!(profiles.at(Path::new("/x")).is_none());
    assert_eq!(named(&profiles, "work").record, Some(Record::default()));
    assert_eq!(named(&profiles, "personal").record, None);
    assert_eq!(named(&profiles, "app").record, Some(Record::default()));
    assert_eq!(
        named(&profiles, "app").own_root(),
        Some(world.root().as_path())
    );
    assert_eq!(named(&profiles, "client").own_root(), None);
    let missing = profiles.named("x").err().unwrap().to_string();
    assert!(
        missing.contains("no profile 'x'") && missing.contains("main, personal"),
        "{missing}"
    );
}

#[test]
fn names_are_given_once_and_can_always_be_typed() {
    let world = World::new();
    let mut registry = Registry::default();
    for root in [
        "a/app",
        "b/app",
        "c/my app (2)",
        "d/---",
        "e/проект",
        "f/main",
    ] {
        registry
            .nests
            .insert(world.home.join(root), Record::default());
    }
    let long = world.home.join("g").join("x".repeat(40));
    registry.nests.insert(long, Record::default());
    let taken = world.home.join("b/app/.envai/home");
    registry.names.insert(taken, "app".into());
    let found: Vec<_> = names(&registry, &world)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let long = "x".repeat(24);
    let expected = [
        "main",
        "app-2",
        "app",
        "my-app--2-",
        "profile",
        "проект",
        "main-2",
        &long,
    ];
    assert_eq!(found, expected);
    let profiles = Profiles::names(&registry, &world.paths);
    for name in ["new", "a.b", "a-b_c", "9", "проект2", &"x".repeat(23)] {
        assert!(profiles.check_new_name(name).is_ok(), "{name}");
    }
    for name in [
        "",
        "app",
        "-a",
        ".a",
        "a b",
        "a/b",
        "..",
        "a\n",
        "a$",
        &"x".repeat(25),
    ] {
        assert!(profiles.check_new_name(name).is_err(), "{name:?}");
    }
}

#[test]
fn a_name_goes_with_the_place_and_not_with_the_folder_name() {
    let world = World::new();
    world.write(".claude-work/.claude.json", "{}");
    let mut registry = Registry::default();
    registry
        .names
        .insert(world.home.join(".claude-work"), "acme".into());
    registry
        .names
        .insert(world.home.join(".claude"), "mine".into());
    let found: Vec<_> = names(&registry, &world)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(found, ["mine", "acme"]);
}

/// What was said about a folder goes before its `.envrc`, and the list shows
/// the folder only where it really works.
#[test]
fn a_folder_is_listed_with_the_profile_that_starts_in_it() {
    let world = World::new();
    let dir = |name: &str| world.home.join(name);
    for name in [".claude-a", ".claude-b"] {
        world.write(&format!("{name}/.claude.json"), "{}");
    }
    for folder in ["free", "told", "own", "in/told/deep", "in/usual/deep"] {
        envrc(&world, folder, "CLAUDE_CONFIG_DIR=~/.claude-a");
    }
    let mut registry = Registry::default();
    registry.folders.insert(dir("told"), dir(".claude-b"));
    registry.folders.insert(dir("in/told"), dir(".claude-b"));
    registry.folders.insert(dir("in/usual"), dir(".claude"));
    for root in ["own", "both"] {
        registry.nests.insert(dir(root), Record::default());
    }
    registry.folders.insert(dir("both"), dir(".claude-b"));
    let profiles = Profiles::names(&registry, &world.paths);
    let folders = |name: &str| named(&profiles, name).folders.clone();
    assert_eq!(folders("a"), [(dir("free"), Link::Envrc),].into());
    assert_eq!(
        folders("b"),
        [
            (dir("told"), Link::Told),
            (dir("in/told"), Link::Told),
            (dir("both"), Link::Told)
        ]
        .into()
    );
    assert_eq!(folders("own"), [(dir("own"), Link::Own)].into());
    assert_eq!(folders("both"), [].into());
    assert_eq!(folders("main"), [(dir("in/usual"), Link::Told)].into());
    registry.default = Some(dir(".claude-b"));
    let profiles = Profiles::names(&registry, &world.paths);
    assert_eq!(
        named(&profiles, "a").folders.len(),
        1,
        "a default is weaker than an .envrc"
    );
}

#[test]
fn there_is_always_one_default() {
    let world = World::new();
    world.write(".claude-a/.claude.json", "{}");
    let chosen = |registry: &Registry| {
        let list = Profiles::names(registry, &world.paths).list;
        let chosen: Vec<_> = list
            .into_iter()
            .filter(|p| p.is_default)
            .map(|p| p.name)
            .collect();
        chosen
    };
    let mut registry = Registry::default();
    assert_eq!(chosen(&registry), ["main"]);
    registry.default = Some(world.home.join(".claude-a"));
    assert_eq!(chosen(&registry), ["a"]);
}

#[test]
fn the_accounts_are_read_for_all_at_once() {
    let world = World::new();
    world.write(".claude.json", &account("claude_pro", ""));
    world.write(".claude-a/.claude.json", &account("claude_team", ""));
    let logins = FakeLogins {
        held: vec!["Claude Code-credentials".into()],
        ..Default::default()
    };
    let profiles = Profiles::read(&Registry::default(), &world.paths, &logins);
    assert!(named(&profiles, "main").identity.signed_in());
    assert!(!named(&profiles, "a").identity.signed_in());
    assert_eq!(named(&profiles, "a").identity.plan.as_deref(), Some("Team"));
    assert_eq!(logins.asked.lock().unwrap().len(), 2);
}

fn place(registry: &Registry, world: &World, dir: &str) -> Option<Place> {
    registry.place(AgentKind::Claude, &world.home.join(dir), &world.paths)
}

#[test]
fn the_innermost_folder_that_was_told_decides() {
    let world = World::new();
    let dir = |name: &str| world.home.join(name);
    let at = |root: &str, profile: PathBuf, why| {
        Some(Place {
            agent: AgentKind::Claude,
            root: dir(root),
            profile,
            why,
        })
    };
    let (a, b) = (dir(".claude-a"), dir(".claude-b"));
    let mut registry = Registry::default();
    registry.folders.insert(dir("w"), a.clone());
    registry.folders.insert(dir("w/in"), b.clone());
    registry.folders.insert(dir("w/usual"), dir(".claude"));
    for root in ["w/own", "w/own2"] {
        registry.nests.insert(dir(root), Record::default());
    }
    registry.folders.insert(dir("w/own2"), b.clone());
    let own = dir("w/own/.envai/home");
    for (folder, expected) in [
        ("w", at("w", a.clone(), Why::Told)),
        ("w/x/y", at("w", a.clone(), Why::Told)),
        ("w/in/x", at("w/in", b.clone(), Why::Told)),
        ("w/own/x", at("w/own", own, Why::Own)),
        ("w/own2", at("w/own2", b.clone(), Why::Told)),
        ("w/usual/x", at("w/usual", dir(".claude"), Why::Told)),
        ("w2", None),
        ("", None),
    ] {
        assert_eq!(place(&registry, &world, folder), expected, "{folder}");
    }
    registry.default = Some(a.clone());
    assert_eq!(place(&registry, &world, "z"), at("z", a, Why::Default));
    let told = place(&registry, &world, "w/usual").unwrap();
    assert!(told.is_usual(&world.paths) && told.nest(&world.paths).is_none());
    registry.default = Some(dir(".claude"));
    assert_eq!(place(&registry, &world, "z"), None);
}

#[test]
fn a_place_starts_the_right_claude() {
    let world = World::new();
    let (root, home) = (world.root(), world.home.join(".claude-a"));
    let nest = |why| {
        Place {
            agent: AgentKind::Claude,
            root: root.clone(),
            profile: home.clone(),
            why,
        }
        .nest(&world.paths)
    };
    assert_eq!(nest(Why::Own), Some(Nest::at(&root)));
    let shared = Some(Nest::on_profile(&root, &home, &world.paths));
    assert_eq!(nest(Why::Told), shared);
    assert_eq!(nest(Why::Default), shared);
    let said = |why| {
        Place {
            agent: AgentKind::Claude,
            root: root.clone(),
            profile: home.clone(),
            why,
        }
        .is_said()
    };
    assert!(said(Why::Own) && said(Why::Told) && !said(Why::Default));
}

#[test]
fn each_kind_is_started_in_its_own_way() {
    let world = World::new();
    let root = world.home.join("x");
    let mut registry = Registry::default();
    world.write(".claude-a/.claude.json", "{}");
    registry.nests.insert(world.root(), Record::default());
    let profiles = Profiles::names(&registry, &world.paths);
    let nest = |name: &str| named(&profiles, name).nest(&root, &world.paths);
    assert_eq!(nest("main"), None);
    assert_eq!(nest("app"), Some(Nest::at(&world.root())));
    let a = world.home.join(".claude-a");
    assert_eq!(nest("a"), Some(Nest::on_profile(&root, &a, &world.paths)));
}

/// A shared profile keeps nothing in the folder, and what envai adds to one
/// made by hand stays out of it.
#[test]
fn a_shared_profile_leaves_the_folder_alone() {
    let world = World::new();
    let found = world.home.join(".claude-a");
    fs::create_dir_all(&found).unwrap();
    let nest = Nest::on_profile(&world.root(), &found, &world.paths);
    nest.create().unwrap();
    assert!(nest.is_shared() && !world.nest().is_shared());
    assert_eq!(nest.profile(), found);
    assert!(nest.dir().starts_with(world.paths.profiles_dir()));
    assert!(!nest.dir().starts_with(&found));
    assert_eq!(fs::read_dir(&found).unwrap().count(), 0);
    let other = Nest::on_profile(&world.root(), &world.home.join(".claude-b"), &world.paths);
    assert_ne!(nest.dir(), other.dir());
    let made = world.paths.profiles_dir().join("x/home");
    let nest = Nest::on_profile(&world.root(), &made, &world.paths);
    assert_eq!(nest.dir(), world.paths.profiles_dir().join("x"));
}

#[test]
fn a_shared_profile_may_be_a_symlink_and_a_folders_own_may_not() {
    let world = World::new();
    fs::create_dir_all(world.home.join("dotfiles/claude")).unwrap();
    let link = world.home.join(".claude-a");
    std::os::unix::fs::symlink(world.home.join("dotfiles/claude"), &link).unwrap();
    assert!(
        Nest::on_profile(&world.root(), &link, &world.paths)
            .create()
            .is_ok()
    );
    std::os::unix::fs::symlink("/tmp", world.root().join(".envai")).unwrap();
    assert!(Nest::at(&world.root()).create().is_err());
}

#[test]
fn a_commit_matters_only_to_a_folder_with_files_of_its_own() {
    let world = World::new();
    let nest = world.nest();
    git(nest.root(), &["init", "-q"]);
    git(nest.root(), &["add", "-f", ".envai/.gitignore"]);
    assert!(nest.refuse_if_tracked().is_err());
    let shared = Nest::on_profile(nest.root(), &world.home.join(".claude-a"), &world.paths);
    assert!(shared.refuse_if_tracked().is_ok());
}

#[test]
fn records_belong_to_the_folder_or_to_the_profile() {
    let world = World::new();
    let home = world.home.join(".claude-a");
    let (own, shared) = (
        world.nest(),
        Nest::on_profile(&world.root(), &home, &world.paths),
    );
    let mut registry = Registry::default();
    assert!(registry.record(&own).is_none() && registry.record(&shared).is_none());
    registry.nests.insert(world.root(), Record::default());
    assert!(registry.record(&own).is_some() && registry.record_mut(&shared).is_none());
    registry.profiles.insert(home, Record::default());
    registry.record_mut(&shared).unwrap().config.confine = true;
    assert!(registry.record(&shared).unwrap().config.confine);
    assert!(!registry.record_mut(&own).unwrap().config.confine);
}

#[test]
fn a_forgotten_profile_leaves_nothing_behind() {
    let world = World::new();
    let (a, b) = (world.home.join(".claude-a"), world.home.join(".claude-b"));
    let own = world.nest().profile();
    let fill = || {
        let mut registry = Registry::default();
        for home in [&a, &b, &own] {
            registry.profiles.insert(home.clone(), Record::default());
            registry.names.insert(home.clone(), "x".into());
            registry.folders.insert(home.join("folder"), home.clone());
        }
        registry.nests.insert(world.root(), Record::default());
        registry.default = Some(a.clone());
        registry
    };
    for gone in [&a, &b, &own] {
        let mut registry = fill();
        registry.forget(gone);
        assert_eq!(registry.profiles.len(), 2);
        assert!(!registry.profiles.contains_key(gone) && !registry.names.contains_key(gone));
        assert!(registry.folders.len() == 2 && registry.folders.values().all(|home| home != gone));
        assert_eq!(registry.nests.is_empty(), *gone == own);
        assert_eq!(registry.default.is_none(), *gone == a);
    }
}

#[test]
fn the_folders_below_count_however_they_were_told() {
    let world = World::new();
    let dir = |name: &str| world.home.join(name);
    let mut registry = Registry::default();
    for name in ["w/a", "w/b"] {
        fs::create_dir_all(dir(name)).unwrap();
        registry.folders.insert(dir(name), dir(".claude-a"));
    }
    registry.nests.insert(dir("w/b"), Record::default());
    assert_eq!(
        registry.below(AgentKind::Claude, &dir("w")),
        [dir("w/a"), dir("w/b")]
    );
}

/// A list written by an older version is read, and a shared profile's own
/// memory is never shut out.
#[test]
fn an_older_list_is_still_read() {
    let old: Registry = serde_json::from_str(r#"{"nests":{"/w":{}}}"#).unwrap();
    assert!(old.nests.len() == 1 && old.profiles.is_empty() && old.default.is_none());
}

/// A list of Claude's profiles alone is written as an older envai wrote it,
/// and an agent this envai does not know is refused, not taken for Claude.
#[test]
fn a_record_names_its_agent_only_when_it_is_not_claude() {
    let written = serde_json::to_value(Record::default()).unwrap();
    assert!(written.get("agent").is_none(), "{written}");
    let read = |json: &str| serde_json::from_str::<Record>(json);
    assert_eq!(read("{}").unwrap().agent, AgentKind::Claude);
    assert_eq!(
        read(r#"{"agent":"claude"}"#).unwrap().agent,
        AgentKind::Claude
    );
    assert!(read(r#"{"agent":"someone"}"#).is_err());
}

#[test]
fn a_profile_reads_its_own_memory_and_no_other() {
    let world = World::new();
    let excluded = |home: &str, confine: bool| {
        let nest = Nest::on_profile(&world.root(), &world.home.join(home), &world.paths);
        let config = envai::core::config::NestConfig {
            confine,
            ..Default::default()
        };
        let settings = envai::core::isolation::settings(&nest, &config, &world.paths);
        settings["claudeMdExcludes"].to_string()
    };
    let personal = format!("{}/.claude/**", world.home.display());
    assert!(excluded(".claude-a", false).contains(&personal));
    assert!(!excluded(".claude", false).contains(&personal));
    let between = format!("{}/work/.claude/**", world.home.display());
    assert!(excluded(".claude-a", false).contains(&between));
    assert!(!excluded("work/.claude", false).contains(&between));
}

/// Claude asks to trust the home folder at every start, so a profile that has
/// folders offers them there, and nowhere else.
#[test]
fn at_home_a_profile_offers_its_folders() {
    let world = World::new();
    let app = world.root();
    let api = world.home.join("work/api");
    let profile = world.home.join(".claude-a");
    let mut registry = Registry::default();
    world.write(".claude-a/.claude.json", "{}");
    let choices = |registry: &Registry, name: &str, cwd: &Path| {
        named(&Profiles::names(registry, &world.paths), name).choices(cwd, &world.home)
    };
    assert_eq!(choices(&registry, "a", &world.home), [world.home.as_path()]);
    for folder in [&app, &api, &world.home] {
        registry.folders.insert(folder.clone(), profile.clone());
    }
    fs::create_dir(&api).unwrap();
    assert_eq!(
        choices(&registry, "a", &world.home),
        [api.as_path(), &app, &world.home],
        "home is there once, and last"
    );
    fs::remove_dir(&api).unwrap();
    assert_eq!(
        choices(&registry, "a", &world.home),
        [app.as_path(), &world.home],
        "a folder that is gone is not offered"
    );
    let confine = |registry: &mut Registry, on| {
        let record = registry.profiles.entry(profile.clone()).or_default();
        record.config.confine = on;
    };
    confine(&mut registry, true);
    assert_eq!(
        choices(&registry, "a", &world.home),
        [app.as_path()],
        "home is no place for a confined one"
    );
    let told = std::mem::take(&mut registry.folders);
    assert_eq!(choices(&registry, "a", &world.home), [world.home.as_path()]);
    registry.folders = told;
    confine(&mut registry, false);
    assert_eq!(choices(&registry, "a", &world.home).len(), 2);
    let work = world.home.join("work");
    assert_eq!(choices(&registry, "a", &work), [work]);
    assert_eq!(
        choices(&registry, "main", &world.home),
        [world.home.as_path()]
    );
    fs::create_dir(&api).unwrap();
    registry.folders.remove(&api);
    registry.nests.insert(api.clone(), Record::default());
    assert_eq!(
        choices(&registry, "api", &world.home),
        [world.home.as_path()],
        "a folder's own profile has one place, which nest() knows"
    );
}

/// A Claude under `confine` may read neither the account, nor the file with
/// the login, nor the Keychain. That is no reason to say nobody is signed in.
#[test]
fn what_may_not_be_seen_is_not_called_absent() {
    let world = World::new();
    let file = world.write(".claude-a/.claude.json", &account("claude_pro", ""));
    let dir = world.home.join(".claude-a");
    let shut = |held: &[&str], shut: bool| {
        let logins = FakeLogins {
            held: held.iter().map(|name| name.to_string()).collect(),
            shut,
            ..Default::default()
        };
        identity(&dir, &world.home, &logins)
    };
    let hash = hex::encode(Sha256::digest(dir.as_os_str().as_encoded_bytes()));
    let own = format!("Claude Code-credentials-{}", &hash[..8]);
    assert_eq!(shut(&[], false).login, Login::Absent);
    let unseen = shut(&[], true);
    assert_eq!(unseen.login, Login::Unseen, "the Keychain is shut");
    assert!(!unseen.signed_in() && unseen.email.is_some());
    assert_eq!(shut(&[&own], true).login, Login::Held);
    let mode = |path: &Path, mode| {
        fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    };
    let kept = world.write(".claude-a/.credentials.json", "{}");
    assert_eq!(shut(&[], true).login, Login::Held, "in a file");
    fs::remove_file(&kept).unwrap();
    fs::create_dir(&kept).unwrap();
    assert_eq!(shut(&[], false).login, Login::Absent, "a folder is no file");
    let real = world.write("elsewhere/kept", "{}");
    fs::remove_dir(&kept).unwrap();
    symlink(&real, &kept).unwrap();
    mode(&world.home.join("elsewhere"), 0o000);
    assert_eq!(shut(&[], false).login, Login::Unseen, "the file is shut");
    assert_eq!(shut(&[], true).login, Login::Unseen, "both are");
    assert_eq!(shut(&[&own], false).login, Login::Held, "the other is not");
    mode(&world.home.join("elsewhere"), 0o700);
    mode(&file, 0o000);
    let nothing = shut(&[&own], false);
    assert_eq!((nothing.login, nothing.email), (Login::Unseen, None));
    mode(&file, 0o600);
}

#[test]
fn a_keychain_that_is_shut_is_not_an_empty_one() {
    let world = World::new();
    let nothing = "envai-no-such-login";
    let ask = || {
        let home = &world.home;
        Keychain { home }.find(nothing, Some("cli|0"))
    };
    assert_eq!(ask(), Login::Absent, "there is no Keychain at all");
    let file = world.write("Library/Keychains/login.keychain-db", "");
    assert_eq!(ask(), Login::Absent);
    let dir = file.parent().unwrap();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o000)).unwrap();
    assert_eq!(ask(), Login::Unseen);
    assert_eq!(Login::of_keychain(true, dir), Login::Held, "found is found");
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
}

/// direnv names an allowance by sha256 of the file's whole path, a newline
/// and what the file held (its `fileHash`), worked out here apart.
#[test]
fn an_allowance_is_named_as_direnv_names_it() {
    let named = allowance(
        Path::new("/w/app/.envrc"),
        b"export CLAUDE_CONFIG_DIR=~/.claude-a\n",
    );
    assert_eq!(
        named,
        "91c4607f7f0b872371641acc53d462a7938206550f273902d457c93a3fa36041"
    );
}

/// What a person calls a profile, by where it lives; nothing for a folder
/// that is no profile.
#[test]
fn a_profile_is_named_by_its_home_and_a_stranger_by_nothing() {
    let world = World::new();
    world.write(".claude-work/.claude.json", "{}");
    let profiles = Profiles::names(&Registry::default(), &world.paths);
    assert_eq!(profiles.name_at(&world.home.join(".claude-work")), "work");
    assert_eq!(profiles.name_at(&world.home.join("elsewhere")), "");
}

#[test]
fn an_account_is_its_email_in_its_organization_and_a_blank_one_is_unknown() {
    let world = World::new();
    let key = |dir: &str, json: &str| {
        world.write(&format!("{dir}/.claude.json"), json);
        account_key(&world.home.join(dir), &world.home)
    };
    let signed = |email: &str, organization: &str| {
        format!(
            r#"{{"oauthAccount":{{"emailAddress":"{email}","organizationUuid":"{organization}"}}}}"#
        )
    };
    assert_eq!(key(".claude-a", &signed("", "org-1")), None);
    assert_eq!(key(".claude-b", &signed(" ", "org-1")), None);
    assert_eq!(key(".claude-c", &signed("a@b.c", "")), None);
    assert_eq!(key(".claude-d", &signed("a@b.c", " ")), None);
    let no_organization = r#"{"oauthAccount":{"emailAddress":"a@b.c"}}"#;
    assert_eq!(key(".claude-e", no_organization), None);
    assert_eq!(key(".claude-f", r#"{"oauthAccount":{}}"#), None);
    let personal = key(".claude-g", &signed("a@b.c", "org-1"));
    assert!(personal.is_some());
    assert_eq!(key(".claude-h", &signed("A@B.c", "org-1")), personal);
    assert_ne!(key(".claude-i", &signed("a@b.c", "org-2")), personal);
    assert_ne!(key(".claude-j", &signed("x@b.c", "org-1")), personal);
}
