mod support;

use std::fs;

use envai::core::base::{self, BaseContents, Memory};
use support::*;

fn world_with_base() -> World {
    let world = World::new();
    world.write("base/skills/review/SKILL.md", "x");
    world.write("base/agents/dev.md", "x");
    world.write("base/rules/style.md", "x");
    world.write("base/CLAUDE.md", "requirements");
    world.write("base/.credentials.json", "secret");
    world.write("base/skills/.DS_Store", "x");
    world.write("base/projects/session.jsonl", "private");
    world
}

#[test]
fn links_what_a_profile_shares_and_nothing_else() {
    let world = world_with_base();
    let nest = world.nest();
    let synced = base::sync(&nest, &world.home.join("base"), Memory::Link).unwrap();
    assert!(synced.shadowed.is_empty());
    let profile = nest.profile();
    assert_eq!(
        fs::read_to_string(profile.join("rules/envai-base.md")).unwrap(),
        "requirements"
    );
    for path in ["skills/review/SKILL.md", "agents/dev.md", "rules/style.md"] {
        assert!(profile.join(path).exists(), "{path}");
    }
    for path in [
        ".credentials.json",
        "projects",
        "skills/.DS_Store",
        "CLAUDE.md",
    ] {
        assert!(!profile.join(path).exists(), "{path}");
    }
}

#[test]
fn follows_the_base_as_it_changes() {
    let world = world_with_base();
    let (nest, base) = (world.nest(), world.home.join("base"));
    base::sync(&nest, &base, Memory::Link).unwrap();
    fs::remove_dir_all(base.join("skills/review")).unwrap();
    fs::remove_file(base.join("CLAUDE.md")).unwrap();
    world.write("base/skills/new/SKILL.md", "x");
    base::sync(&nest, &base, Memory::Link).unwrap();
    assert!(nest.profile().join("skills/new").exists());
    assert!(!nest.profile().join("skills/review").is_symlink());
    assert!(!nest.profile().join("rules/envai-base.md").is_symlink());
}

#[test]
fn the_folders_own_skill_wins_and_survives() {
    let world = world_with_base();
    let (nest, base) = (world.nest(), world.home.join("base"));
    fs::create_dir_all(nest.profile().join("skills/review")).unwrap();
    fs::write(nest.profile().join("skills/review/SKILL.md"), "own").unwrap();
    let synced = base::sync(&nest, &base, Memory::Link).unwrap();
    assert_eq!(synced.shadowed, ["skills/review"]);
    let odd = "skills/x\u{1b}[2J";
    world.write(&format!("base/{odd}/SKILL.md"), "x");
    fs::create_dir_all(nest.profile().join(odd)).unwrap();
    let shadowed = base::sync(&nest, &base, Memory::Link).unwrap().shadowed;
    assert!(
        shadowed.contains(&"skills/x\u{fffd}[2J".to_owned()),
        "{shadowed:?}"
    );
    base::unlink(&nest, &base).unwrap();
    assert_eq!(
        fs::read_to_string(nest.profile().join("skills/review/SKILL.md")).unwrap(),
        "own"
    );
}

#[test]
fn unlink_takes_only_its_own_links() {
    let world = world_with_base();
    let (nest, base) = (world.nest(), world.home.join("base"));
    base::sync(&nest, &base, Memory::Link).unwrap();
    let foreign = world.write("elsewhere/SKILL.md", "x");
    let neighbour = world.write("base-two/skills/other/SKILL.md", "x");
    let skills = nest.profile().join("skills");
    std::os::unix::fs::symlink(foreign.parent().unwrap(), skills.join("foreign")).unwrap();
    std::os::unix::fs::symlink(neighbour.parent().unwrap(), skills.join("neighbour")).unwrap();
    base::unlink(&nest, &base).unwrap();
    assert!(!skills.join("review").is_symlink());
    assert!(skills.join("foreign").is_symlink() && skills.join("neighbour").is_symlink());
}

#[test]
fn a_base_claude_already_reads_gives_no_memory_twice() {
    let world = world_with_base();
    let nest = world.nest();
    base::sync(&nest, &world.home.join("base"), Memory::AlreadyRead).unwrap();
    assert!(nest.profile().join("skills/review").exists());
    assert!(!nest.profile().join("rules").exists());
}

#[test]
fn a_missing_base_stops_the_launch() {
    let world = World::new();
    let error = base::sync(&world.nest(), &world.home.join("gone"), Memory::Link).unwrap_err();
    assert!(error.to_string().contains("config base none"), "{error}");
}

#[test]
fn settings_are_optional_but_must_be_an_object() {
    let world = World::new();
    let base = world.home.join("base");
    fs::create_dir_all(&base).unwrap();
    assert_eq!(base::settings(&base).unwrap(), serde_json::json!({}));
    world.write("base/settings.json", "{\"model\":\"opus\"}");
    assert_eq!(base::settings(&base).unwrap()["model"], "opus");
    for bad in ["[]", "{", ""] {
        world.write("base/settings.json", bad);
        assert!(base::settings(&base).is_err(), "{bad}");
    }
    fs::remove_file(base.join("settings.json")).unwrap();
    fs::create_dir(base.join("settings.json")).unwrap();
    assert!(base::settings(&base).is_err(), "unreadable");
}

#[test]
fn the_summary_counts_what_is_shared() {
    let world = world_with_base();
    let contents = BaseContents::read(&world.home.join("base"));
    assert_eq!(contents.summary(), "1 skill, 1 agent, 1 rule, CLAUDE.md");
    world.write("base/skills/two/SKILL.md", "x");
    world.write("base/settings.json", "{}");
    world.write("base/commands/go.md", "x");
    assert_eq!(
        BaseContents::read(&world.home.join("base")).summary(),
        "2 skills, 1 agent, 1 command, 1 rule, CLAUDE.md, settings.json"
    );
    let empty = BaseContents::read(&world.home.join("gone"));
    assert!(empty.is_empty());
    assert_eq!(empty.summary(), "nothing to share");
}
