mod support;

use std::path::PathBuf;

use envai::core::base::Memory;
use envai::core::config::NestConfig;
use envai::core::isolation::{memory_of, merge, settings};
use envai::core::nest::Nest;
use serde_json::{Value, json};
use support::*;

fn excludes(world: &World, config: &NestConfig) -> Vec<String> {
    let settings = settings(&world.nest(), config, &world.paths);
    serde_json::from_value(settings["claudeMdExcludes"].clone()).unwrap()
}

fn with_base(base: PathBuf) -> NestConfig {
    NestConfig {
        base: Some(base),
        ..Default::default()
    }
}

#[test]
fn every_parent_is_shut_out_and_the_folder_is_not() {
    let world = World::new();
    let globs = excludes(&world, &NestConfig::default());
    let home = world.home.display();
    for wanted in [
        format!("{home}/CLAUDE.md"),
        format!("{home}/CLAUDE.local.md"),
        format!("{home}/.claude/**"),
        format!("{home}/work/CLAUDE.md"),
        format!("{home}/work/.claude/**"),
        "/CLAUDE.md".into(),
        "/.claude/**".into(),
    ] {
        assert!(globs.contains(&wanted), "{wanted} in {globs:?}");
    }
    assert!(
        !globs
            .iter()
            .any(|glob| glob.starts_with(&format!("{home}/work/app")))
    );
}

#[test]
fn inherit_opens_the_parents_but_never_the_personal_profile() {
    let world = World::new();
    let config = NestConfig {
        inherit: true,
        ..Default::default()
    };
    assert_eq!(
        excludes(&world, &config),
        [format!("{}/.claude/**", world.home.display())]
    );
}

#[test]
fn a_folder_outside_home_still_shuts_the_personal_profile() {
    let world = World::new();
    let nest = Nest::at(&world.home.parent().unwrap().join("other/app"));
    let settings = settings(&nest, &NestConfig::default(), &world.paths);
    let personal = json!(format!("{}/.claude/**", world.home.display()));
    assert!(
        settings["claudeMdExcludes"]
            .as_array()
            .unwrap()
            .contains(&personal)
    );
}

#[test]
fn a_bracket_in_a_name_is_not_a_pattern() {
    let world = World::new();
    let nest = Nest::at(&world.home.join("[a] (b)/app"));
    let settings = settings(&nest, &NestConfig::default(), &world.paths);
    let wanted = json!(format!(
        "{}/\\[a\\] \\(b\\)/CLAUDE.md",
        world.home.display()
    ));
    assert!(
        settings["claudeMdExcludes"]
            .as_array()
            .unwrap()
            .contains(&wanted)
    );
}

#[test]
fn the_personal_profile_as_a_base_is_read_and_not_linked() {
    let world = World::new();
    let base = world.home.join(".claude");
    let config = with_base(base.clone());
    assert_eq!(
        memory_of(&base, &world.nest(), &config, &world.paths).unwrap(),
        Memory::AlreadyRead
    );
    let globs = excludes(&world, &config);
    assert!(!globs.contains(&format!("{}/**", base.display())));
    assert!(globs.contains(&format!("{}/work/.claude/**", world.home.display())));
}

#[test]
fn a_base_where_claude_could_not_read_it_is_refused() {
    let world = World::new();
    let nest = world.nest();
    let refused =
        |base: PathBuf| memory_of(&base, &nest, &NestConfig::default(), &world.paths).is_err();
    assert!(refused(world.home.join(".claude/shared")));
    assert!(refused(world.home.join("work/.claude/shared")));
    assert!(refused(nest.profile()));
    assert!(refused(world.home.join("other/.envai/home")));
    assert!(!refused(world.home.join("base")));
    assert!(!refused(world.home.join(".claude-work")));
}

#[test]
fn credentials_cannot_be_read_even_unconfined() {
    let world = World::new();
    let settings = settings(&world.nest(), &NestConfig::default(), &world.paths);
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    let profile = world.nest().profile();
    assert!(deny.contains(&json!(format!(
        "Read(/{}/.credentials.json)",
        profile.display()
    ))));
    assert!(deny.contains(&json!(format!("Read(/{}/.claude.json)", profile.display()))));
    assert_eq!(settings["sandbox"], Value::Null);
    assert_eq!(
        settings["permissions"]["blockReadsOutsideWorkingDirectories"],
        Value::Null
    );
}

#[test]
fn confinement_seals_every_way_out() {
    let world = World::new();
    let config = NestConfig {
        confine: true,
        allow_read: vec![world.home.join("docs")],
        ..with_base(world.home.join("base"))
    };
    let settings = settings(&world.nest(), &config, &world.paths);
    let permissions = &settings["permissions"];
    assert_eq!(permissions["blockReadsOutsideWorkingDirectories"], true);
    assert_eq!(permissions["blockWritesOutsideWorkingDirectories"], true);
    assert_eq!(
        permissions["additionalDirectories"],
        json!([world.home.join("base"), world.home.join("docs")])
    );
    let sandbox = &settings["sandbox"];
    assert_eq!(sandbox["enabled"], true);
    assert_eq!(sandbox["failIfUnavailable"], true);
    assert_eq!(sandbox["allowUnsandboxedCommands"], false);
    assert_eq!(sandbox["filesystem"]["denyRead"][0], json!(world.home));
    let unwritable = sandbox["filesystem"]["denyWrite"].as_array().unwrap();
    for path in [world.home.join("base"), world.home.join("docs")] {
        assert!(unwritable.contains(&json!(path)), "{path:?}");
    }
    let readable = sandbox["filesystem"]["allowRead"].as_array().unwrap();
    for path in [
        world.root(),
        world.home.join("base"),
        world.home.join("docs"),
        world.home.join(".nvm"),
    ] {
        assert!(readable.contains(&json!(path)), "{path:?}");
    }
    assert!(!readable.contains(&json!(world.home)));
    let open =
        envai::core::isolation::settings(&world.nest(), &NestConfig::default(), &world.paths);
    assert!(open.get("sandbox").is_none(), "only where it was asked for");
    let deny = permissions["deny"].as_array().unwrap().iter();
    let of_git = |rule: &&Value| rule.as_str().unwrap().contains("/.git/");
    assert_eq!(deny.filter(|rule| !of_git(rule)).count(), 13);
}

#[test]
fn merging_gathers_lists_and_lets_the_later_value_win() {
    let mut under = json!({"a": [1, 2], "b": {"c": 1, "d": 2}, "e": 1, "f": {"x": 1}});
    merge(
        &mut under,
        json!({"a": [2, 3], "b": {"c": 9}, "e": [5], "g": true, "f": 7}),
    );
    assert_eq!(
        under,
        json!({"a": [1, 2, 3], "b": {"c": 9, "d": 2}, "e": [5], "g": true, "f": 7})
    );
}
