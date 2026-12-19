//! The gh wrapper: which login gh gets in which folder, and when envai
//! writes, rewrites, removes or leaves the file alone.
mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use envai::core::agent::AgentKind;
use envai::core::gh_wrapper::{MARKER, Outcome, Route, Wrapper, is_ours, routes, script};
use envai::core::paths::Paths;
use envai::core::profile::Profiles;
use envai::core::registry::{Record, Registry};
use support::*;

/// A gh that says which folder of logins it was given and what it was asked.
const FAKE_GH: &str = "#!/bin/sh\necho \"dir=${GH_CONFIG_DIR-unset} args=$*\"\nexit 3\n";

fn program(world: &World, at: &str, text: &str) -> PathBuf {
    let file = world.write(at, text);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

fn path_of(dirs: &[&Path]) -> OsString {
    std::env::join_paths(dirs).unwrap()
}

/// What the wrapper makes gh say when run in `cwd`.
fn run_in(wrapper: &Path, cwd: &Path, inherited: Option<&str>) -> (String, i32) {
    let mut sh = Command::new("/bin/sh");
    sh.arg(wrapper)
        .args(["api", "a b"])
        .current_dir(cwd)
        .env("PWD", cwd)
        .env_remove("GH_CONFIG_DIR");
    if let Some(dir) = inherited {
        sh.env("GH_CONFIG_DIR", dir);
    }
    let output = fresh(&mut sh);
    let said = String::from_utf8(output.stdout).unwrap();
    (said.trim().to_owned(), output.status.code().unwrap())
}

fn route(folder: &Path, dir: &str) -> Route {
    Route {
        folder: folder.to_path_buf(),
        dir: PathBuf::from(dir),
    }
}

#[test]
fn the_folder_picks_the_login_on_a_whole_folder_name() {
    let world = World::new();
    let real = program(&world, "brew/gh", FAKE_GH);
    let work = world.home.join("work/Spikerz");
    let inner = work.join("team/app");
    for dir in [&work, &inner, &world.home.join("work/SpikerzOld")] {
        fs::create_dir_all(dir.join("deep")).unwrap();
    }
    let text = script(
        &[route(&work, "/w o'rk"), route(&inner, "/inner")],
        &real,
        None,
    );
    let wrapper = world.write("bin/gh", &text);
    let said = |cwd: &Path| run_in(&wrapper, cwd, None).0;
    assert_eq!(said(&work), "dir=/w o'rk args=api a b", "the folder itself");
    assert_eq!(
        said(&work.join("deep")),
        "dir=/w o'rk args=api a b",
        "inside"
    );
    assert_eq!(
        said(&inner.join("deep")),
        "dir=/inner args=api a b",
        "the nearer one wins"
    );
    assert_eq!(
        said(&world.home.join("work/SpikerzOld/deep")),
        "dir=unset args=api a b",
        "a sibling whose name starts the same"
    );
    assert_eq!(said(&world.home), "dir=unset args=api a b", "outside");
}

#[test]
fn outside_a_folder_the_login_the_caller_has_stays_and_inside_the_folder_decides() {
    let world = World::new();
    let real = program(&world, "brew/gh", FAKE_GH);
    let work = world.home.join("work/app");
    let wrapper = world.write("bin/gh", &script(&[route(&work, "/work")], &real, None));
    assert_eq!(
        run_in(&wrapper, &world.home, Some("/mine")).0,
        "dir=/mine args=api a b"
    );
    assert_eq!(
        run_in(&wrapper, &work, Some("/mine")).0,
        "dir=/work args=api a b"
    );
}

#[test]
fn the_real_gh_gets_the_arguments_and_gives_back_its_status() {
    let world = World::new();
    let real = program(&world, "my brew/g'h", FAKE_GH);
    let wrapper = world.write("bin/gh", &script(&[], &real, None));
    assert_eq!(
        run_in(&wrapper, &world.home, None),
        ("dir=unset args=api a b".into(), 3)
    );
}

#[test]
fn every_path_is_quoted_and_the_order_does_not_depend_on_the_input() {
    let a = route(Path::new("/x/a"), "/da");
    let ab = route(Path::new("/x/a/b"), "/dab");
    let c = route(Path::new("/x/c"), "/dc");
    let real = Path::new("/opt/brew/bin/gh");
    let one = script(&[a.clone(), ab.clone(), c.clone()], real, None);
    assert_eq!(one, script(&[c, a, ab], real, None));
    assert!(one.starts_with(&format!("#!/bin/sh\n{MARKER}\n")), "{one}");
    assert!(one.contains("  '/x/a/b/'*) GH_CONFIG_DIR='/dab'; export GH_CONFIG_DIR ;;\n"));
    assert!(one.ends_with("exec '/opt/brew/bin/gh' \"$@\"\n"), "{one}");
    let nearer = one.find("'/x/a/b/'").unwrap();
    assert!(nearer < one.find("'/x/a/'").unwrap(), "{one}");
}

#[test]
fn envai_knows_its_own_file_by_the_marker_line() {
    assert!(is_ours(script(&[], Path::new("/gh"), None).as_bytes()));
    assert!(!is_ours(b"#!/bin/sh\nexec /opt/homebrew/bin/gh \"$@\"\n"));
    assert!(
        !is_ours(format!("{MARKER}\n").as_bytes()),
        "not on its own line"
    );
    assert!(!is_ours(b""));
}

struct Setup {
    world: World,
    wrapper: Wrapper,
    real: PathBuf,
    bin: PathBuf,
}

impl Setup {
    fn new() -> Self {
        let world = World::new();
        let real = program(&world, "brew/gh", FAKE_GH);
        let bin = world.home.join(".local/bin");
        fs::create_dir_all(&bin).unwrap();
        let wrapper = Wrapper::of(&world.paths);
        Self {
            world,
            wrapper,
            real,
            bin,
        }
    }

    fn brew(&self) -> PathBuf {
        self.real.parent().unwrap().to_path_buf()
    }

    fn path(&self) -> OsString {
        path_of(&[&self.bin, &self.brew()])
    }

    fn sync(&self, routes: &[Route]) -> Outcome {
        let path = self.path();
        self.wrapper.sync(routes, Some(&path)).unwrap()
    }

    fn some(&self) -> Vec<Route> {
        vec![route(&self.world.root(), "/work")]
    }

    fn text(&self) -> String {
        fs::read_to_string(&self.wrapper.file).unwrap()
    }
}

#[test]
fn it_is_written_once_rewritten_when_the_folders_change_and_removed_when_none_are_left() {
    let setup = Setup::new();
    assert_eq!(
        setup.sync(&[]),
        Outcome::NotNeeded,
        "nothing asked, nothing there"
    );
    assert!(!setup.wrapper.file.exists());
    assert_eq!(setup.sync(&setup.some()), Outcome::Written);
    assert_eq!(setup.text(), script(&setup.some(), &setup.real, None));
    let mode = fs::metadata(&setup.wrapper.file)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert_eq!(setup.sync(&setup.some()), Outcome::Unchanged);
    let more = [setup.some(), vec![route(&setup.world.home, "/home")]].concat();
    assert_eq!(
        setup.sync(&more),
        Outcome::Written,
        "its own file is rewritten"
    );
    assert!(setup.text().contains("'/home'"));
    assert_eq!(setup.sync(&[]), Outcome::Removed);
    assert!(!setup.wrapper.file.exists());
}

#[test]
fn a_gh_that_is_not_envais_is_never_touched() {
    let setup = Setup::new();
    let hand = "#!/bin/sh\nexec /opt/homebrew/bin/gh \"$@\"\n";
    fs::write(&setup.wrapper.file, hand).unwrap();
    assert_eq!(setup.sync(&setup.some()), Outcome::Foreign);
    assert_eq!(setup.sync(&[]), Outcome::NotNeeded, "not removed either");
    assert_eq!(setup.text(), hand);
    fs::remove_file(&setup.wrapper.file).unwrap();
    let ours_elsewhere = setup
        .world
        .write("elsewhere/gh", &script(&[], &setup.real, None));
    symlink(&ours_elsewhere, &setup.wrapper.file).unwrap();
    assert_eq!(
        setup.sync(&setup.some()),
        Outcome::Foreign,
        "a link is not followed"
    );
    assert_eq!(setup.sync(&[]), Outcome::NotNeeded);
    assert!(setup.wrapper.file.is_symlink());
    fs::remove_file(&setup.wrapper.file).unwrap();
    fs::create_dir(&setup.wrapper.file).unwrap();
    assert_eq!(setup.sync(&setup.some()), Outcome::Foreign, "a folder");
}

#[test]
fn without_a_real_gh_or_ahead_of_it_nothing_is_written() {
    let setup = Setup::new();
    let routes = setup.some();
    let only_bin = path_of(&[&setup.bin]);
    assert_eq!(
        setup.wrapper.sync(&routes, Some(&only_bin)).unwrap(),
        Outcome::NoGh
    );
    assert_eq!(setup.wrapper.sync(&routes, None).unwrap(), Outcome::NoGh);
    let behind = path_of(&[&setup.brew(), &setup.bin]);
    let not_first = Outcome::NotFirst {
        real: setup.real.clone(),
    };
    assert_eq!(
        setup.wrapper.sync(&routes, Some(&behind)).unwrap(),
        not_first
    );
    let absent = path_of(&[&setup.brew()]);
    assert_eq!(
        setup.wrapper.sync(&routes, Some(&absent)).unwrap(),
        not_first
    );
    assert!(!setup.wrapper.file.exists());
}

#[test]
fn the_real_gh_is_never_the_wrapper_itself() {
    let setup = Setup::new();
    assert_eq!(setup.sync(&setup.some()), Outcome::Written);
    let world = &setup.world;
    let linked = world.home.join("linked");
    fs::create_dir_all(&linked).unwrap();
    symlink(&setup.wrapper.file, linked.join("gh")).unwrap();
    let copy = program(world, "copy/gh", &setup.text());
    let not_run = program(world, "plain/gh", FAKE_GH);
    fs::set_permissions(&not_run, fs::Permissions::from_mode(0o644)).unwrap();
    let path = path_of(&[
        Path::new(""),
        Path::new("relative"),
        &setup.bin,
        &linked,
        copy.parent().unwrap(),
        not_run.parent().unwrap(),
        &setup.brew(),
    ]);
    assert_eq!(setup.wrapper.real_gh(Some(&path)), Some(setup.real.clone()));
    assert_eq!(
        setup.wrapper.sync(&setup.some(), Some(&path)).unwrap(),
        Outcome::Unchanged
    );
    let (said, _) = run_in(&setup.wrapper.file, &world.root(), None);
    assert_eq!(said, "dir=/work args=api a b");
}

#[test]
fn a_bin_folder_reached_through_a_link_on_path_still_counts() {
    let setup = Setup::new();
    let alias = setup.world.home.join("bin-link");
    symlink(&setup.bin, &alias).unwrap();
    let path = path_of(&[&alias, &setup.brew()]);
    let routes = setup.some();
    assert_eq!(setup.wrapper.real_gh(Some(&path)), Some(setup.real.clone()));
    assert_eq!(
        setup.wrapper.sync(&routes, Some(&path)).unwrap(),
        Outcome::Written
    );
}

#[test]
fn the_folders_are_those_of_each_profile_that_names_a_gh_folder() {
    let world = World::new();
    let work = world.home.join(".claude-work");
    let main = world.home.join(".claude-other");
    let codex = world.home.join(".codex-work");
    for home in [&work, &main, &codex] {
        fs::create_dir_all(home).unwrap();
    }
    let spikerz = world.home.join("work/Spikerz");
    let other = world.home.join("work/other");
    let gh = world.home.join(".config/gh-work");
    let mut registry = Registry::default();
    let mut record = Record::default();
    record.config.gh_config = Some(gh.clone());
    registry.profiles.insert(work.clone(), record);
    registry.profiles.insert(main.clone(), Record::default());
    registry.profiles.insert(
        codex.clone(),
        Record {
            agent: AgentKind::Codex,
            ..Record::default()
        },
    );
    registry.names.insert(work.clone(), "work".into());
    registry.names.insert(main.clone(), "other".into());
    registry.folders.insert(spikerz.clone(), work.clone());
    registry.folders.insert(world.root(), work);
    registry.folders.insert(other, main);
    registry
        .folders_of_mut(AgentKind::Codex)
        .insert(spikerz.clone(), codex);
    let mut found = routes(&Profiles::names(&registry, &world.paths));
    found.sort_by(|a, b| a.folder.cmp(&b.folder));
    let gh = gh.to_str().unwrap();
    let mut wanted = vec![route(&world.root(), gh), route(&spikerz, gh)];
    wanted.sort_by(|a, b| a.folder.cmp(&b.folder));
    assert_eq!(
        found, wanted,
        "the other profile names none; Codex has no setting"
    );
}

#[test]
fn a_wrapper_made_for_another_list_is_neither_rewritten_nor_removed() {
    let setup = Setup::new();
    let dir = setup.world.home.join("try");
    fs::create_dir_all(&dir).unwrap();
    let moved = Wrapper::of(&Paths::new(&setup.world.home, Some(&dir)));
    let path = setup.path();
    let sync = |wrapper: &Wrapper, routes: &[Route]| wrapper.sync(routes, Some(&path)).unwrap();
    let mine = [route(&setup.world.home, "/try")];

    assert_eq!(setup.sync(&setup.some()), Outcome::Written);
    let usual = setup.text();
    assert_eq!(sync(&moved, &[]), Outcome::NotNeeded, "not removed");
    assert_eq!(sync(&moved, &mine), Outcome::AnotherLists);
    assert_eq!(setup.text(), usual);

    fs::remove_file(&setup.wrapper.file).unwrap();
    assert_eq!(sync(&moved, &mine), Outcome::Written, "the place is free");
    assert!(is_ours(setup.text().as_bytes()));
    assert_eq!(sync(&moved, &mine), Outcome::Unchanged);
    assert_eq!(setup.sync(&[]), Outcome::NotNeeded, "the other way round");
    assert_eq!(setup.sync(&setup.some()), Outcome::AnotherLists);

    let link = setup.world.home.join("linked");
    symlink(&dir, &link).unwrap();
    let linked = Wrapper::of(&Paths::new(&setup.world.home, Some(&link)));
    assert_eq!(
        sync(&linked, &mine),
        Outcome::Unchanged,
        "one folder, two names"
    );
    let third = Wrapper::of(&Paths::new(&setup.world.home, Some(Path::new("/gone"))));
    assert_eq!(sync(&third, &mine), Outcome::AnotherLists);
    assert_eq!(sync(&moved, &[]), Outcome::Removed, "by the list it is for");
}

#[test]
fn nothing_in_the_name_of_a_moved_list_is_run() {
    let world = World::new();
    let real = program(&world, "brew/gh", FAKE_GH);
    let dir = Path::new("/try\necho broken out\n#");
    let wrapper = world.write("bin/gh", &script(&[], &real, Some(dir)));
    assert_eq!(
        run_in(&wrapper, &world.home, None).0,
        "dir=unset args=api a b"
    );
}
