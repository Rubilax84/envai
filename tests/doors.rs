mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use envai::core::doors::Doors;
use support::*;

fn doors(world: &World) -> Doors {
    let profiles = [".claude", "work/app/.envai/home"].map(|name| world.home.join(name));
    Doors::of(&world.home.join(".config/envai"), profiles.into_iter())
}

#[test]
fn a_door_is_in_reach_from_above_from_inside_and_from_itself() {
    let world = World::new();
    let doors = doors(&world);
    let door = |dir: &str| {
        let door = doors.in_reach(&world.home.join(dir))?;
        Some(door.strip_prefix(&world.home).unwrap().to_path_buf())
    };
    for (dir, expected) in [
        (".config", Some(".config/envai")),
        (".config/envai", Some(".config/envai")),
        (".config/envai/profiles", Some(".config/envai")),
        (".claude/skills", Some(".claude")),
        (".config/envai-notes", None),
        (".config/other", None),
        ("work", None),
        ("work/app", None),
        ("work/app/.envai", Some("work/app/.envai")),
        ("work/app/.envai/home", Some("work/app/.envai")),
        ("work/app/.git", Some("work/app/.git")),
        ("work/app/.git/modules/one", Some("work/app/.git")),
        ("work/app/.git/worktrees/one", Some("work/app/.git")),
        ("work/app.git/modules", None),
        ("work/app/.git/hooks/in", Some("work/app/.git/hooks")),
        ("work/app/.claude", Some("work/app/.claude")),
        (
            "work/app/.claude/skills/one",
            Some("work/app/.claude/skills"),
        ),
        ("work/app/.claude/worktrees/one", None),
        ("work/app/.vscode", Some("work/app/.vscode")),
        ("work/app/.github", None),
    ] {
        assert_eq!(door(dir), expected.map(PathBuf::from), "{dir}");
    }
    assert_eq!(
        doors.in_reach(Path::new("/")),
        Some(world.home.join(".config/envai"))
    );
}

/// Many keep `~/.config` in a repository of their settings and link to it.
#[test]
fn a_door_behind_a_link_is_known_by_its_real_place() {
    let world = World::new();
    let real = world.home.join("dotfiles/config");
    fs::create_dir_all(real.join("envai")).unwrap();
    // The world keeps its scan settings there; this one has none.
    fs::remove_dir_all(world.home.join(".config")).unwrap();
    symlink(&real, world.home.join(".config")).unwrap();
    let doors = doors(&world);
    let found = doors.in_reach(&world.home.join("dotfiles"));
    assert_eq!(found, Some(real.join("envai")));
}
