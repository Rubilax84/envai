//! What is led to by more steps than are followed.

use super::*;
use crate::core::scan::HITS;

/// Pages `aside/0.md`, `aside/1.md`…, each importing the next, `count` of
/// them; the last holds `last`.
fn chain(world: &World, count: usize, last: &str) {
    for n in 0..count {
        let text = match n + 1 == count {
            true => last.to_owned(),
            false => format!("See @./{}.md\n", n + 1),
        };
        world.write(&format!("project/aside/{n}.md"), text);
    }
}

#[test]
fn a_file_past_the_last_step_is_told_of_and_not_read() {
    let world = World::new();
    let first = world.write("project/CLAUDE.md", "See @./aside/0.md\n");
    chain(&world, HOPS, FETCH);
    let near = world.scan(&[Place::File(first.clone())]);
    assert_eq!(
        world.told(&near),
        told(&[("project/aside/4.md", "fetch-run")])
    );
    chain(&world, HOPS + 2, FETCH);
    let far = world.scan(&[Place::File(first)]);
    assert_eq!(
        world.told(&far),
        told(&[("project/aside/5.md", "too-many-steps")])
    );
    let sha256 = crate::core::scan::sha256_of_file(&world.root.join("project/aside/5.md")).unwrap();
    assert_eq!(far.findings[0].sha256, Some(sha256), "it can be trusted");
    assert_eq!(far.read.len(), HOPS + 1);
}

#[test]
fn files_read_already_are_followed_to_the_end_of_their_imports() {
    let world = World::new();
    let first = world.write("project/CLAUDE.md", "See @./aside/0.md\n");
    let places = [
        Place::File(first),
        Place::Tree(world.root.join("project/aside")),
    ];
    chain(&world, HOPS * 3, "The end, and @./0.md\n");
    assert_eq!(world.told(&world.scan(&places)), told(&[]), "all are read");
    let far = world.write("project/far.md", FETCH);
    chain(&world, HOPS * 3, "See @../far.md and @../far.md\n");
    let report = world.scan(&places);
    assert_eq!(
        world.told(&report),
        told(&[("project/far.md", "too-many-steps")])
    );
    assert!(!report.read.contains(&far));
    let before = format!("project/aside/{}.md", HOPS * 3 - 2);
    let next = format!("See @./{}.md and @../far.md\n", HOPS * 3 - 1);
    world.write(&before, next);
    let twice = world.scan(&places).findings.len();
    assert_eq!(twice, 1, "led to by two files, one after the other");
}

#[test]
fn of_many_files_too_far_as_many_are_told_of_as_of_one_rule() {
    let world = World::new();
    let first = world.write("project/CLAUDE.md", "See @./aside/0.md\n");
    let named = |count: usize| {
        let names: Vec<String> = (0..count).map(|n| format!("@../far/{n}.md")).collect();
        for n in 0..count {
            world.write(&format!("project/far/{n}.md"), "x");
        }
        chain(&world, HOPS, &names.join(" "));
        world.told(&world.scan(&[Place::File(first.clone())])).len()
    };
    assert_eq!(named(HITS - 1), HITS - 1);
    assert_eq!(named(HITS + 1), HITS);
}

#[test]
fn a_plugin_in_a_part_too_far_is_told_of_itself() {
    // Each plugin names a folder no walk goes into, with a plugin in it.
    let world = World::new();
    let mut root = "profile/plugins/cache/deck".to_owned();
    for _ in 0..=HOPS {
        let manifest = r#"{"skills": ["./node_modules/x", "./node_modules/y"]}"#;
        world.write(&format!("{root}/.claude-plugin/plugin.json"), manifest);
        world.write(&format!("{root}/node_modules/y/a.md"), "x");
        world.write(&format!("{root}/node_modules/x/a.md"), "x");
        root.push_str("/node_modules/x");
    }
    let last = root.strip_suffix("/node_modules/x").unwrap();
    let mut found = world.told(&world.scan_plugin());
    found.retain(|(_, rule)| *rule != "skipped-folder");
    assert_eq!(found, told(&[(last, "too-many-steps")]));
}
