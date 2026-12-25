//! Which Codex homes and rollouts a recall may read: the account boundary,
//! the folder scope and the walk of the newest date folders. Fixtures are
//! synthetic.
mod codex_rollouts;
mod support;

use std::fs::{self, File};
use std::path::Path;

use codex_rollouts::{age, write_rollout};
use envai::core::agent::AgentKind;
use envai::core::recall::codex_scope::ROLLOUTS_WALKED;
use envai::core::recall::{Format, codex_homes_in_scope, rollouts_in_scope};
use envai::core::registry::Registry;
use support::*;

#[test]
fn only_the_usual_codex_home_of_the_usual_claude_profile_is_in_scope() {
    let world = World::new();
    let app = world.root();
    let (claude, codex) = (world.home.join(".claude"), world.home.join(".codex"));
    let registry = Registry::default();
    let homes = |registry: &Registry, caller: &Path, named: Option<&Path>| {
        codex_homes_in_scope(registry, &world.paths, &app, caller, named)
    };

    assert!(
        homes(&registry, &claude, None).is_empty(),
        "no ~/.codex yet"
    );
    fs::create_dir_all(codex.join("sessions")).unwrap();
    assert_eq!(
        homes(&registry, &claude, None),
        std::slice::from_ref(&codex)
    );
    assert_eq!(
        homes(&registry, &claude, Some(&codex)),
        std::slice::from_ref(&codex),
        "CODEX_HOME=~/.codex"
    );

    let work_claude = world.home.join(".claude-work");
    assert!(
        homes(&registry, &work_claude, None).is_empty(),
        "a work folder sees no Codex"
    );

    let work_codex = world.home.join(".codex-work");
    fs::create_dir_all(work_codex.join("sessions")).unwrap();
    assert!(
        homes(&registry, &claude, Some(&work_codex)).is_empty(),
        "unattributed home"
    );

    let mut bound = Registry::default();
    bound
        .folders_of_mut(AgentKind::Codex)
        .insert(app.clone(), work_codex);
    assert!(
        homes(&bound, &claude, None).is_empty(),
        "the folder uses another Codex home"
    );
}

#[test]
fn folder_scope_follows_the_session_cwd_and_everywhere_takes_all() {
    let world = World::new();
    let app = world.root();
    let codex = world.home.join(".codex");
    let inside = write_rollout(&world, ".codex", "aaaa0001", &app, "x");
    let below = write_rollout(&world, ".codex", "aaaa0002", &app.join("src/deep"), "x");
    let wt_dir = world.home.join("work/app-wt1");
    world.write(
        "work/app/.git/worktrees/wt1/gitdir",
        &format!("{}\n", wt_dir.join(".git").display()),
    );
    world.write(
        "work/app-wt1/.git",
        &format!("gitdir: {}\n", app.join(".git/worktrees/wt1").display()),
    );
    let worktree = write_rollout(&world, ".codex", "aaaa0003", &wt_dir, "x");
    let sibling = write_rollout(
        &world,
        ".codex",
        "aaaa0006",
        &world.home.join("work/app-other"),
        "x",
    );
    let other = write_rollout(
        &world,
        ".codex",
        "aaaa0004",
        &world.home.join("work/apple"),
        "x",
    );
    let no_meta = world.write(
        ".codex/sessions/2026/12/05/rollout-2026-12-05T10-00-00-0000-bbbb0005.jsonl",
        "{}\n",
    );
    world.write(".codex/sessions/2026/12/05/notes.txt", "not a rollout");
    for (path, minutes) in [
        (&inside, 1),
        (&below, 2),
        (&worktree, 3),
        (&other, 4),
        (&no_meta, 5),
        (&sibling, 6),
    ] {
        age(path, minutes);
    }

    let here = rollouts_in_scope(
        std::slice::from_ref(&codex),
        &app,
        false,
        &world.paths.recall_cache_dir(),
    );
    let found: Vec<&Path> = here.iter().map(|t| t.path.as_path()).collect();
    assert_eq!(
        found,
        [inside.as_path(), below.as_path(), worktree.as_path()]
    );
    assert!(
        here.iter()
            .all(|t| t.format == Format::Codex && t.profile == codex)
    );
    assert_eq!(here[0].address.to_string(), "aaaa0001");

    let all = rollouts_in_scope(&[codex], &app, true, Path::new(""));
    assert_eq!(
        all.len(),
        6,
        "everywhere reads no session_meta and takes every rollout"
    );
}

#[test]
fn only_the_newest_rollouts_are_walked_newest_date_first() {
    let world = World::new();
    let codex = world.home.join(".codex");
    let file = |day: &str, n: usize| {
        format!(
            ".codex/sessions/2026/{day}/rollout-2026-{}T10-00-00-0000-{n:08x}.jsonl",
            day.replace('/', "-")
        )
    };
    for n in 0..ROLLOUTS_WALKED {
        world.write(&file("12/01", n + 1), "{}\n");
    }
    let oldest = world.write(&file("11/30", 0), "{}\n");
    let walked = rollouts_in_scope(&[codex], &world.root(), true, Path::new(""));
    assert_eq!(walked.len(), ROLLOUTS_WALKED);
    assert!(
        walked.iter().all(|t| t.path != oldest),
        "an older date folder waits its turn"
    );
}

#[cfg(unix)]
#[test]
fn a_linked_rollout_or_date_folder_is_not_followed() {
    use std::os::unix::fs::symlink;
    let world = World::new();
    let app = world.root();
    let codex = world.home.join(".codex");
    let real = write_rollout(&world, ".codex", "cafe0001", &app, "real words");
    let outside = write_rollout(&world, "outside", "cafe0002", &app, "outside words");
    let day = real.parent().unwrap();
    // Named like a rollout, so only its being a link keeps it out.
    symlink(&outside, day.join(outside.file_name().unwrap())).unwrap();
    symlink(outside.parent().unwrap(), day.parent().unwrap().join("06")).unwrap();
    let walked = rollouts_in_scope(&[codex], &app, true, Path::new(""));
    let paths: Vec<_> = walked.iter().map(|t| t.path.clone()).collect();
    assert_eq!(paths, [real], "links are skipped");
}

#[test]
fn a_warm_call_takes_the_folder_from_the_cache_until_the_stamp_changes() {
    let world = World::new();
    let app = world.root();
    let codex = [world.home.join(".codex")];
    let cache = world.paths.recall_cache_dir();
    let rollout = write_rollout(&world, ".codex", "aaaa0006", &app, "x");
    age(&rollout, 1);
    let in_scope = || rollouts_in_scope(&codex, &app, false, &cache).len();
    assert_eq!(in_scope(), 1);

    // Same length and mtime, another folder inside: only a re-read would see it.
    let elsewhere = app.with_file_name("zzz");
    let original = fs::read_to_string(&rollout).unwrap();
    let moved = original.replace(app.to_str().unwrap(), elsewhere.to_str().unwrap());
    assert_eq!(moved.len(), original.len());
    let mtime = fs::metadata(&rollout).unwrap().modified().unwrap();
    fs::write(&rollout, &moved).unwrap();
    File::options()
        .write(true)
        .open(&rollout)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    assert_eq!(in_scope(), 1, "a warm call read the rollout again");

    age(&rollout, 2);
    assert_eq!(in_scope(), 0, "a new mtime must be read again");
}
