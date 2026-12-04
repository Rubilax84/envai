mod support;

use std::path::{Path, PathBuf};

use envai::core::config::NestConfig;
use envai::core::folders::{Folders, Right};
use envai::core::groups::{checked, checked_name, typed};
use envai::core::nest::Nest;
use envai::core::why::{Reason, explain};
use support::*;

fn of(read: &[&str], edit: &[&str]) -> Folders {
    let list = |dirs: &[&str]| dirs.iter().map(PathBuf::from).collect();
    Folders {
        read: list(read),
        edit: list(edit),
    }
}

/// `/own` to edit for every session, and two groups: in `back` are `/api`,
/// `/web`, and `/docs` to read, in `site` are `/web` and `/docs`.
fn config() -> NestConfig {
    let mut config = NestConfig::default();
    of(&["/notes"], &["/own"]).put_into(&mut config);
    let back = of(&["/docs", "/own"], &["/api", "/web"]);
    let site = of(&[], &["/docs", "/web"]);
    config.groups = [("back".into(), back), ("site".into(), site)].into();
    config
}

#[test]
fn a_group_counts_in_and_under_the_folders_it_may_change_and_nowhere_else() {
    let config = config();
    let counts = |dir: &str| -> Vec<_> {
        let groups = config.groups_of(Path::new(dir));
        groups.map(|(name, _)| name.to_owned()).collect()
    };
    assert_eq!(counts("/api"), ["back"]);
    assert_eq!(counts("/api/src/deep"), ["back"]);
    assert_eq!(counts("/web"), ["back", "site"]);
    assert_eq!(counts("/docs"), ["site"], "what is only read is no way in");
    for dir in ["/", "/apis", "/own", "/notes"] {
        assert_eq!(counts(dir), [""; 0], "{dir}");
    }
}

#[test]
fn a_session_has_what_is_its_own_and_what_its_groups_give() {
    let given = |dir: &str| Folders::of(&config().in_folder(Path::new(dir)));
    assert_eq!(given("/own"), of(&["/notes"], &["/own"]));
    let back = of(&["/docs", "/notes"], &["/api", "/own", "/web"]);
    assert_eq!(given("/api"), back, "to read is less than to edit");
    let both = of(&["/notes"], &["/api", "/docs", "/own", "/web"]);
    assert_eq!(given("/web/src"), both, "the wider of two groups");
    let rest = config().in_folder(Path::new("/api"));
    assert_eq!(rest.groups, config().groups);
}

#[test]
fn a_name_is_short_and_plain() {
    for name in [
        "a",
        "back-end",
        "v1.2",
        &"x".repeat(24),
        "работа",
        "работа-2",
        "ü1",
    ] {
        assert_eq!(checked_name(name).unwrap(), name);
    }
    for name in [
        "",
        "-a",
        "a b",
        "a/b",
        "a,b",
        &"x".repeat(25),
        "wоrk",
        "мой-work",
    ] {
        let said = checked_name(name).unwrap_err().to_string();
        assert!(said.contains(&format!("'{name}' is not one")), "{said}");
    }
}

#[test]
fn what_is_typed_is_folders_that_are_there() {
    let world = World::new();
    let strings = |list: &[&str]| list.iter().map(|one| one.to_string()).collect::<Vec<_>>();
    let typed = |edit: &[&str], read: &[&str]| typed(&strings(edit), &strings(read), &world.home);
    let folders = typed(&["~/work/app", "~/work"], &["~/work/app", "~"]).unwrap();
    assert_eq!(folders.given(&world.root()), Some(Right::Edit));
    assert_eq!(folders.given(&world.home.join("work")), Some(Right::Edit));
    assert_eq!(folders.given(&world.home), Some(Right::Read));
    assert!(typed(&["~/gone"], &[]).is_err() && typed(&[], &["~/gone"]).is_err());
    assert!(typed(&["~"], &[]).is_err(), "all of home is not to edit");
    assert!(typed(&["work"], &[]).is_err(), "there is none from here");
}

#[test]
fn a_group_no_session_could_be_in_is_none() {
    assert!(checked(of(&["/docs"], &[])).is_err());
    assert!(checked(of(&[], &["/api"])).is_ok());
}

/// A list without groups stays as an envai that knows none wrote it.
#[test]
fn groups_are_kept_and_not_mentioned_where_there_are_none() {
    let plain = serde_json::to_string(&NestConfig::default()).unwrap();
    assert!(!plain.contains("groups"), "{plain}");
    let kept = serde_json::to_string(&config()).unwrap();
    assert!(kept.contains(r#""back":{"read":["/docs","/own"],"edit":["/api","/web"]}"#));
    assert_eq!(serde_json::from_str::<NestConfig>(&kept).unwrap(), config());
    let stranger = kept.replace(r#""read":["/docs""#, r#""write":[],"read":["/docs""#);
    assert!(serde_json::from_str::<NestConfig>(&stranger).is_err());
}

#[test]
fn why_names_the_group_that_gives_a_folder() {
    let world = World::new();
    let home = world.paths.profiles_dir().join("work/home");
    let nest = Nest::on_profile(&world.root(), &home, &world.paths);
    let at = |dir: &str| world.home.join(dir);
    let mut config = NestConfig {
        confine: true,
        allow_read: vec![at("notes")],
        ..Default::default()
    };
    let back = Folders {
        read: vec![at("docs"), at("notes")],
        edit: vec![at("work/app"), at("api")],
    };
    config.groups.insert("back".into(), back);
    let ask = |path: &str, cwd: &str| {
        let answer = explain(&at(path), &nest, &config, &world.paths, &at(cwd));
        let [tools, commands] = [&answer.tools_change, &answer.commands_change];
        assert_eq!(tools.may, commands.may, "{path}");
        (
            answer.tools_read.may,
            tools.may,
            answer.tools_read.why,
            answer.tools_change.why,
        )
    };
    let group = |dir: &str| Reason::Group("back".into(), at(dir));
    let api = (true, true, group("api"), group("api"));
    assert_eq!(ask("api/src", "work/app"), api);
    assert_eq!(ask("api/src", "work/app/deep"), api);
    let docs = (true, false, group("docs"), group("docs"));
    assert_eq!(ask("docs/a", "work/app"), docs);
    let hooks = (true, false, group("api"), Reason::Started);
    assert_eq!(ask("api/.git/hooks", "work/app"), hooks);
    let own = || Reason::AllowRead(at("notes"));
    let notes = (true, false, own(), own());
    assert_eq!(ask("notes", "work/app"), notes, "its own goes first");
    let far = || Reason::NotAmongFolders;
    assert_eq!(ask("api/src", "work"), (false, false, far(), far()));
    assert_eq!(ask("api/src", "docs"), (false, false, far(), far()));
}
