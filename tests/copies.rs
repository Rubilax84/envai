//! A working copy as the core makes, reads and takes it: what goes in, what
//! counts as a change, and what is kept out of the project whatever the
//! copy's files say. The "agent" is the test, writing into the copy.
mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use envai::core::agent::AgentKind;
use envai::core::copies::base::Change;
use envai::core::copies::take::{Verdict, Why};
use envai::core::copies::{Changes, Copies, Copy, Left, Order};
use support::{World, git};

struct Here {
    world: World,
    root: PathBuf,
}

impl Here {
    fn new() -> Self {
        let world = World::new();
        let root = world.root();
        git(&root, &["init", "-q", "-b", "main"]);
        git(&root, &["config", "user.email", "a@example.com"]);
        git(&root, &["config", "user.name", "a"]);
        let here = Self { world, root };
        here.put("src/main.rs", "one\n");
        here.put("old.txt", "old\n");
        here.put("run.sh", "#!/bin/sh\n");
        here.mode("run.sh", 0o750);
        here.put(".gitignore", "*.env\nbuilt/\n");
        git(&here.root, &["add", "."]);
        git(&here.root, &["commit", "-qm", "first"]);
        here
    }

    fn put(&self, path: &str, text: &str) {
        put(&self.root, path, text);
    }

    fn mode(&self, path: &str, mode: u32) {
        fs::set_permissions(self.root.join(path), fs::Permissions::from_mode(mode)).unwrap();
    }

    fn has(&self, path: &str) -> Option<String> {
        fs::read_to_string(self.root.join(path)).ok()
    }

    fn env(&self) -> Vec<(OsString, OsString)> {
        vec![
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("HOME".into(), self.world.home.clone().into()),
        ]
    }

    fn copies(&self) -> Copies {
        Copies::of(&self.world.paths, self.env())
    }

    fn order(&self) -> Order {
        Order {
            project: self.root.clone(),
            inside: "src".into(),
            agent: AgentKind::Codex,
            profile: "codex".into(),
            sealed: false,
        }
    }

    fn made(&self) -> (Copy, Left) {
        self.copies().make(self.order()).unwrap()
    }

    fn copy(&self) -> Copy {
        self.made().0
    }
}

fn put(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

fn names(changes: &Changes) -> Vec<&str> {
    let each = changes.list.iter();
    each.map(|one| one.path.to_str().unwrap()).collect()
}

fn change<'a>(changes: &'a Changes, path: &str) -> &'a Change {
    let mut each = changes.list.iter();
    each.find(|one| one.path == Path::new(path)).expect(path)
}

fn verdict(copy: &Copy, path: &str) -> Verdict {
    let changes = copy.changes().unwrap();
    let all: Vec<&Change> = changes.list.iter().collect();
    let at = all.iter().position(|one| one.path == Path::new(path));
    copy.verdicts(&all).unwrap()[at.expect(path)]
}

#[test]
fn a_copy_is_the_project_as_it_is_now_without_what_git_ignores() {
    let here = Here::new();
    here.put("src/main.rs", "two\n");
    here.put("new.txt", "new\n");
    here.put("secret.env", "x\n");
    here.put("built/out", "x\n");
    fs::remove_file(here.root.join("old.txt")).unwrap();
    symlink("new.txt", here.root.join("link")).unwrap();
    let copy = here.copy();
    let read = |path: &str| fs::read_to_string(copy.work.join(path)).ok();
    assert_eq!(read("src/main.rs").unwrap(), "two\n");
    assert_eq!(read("new.txt").unwrap(), "new\n");
    for gone in ["secret.env", "built/out", "old.txt"] {
        assert_eq!(read(gone), None, "{gone}");
    }
    let link = fs::read_link(copy.work.join("link")).unwrap();
    assert_eq!(link, Path::new("new.txt"));
    let mode = copy.work.join("run.sh").metadata().unwrap().permissions();
    assert_eq!(mode.mode() & 0o777, 0o750);
    assert_eq!(copy.start().unwrap(), copy.work.join("src"));
    assert!(copy.changes().unwrap().list.is_empty());
}

#[test]
fn nothing_in_the_copy_leads_back_to_the_project() {
    let here = Here::new();
    let hook = here.root.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\n").unwrap();
    let copy = here.copy();
    let of_git = copy.work.join(".git");
    assert!(of_git.is_dir(), "a repository of its own");
    assert!(!of_git.join("objects/info/alternates").exists());
    assert!(!of_git.join("hooks/pre-commit").exists());
    let config = fs::read_to_string(of_git.join("config")).unwrap();
    assert!(!config.contains("remote"), "{config}");
    let said = std::process::Command::new("git")
        .args(["-C", copy.work.to_str().unwrap(), "log", "--format=%s"])
        .output()
        .unwrap();
    assert_eq!(said.stdout, b"first\n");
    let said = std::process::Command::new("git")
        .args(["-C", copy.work.to_str().unwrap(), "status", "--porcelain"])
        .output()
        .unwrap();
    assert_eq!(said.stdout, b"", "the copy starts clean");
}

#[test]
fn a_repository_inside_stays_out_and_is_told() {
    let here = Here::new();
    here.put("lib/own/a", "x");
    git(&here.root.join("lib/own"), &["init", "-q"]);
    let (copy, left) = here.made();
    assert_eq!(left.repositories, [PathBuf::from("lib/own/")]);
    assert!(!copy.work.join("lib").exists());
}

#[test]
fn a_file_behind_a_folder_that_became_a_link_is_not_copied() {
    let here = Here::new();
    fs::rename(here.root.join("src"), here.world.home.join("elsewhere")).unwrap();
    symlink(here.world.home.join("elsewhere"), here.root.join("src")).unwrap();
    let mut order = here.order();
    order.inside = "".into();
    let (copy, _) = here.copies().make(order).unwrap();
    assert!(copy.work.join("src").is_symlink());
    assert_eq!(copy.changes().unwrap().list, []);
}

#[test]
fn an_empty_repository_and_a_detached_one_can_be_copied() {
    let here = Here::new();
    git(&here.root, &["checkout", "-q", "--detach"]);
    assert!(here.copy().work.join("run.sh").is_file());
    let empty = here.world.home.join("work/empty");
    fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "-q"]);
    let mut order = here.order();
    (order.project, order.inside) = (empty, "".into());
    let (copy, _) = here.copies().make(order).unwrap();
    put(&copy.work, "a", "a");
    assert_eq!(names(&copy.changes().unwrap()), ["a"]);
}

#[test]
fn copies_have_names_of_their_own_and_a_failed_one_leaves_nothing() {
    let here = Here::new();
    assert_eq!(here.copy().name, "app");
    assert_eq!(here.copy().name, "app-2");
    let mut order = here.order();
    order.project = here.world.home.join("work");
    assert!(here.copies().make(order).is_err());
    let left = |dir: PathBuf| fs::read_dir(dir).unwrap().count();
    assert_eq!(left(here.world.paths.copies_dir.clone()), 2);
    assert_eq!(left(here.world.paths.copies_kept_dir()), 3, "and one lock");
}

/// A name as long as `path`, committed to the index and then put as `path`
/// there: git itself would not take one that is not inside.
fn name_in_index(root: &Path, path: &str) {
    let stand_in = "!".repeat(path.len());
    put(root, &stand_in, "of the project\n");
    git(root, &["add", "--", &stand_in]);
    fs::remove_file(root.join(&stand_in)).unwrap();
    let index = root.join(".git/index");
    let mut bytes = fs::read(&index).unwrap();
    let mut found = bytes.windows(path.len());
    let at = found.position(|part| part == stand_in.as_bytes()).unwrap();
    bytes[at..at + path.len()].copy_from_slice(path.as_bytes());
    fs::write(index, bytes).unwrap();
}

#[test]
fn a_list_of_gits_that_leads_out_of_the_project_makes_no_copy() {
    for path in [
        "../kept.txt",
        "a/../../kept.txt",
        ".git/config",
        ".GIT/hooks/x",
        "/",
    ] {
        let here = Here::new();
        let kept = here.root.parent().unwrap().join("kept.txt");
        fs::write(&kept, "the person's\n").unwrap();
        let path = match path {
            "/" => kept.to_str().unwrap(),
            path => path,
        };
        name_in_index(&here.root, path);
        let error = here.copies().make(here.order()).map(|_| ()).unwrap_err();
        let error = format!("{error:#}");
        assert!(error.contains(path) && error.contains("inside"), "{error}");
        assert_eq!(fs::read_to_string(&kept).unwrap(), "the person's\n");
        for dir in [
            &here.world.paths.copies_dir,
            &here.world.paths.copies_kept_dir(),
        ] {
            assert!(!dir.exists(), "{path}: no name, folder or clone was made");
        }
    }
}

#[test]
fn a_name_that_would_act_on_the_terminal_is_told_escaped() {
    let here = Here::new();
    name_in_index(&here.root, "../\u{1b}[2Jx");
    let error = here.copies().make(here.order()).map(|_| ()).unwrap_err();
    let error = format!("{error:#}");
    assert!(
        error.contains("[2Jx") && !error.contains('\u{1b}'),
        "{error}"
    );
}

#[test]
fn where_a_copy_would_be_is_told_before_it_is_made() {
    let here = Here::new();
    let copies = here.copies();
    for name in ["app", "app-2"] {
        let place = copies.place_for(&here.root);
        assert!(place.ends_with(name) && !place.exists(), "{place:?}");
        assert_eq!(here.copy().work, place);
    }
}

#[test]
fn a_copy_is_found_by_name_or_as_the_only_one_of_the_project() {
    let here = Here::new();
    let copies = here.copies();
    let fails = |name: Option<&str>, root: &Path| copies.one(name, root).err().unwrap().to_string();
    assert!(copies.list().unwrap().copies.is_empty());
    assert!(fails(None, &here.root).contains("envai copy start"));
    here.copy();
    assert_eq!(copies.one(None, &here.root).unwrap().name, "app");
    assert!(fails(None, &here.world.home).contains("no copy"));
    here.copy();
    assert!(fails(None, &here.root).contains("app, app-2"));
    assert_eq!(copies.one(Some("app-2"), &here.root).unwrap().name, "app-2");
    assert!(fails(Some("x"), &here.root).contains("called x"));
    fs::create_dir(here.world.paths.copies_kept_dir().join("half")).unwrap();
    let listed = copies.list().unwrap();
    assert_eq!(listed.copies.len(), 2);
    assert_eq!(listed.strays.len(), 1, "told of apart: {:?}", listed.strays);
}

#[test]
fn every_kind_of_change_is_seen_and_the_ignored_are_named_apart() {
    let here = Here::new();
    let copy = here.copy();
    put(&copy.work, "src/main.rs", "two\n");
    put(&copy.work, "a/new.txt", "new\n");
    fs::remove_file(copy.work.join("old.txt")).unwrap();
    let runs = fs::Permissions::from_mode(0o644);
    fs::set_permissions(copy.work.join("run.sh"), runs).unwrap();
    put(&copy.work, "key.env", "x");
    put(&copy.work, "built/out", "x");
    let changes = copy.changes().unwrap();
    assert_eq!(
        names(&changes),
        ["a/new.txt", "old.txt", "run.sh", "src/main.rs"]
    );
    assert_eq!(
        changes.ignored,
        [PathBuf::from("built/"), PathBuf::from("key.env")]
    );
    let text = copy.diff(&changes, &[]).unwrap();
    assert!(text.contains("-one\n+two"), "{text}");
    let text = copy.diff(&changes, &["old.txt".into()]).unwrap();
    assert!(text.contains("-old") && !text.contains("+two"), "{text}");
}

#[test]
fn the_persons_own_ignore_lists_count_as_in_the_project() {
    let here = Here::new();
    here.world.write(".config/git/ignore", "*.mine");
    fs::create_dir_all(here.root.join(".git/info")).unwrap();
    fs::write(here.root.join(".git/info/exclude"), "*.here").unwrap();
    let copy = here.copy();
    put(&copy.work, "a.mine", "x");
    put(&copy.work, "b.here", "x");
    let changes = copy.changes().unwrap();
    assert!(changes.list.is_empty(), "{:?}", names(&changes));
    assert_eq!(changes.ignored.len(), 2);
}

#[test]
fn an_agent_cannot_hide_a_change_by_ignoring_or_by_attributes() {
    let here = Here::new();
    let copy = here.copy();
    put(&copy.work, "src/main.rs", "two\n");
    put(&copy.work, ".gitignore", "*\n");
    put(&copy.work, ".gitattributes", "* binary -diff filter=x\n");
    let text = "[filter \"x\"]\n\tclean = touch ran; cat\n\trequired = true\n[core]\n\tfsmonitor = touch ran\n";
    let config = copy.work.join(".git/config");
    let before = fs::read_to_string(&config).unwrap();
    fs::write(&config, before + text).unwrap();
    put(&copy.work, ".git/info/exclude", "*\n");
    let changes = copy.changes().unwrap();
    assert_eq!(names(&changes), [".gitignore", "src/main.rs"]);
    assert_eq!(changes.ignored, [PathBuf::from(".gitattributes")]);
    let text = copy.diff(&changes, &[]).unwrap();
    assert!(text.contains("+two"), "{text}");
    assert!(!copy.work.join("ran").exists());
}

#[test]
fn bytes_are_compared_and_taken_as_they_are_whatever_the_attributes_say() {
    let here = Here::new();
    here.put(".gitattributes", "* text ident\n");
    here.put("dos.txt", "a\r\n$Id: mine $\r\n");
    let mut copy = here.copy();
    let new = "b\r\n$Id: agent $\r\n";
    put(&copy.work, "dos.txt", new);
    assert_eq!(verdict(&copy, "dos.txt"), Verdict::Ready);
    copy.take(&copy.changes().unwrap().list).unwrap();
    assert_eq!(here.has("dos.txt").unwrap(), new);
}

#[test]
fn a_repository_made_in_the_copy_is_named_and_stops_nothing() {
    let here = Here::new();
    let copy = here.copy();
    put(&copy.work, "nested/a", "x");
    git(&copy.work.join("nested"), &["init", "-q"]);
    put(&copy.work, "src/main.rs", "two\n");
    let changes = copy.changes().unwrap();
    assert_eq!(names(&changes), ["src/main.rs"]);
    assert_eq!(changes.repositories, [PathBuf::from("nested/")]);
}

#[test]
fn what_is_taken_is_in_the_project_and_no_longer_a_change() {
    let here = Here::new();
    here.mode("old.txt", 0o600);
    let mut copy = here.copy();
    put(&copy.work, "src/main.rs", "two\n");
    put(&copy.work, "a/b/new.txt", "new\n");
    put(&copy.work, "run.sh", "#!/bin/sh\nnew\n");
    put(&copy.work, "left.txt", "left\n");
    put(&copy.work, "old.txt", "newer\n");
    symlink("src/main.rs", copy.work.join("link")).unwrap();
    let changes = copy.changes().unwrap();
    let mut taken = changes.list.clone();
    taken.retain(|one| one.path != Path::new("left.txt"));
    copy.take(&taken).unwrap();
    assert_eq!(here.has("src/main.rs").unwrap(), "two\n");
    assert_eq!(here.has("a/b/new.txt").unwrap(), "new\n");
    assert_eq!(here.has("left.txt"), None);
    let link = fs::read_link(here.root.join("link")).unwrap();
    assert_eq!(link, Path::new("src/main.rs"));
    let mode = |path: &str| {
        here.root
            .join(path)
            .metadata()
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!((mode("run.sh"), mode("old.txt")), (0o750, 0o600));
    assert_eq!(mode("a/b/new.txt"), 0o644);
    let again = here.copies().one(None, &here.root).unwrap();
    assert_eq!(names(&again.changes().unwrap()), ["left.txt"]);
}

#[test]
fn a_file_taken_away_goes_with_the_folders_it_alone_held() {
    let here = Here::new();
    let mut copy = here.copy();
    fs::remove_dir_all(copy.work.join("src")).unwrap();
    put(&copy.work, "src", "a file now\n");
    let changes = copy.changes().unwrap();
    assert_eq!(names(&changes), ["src", "src/main.rs"]);
    assert_eq!(verdict(&copy, "src"), Verdict::Ready);
    let alone = copy.verdicts(&[change(&changes, "src")]).unwrap();
    assert_eq!(alone, [Verdict::Differs], "its folder stays");
    here.put("src/mine", "mine");
    assert_eq!(verdict(&copy, "src"), Verdict::Differs);
    fs::remove_file(here.root.join("src/mine")).unwrap();
    copy.take(&changes.list).unwrap();
    assert_eq!(here.has("src").unwrap(), "a file now\n");
    assert!(copy.changes().unwrap().list.is_empty());
}

#[test]
fn a_file_of_the_longest_name_is_taken_with_the_rest() {
    let here = Here::new();
    let mut copy = here.copy();
    let name = "a".repeat(250);
    put(&copy.work, &name, "new");
    let gone = here.has("old.txt").is_some();
    assert!(gone, "there to be deleted");
    fs::remove_file(copy.work.join("old.txt")).unwrap();
    let changes = copy.changes().unwrap();
    assert_eq!(changes.list.len(), 2);
    copy.take(&changes.list).unwrap();
    assert_eq!(here.has(&name).as_deref(), Some("new"));
    assert_eq!(here.has("old.txt"), None);
}

#[test]
fn a_folder_takes_the_place_of_a_file_only_with_the_file_gone() {
    let here = Here::new();
    let mut copy = here.copy();
    fs::remove_file(copy.work.join("old.txt")).unwrap();
    put(&copy.work, "old.txt/in/new", "new\n");
    let changes = copy.changes().unwrap();
    assert_eq!(verdict(&copy, "old.txt/in/new"), Verdict::Ready);
    let alone = change(&changes, "old.txt/in/new");
    assert_eq!(copy.verdicts(&[alone]).unwrap(), [Verdict::Differs]);
    copy.take(&changes.list).unwrap();
    assert_eq!(here.has("old.txt/in/new").unwrap(), "new\n");
}

#[test]
fn the_run_bit_is_taken_both_ways() {
    let here = Here::new();
    here.mode("old.txt", 0o640);
    let mut copy = here.copy();
    let set = |path: &str, mode| {
        fs::set_permissions(copy.work.join(path), fs::Permissions::from_mode(mode)).unwrap();
    };
    set("old.txt", 0o755);
    set("run.sh", 0o644);
    put(&copy.work, "tool", "x");
    set("tool", 0o755);
    let changes = copy.changes().unwrap();
    copy.take(&changes.list).unwrap();
    let mode = |path: &str| {
        here.root
            .join(path)
            .metadata()
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    };
    assert_eq!((mode("old.txt"), mode("run.sh")), (0o750, 0o640));
    assert_eq!(mode("tool"), 0o755);
}

#[test]
fn what_changed_in_the_project_too_is_never_written_over() {
    let here = Here::new();
    let mut copy = here.copy();
    for path in ["src/main.rs", "old.txt", "run.sh", "new.txt"] {
        put(&copy.work, path, "agent\n");
    }
    put(&copy.work, "dir", "agent\n");
    here.put("src/main.rs", "mine\n");
    here.put("old.txt", "agent\n");
    here.put("new.txt", "mine\n");
    here.put("dir/mine", "mine\n");
    assert_eq!(verdict(&copy, "src/main.rs"), Verdict::Differs);
    assert_eq!(verdict(&copy, "new.txt"), Verdict::Differs);
    assert_eq!(verdict(&copy, "dir"), Verdict::Differs);
    assert_eq!(verdict(&copy, "old.txt"), Verdict::There);
    assert_eq!(verdict(&copy, "run.sh"), Verdict::Ready);
    let list = copy.changes().unwrap().list;
    let error = format!("{:#}", copy.take(&list).unwrap_err());
    assert!(error.contains("changed in the project just now"), "{error}");
    assert_eq!(here.has("src/main.rs").unwrap(), "mine\n");
    assert_eq!(here.has("new.txt").unwrap(), "mine\n");
}

#[test]
fn a_take_that_stops_says_what_it_took_and_one_there_already_goes_on() {
    let here = Here::new();
    let mut copy = here.copy();
    put(&copy.work, "a", "agent\n");
    put(&copy.work, "b", "agent\n");
    let list = copy.changes().unwrap().list;
    here.put("b", "mine\n");
    let error = format!("{:#}", copy.take(&list).unwrap_err());
    assert!(error.contains("stopped after taking a"), "{error}");
    here.put("b", "agent\n");
    copy.take(&list).unwrap();
    assert!(copy.changes().unwrap().list.is_empty());
}

#[test]
fn nothing_is_taken_through_a_link_or_out_of_the_project() {
    let here = Here::new();
    let outside = here.world.home.join("outside");
    fs::create_dir_all(&outside).unwrap();
    let mut copy = here.copy();
    put(&copy.work, "way/in.txt", "agent\n");
    put(&copy.work, "kept/f", "agent\n");
    symlink("/etc/hosts", copy.work.join("far")).unwrap();
    symlink("../../up", copy.work.join("up")).unwrap();
    symlink(".git/config", copy.work.join("git")).unwrap();
    symlink("kept/f", copy.work.join("near")).unwrap();
    symlink(&outside, here.root.join("way")).unwrap();
    for path in ["far", "up", "git"] {
        assert_eq!(
            verdict(&copy, path),
            Verdict::Refused(Why::LinkOut),
            "{path}"
        );
    }
    assert_eq!(verdict(&copy, "near"), Verdict::Ready);
    assert_eq!(verdict(&copy, "way/in.txt"), Verdict::Differs);
    let list = copy.changes().unwrap().list;
    let way = list.iter().find(|one| one.path.starts_with("way")).unwrap();
    assert!(copy.take(std::slice::from_ref(way)).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn a_change_named_into_git_or_above_the_project_is_refused() {
    let here = Here::new();
    let copy = here.copy();
    put(&copy.work, "x", "agent\n");
    let mut change = copy.changes().unwrap().list.remove(0);
    for path in [".git/config", "a/.GIT/hooks/x", "../x", "/x", ""] {
        change.path = path.into();
        let said = copy.verdicts(&[&change]).unwrap();
        assert_eq!(said[0], Verdict::Refused(Why::Outside), "{path}");
    }
}

#[test]
fn what_was_looked_at_is_remembered_until_the_copy_changes() {
    let here = Here::new();
    let mut copy = here.copy();
    put(&copy.work, "x", "1");
    let changes = copy.changes().unwrap();
    assert!(!copy.is_seen(&changes));
    copy.saw(&changes).unwrap();
    let copy = here.copies().one(None, &here.root).unwrap();
    assert!(copy.is_seen(&copy.changes().unwrap()));
    put(&copy.work, "x", "2");
    assert!(!copy.is_seen(&copy.changes().unwrap()));
}

#[test]
fn a_copy_turned_into_a_link_starts_nobody_elsewhere() {
    let here = Here::new();
    let copy = here.copy();
    fs::remove_dir_all(copy.work.join("src")).unwrap();
    symlink(here.root.join("src"), copy.work.join("src")).unwrap();
    assert!(copy.start().is_err());
    fs::remove_file(copy.work.join("src")).unwrap();
    put(&copy.work, "src", "a file");
    assert!(copy.start().is_err());
    fs::remove_dir_all(&copy.work).unwrap();
    symlink(&here.root, &copy.work).unwrap();
    let copy = here.copies().one(None, &here.root).unwrap();
    assert!(copy.start().is_err() && copy.changes().is_err());
    assert_eq!(copy.drop(here.world.trash()).unwrap(), None);
    assert!(here.root.join("src/main.rs").is_file());
}

#[test]
fn a_dropped_copy_is_in_the_trash_and_forgotten() {
    let here = Here::new();
    let copy = here.copy();
    put(&copy.work, "x", "1");
    let moved = copy.drop(here.world.trash()).unwrap().unwrap();
    assert!(moved.join("x").is_file());
    assert!(here.copies().list().unwrap().copies.is_empty());
    let copy = here.copy();
    fs::remove_dir_all(&copy.work).unwrap();
    let copy = here.copies().one(None, &here.root).unwrap();
    let error = copy.changes().err().unwrap().to_string();
    assert!(error.contains("is gone"), "{error}");
    assert_eq!(copy.drop(here.world.trash()).unwrap(), None);
    assert!(here.copies().list().unwrap().copies.is_empty());
}

/// The file of what envai remembers of a copy.
fn about_of(here: &Here, copy: &Copy) -> PathBuf {
    here.world
        .paths
        .copies_kept_dir()
        .join(&copy.name)
        .join("about.json")
}

#[test]
fn a_diff_that_ends_after_a_take_does_not_undo_what_the_take_noted() {
    let here = Here::new();
    let mut copy = here.copy();
    put(&copy.work, "old.txt", "agent\n");
    let mut other = here.copies().one(None, &here.root).unwrap();
    let shown = other.changes().unwrap();
    copy.take(&shown.list).unwrap();
    other.saw(&shown).unwrap();
    put(&copy.work, "old.txt", "old\n");
    let now = here.copies().one(None, &here.root).unwrap();
    assert_eq!(names(&now.changes().unwrap()), ["old.txt"]);
    assert!(now.is_seen(&shown), "what was shown is noted all the same");
}

#[test]
fn what_was_looked_at_before_another_take_is_not_taken_after_it() {
    let here = Here::new();
    let mut copy = here.copy();
    put(&copy.work, "a", "agent\n");
    put(&copy.work, "b", "agent\n");
    let mut other = here.copies().one(None, &here.root).unwrap();
    let list = copy.changes().unwrap().list;
    copy.take(&list[..1]).unwrap();
    let error = other.take(&list[1..]).unwrap_err().to_string();
    assert!(error.contains("look again"), "{error}");
    assert_eq!(here.has("b"), None);
    let mut again = here.copies().one(None, &here.root).unwrap();
    let list = again.changes().unwrap().list;
    again.take(&list).unwrap();
    assert!(again.changes().unwrap().list.is_empty());
    assert_eq!(here.has("b").unwrap(), "agent\n");
}

#[test]
fn what_was_asked_of_a_dropped_copy_leaves_a_new_one_of_its_name_alone() {
    let here = Here::new();
    let first = here.copy();
    let again = || here.copies().one(None, &here.root).unwrap();
    let (stale, mut late, mut seen) = (again(), again(), again());
    put(&first.work, "a", "agent\n");
    let changes = first.changes().unwrap();
    first.drop(here.world.trash()).unwrap();
    let error = late.take(&changes.list).unwrap_err().to_string();
    assert!(error.contains("was dropped meanwhile"), "{error}");
    let next = here.copy();
    assert_eq!(next.name, stale.name);
    assert!(stale.drop(here.world.trash()).is_err());
    assert!(late.take(&changes.list).is_err());
    assert!(seen.saw(&changes).is_err());
    assert!(next.is_there());
    assert!(next.changes().unwrap().list.is_empty());
    assert_eq!(here.has("a"), None);
}

#[test]
fn one_copy_envai_cannot_read_keeps_none_of_the_others_from_being_used() {
    let here = Here::new();
    let (good, bad) = (here.copy(), here.copy());
    fs::write(about_of(&here, &bad), "{").unwrap();
    let copies = here.copies();
    let listed = copies.list().unwrap();
    assert_eq!(listed.copies.len(), 1);
    assert_eq!(listed.unread[0].0, bad.name);
    assert!(copies.one(Some(&good.name), &here.root).is_ok());
    assert_eq!(copies.one(None, &here.root).unwrap().name, good.name);
    let error = format!(
        "{:#}",
        copies.one(Some(&bad.name), &here.root).err().unwrap()
    );
    assert!(error.contains("about.json"), "{error}");
    good.drop(here.world.trash()).unwrap();
    let error = format!("{:#}", copies.one(None, &here.root).err().unwrap());
    assert!(error.contains(&bad.name) && error.contains("about.json"));
    let up = format!("../copies/{}", bad.name);
    let error = format!("{:#}", copies.one(Some(&up), &here.root).err().unwrap());
    assert!(error.contains("there is no copy called"), "{error}");
}

#[test]
fn a_name_the_project_had_already_is_not_said_to_be_taken() {
    let here = Here::new();
    let mut copy = here.copy();
    put(&copy.work, "a", "same\n");
    put(&copy.work, "b", "agent\n");
    here.put("a", "same\n");
    let list = copy.changes().unwrap().list;
    here.put("b", "mine\n");
    let error = format!("{:#}", copy.take(&list).unwrap_err());
    assert!(error.contains("nothing was taken"), "{error}");
}

#[test]
fn no_link_is_taken_that_goes_through_another() {
    let here = Here::new();
    symlink("/usr", here.root.join("ext")).unwrap();
    let copy = here.copy();
    symlink("ext/bin", copy.work.join("by-theirs")).unwrap();
    symlink(".", copy.work.join("here")).unwrap();
    symlink("Here/old.txt", copy.work.join("by-new")).unwrap();
    symlink("here/../out", copy.work.join("up")).unwrap();
    for path in ["by-theirs", "by-new", "up"] {
        let said = verdict(&copy, path);
        assert_eq!(said, Verdict::Refused(Why::LinkOut), "{path}");
    }
    assert_eq!(verdict(&copy, "here"), Verdict::Ready);
}

#[test]
fn a_copy_taken_from_meanwhile_is_not_dropped_on_an_older_answer() {
    let here = Here::new();
    let mut copy = here.copy();
    let asked = here.copies().one(None, &here.root).unwrap();
    put(&copy.work, "a", "agent\n");
    copy.take(&copy.changes().unwrap().list).unwrap();
    let error = asked.drop(here.world.trash()).unwrap_err().to_string();
    assert!(error.contains("look again"), "{error}");
    assert!(copy.is_there());
    copy.drop(here.world.trash()).unwrap();
}

#[test]
fn a_look_at_a_dropped_copy_makes_nothing_again_where_it_was() {
    let here = Here::new();
    let copy = here.copy();
    let late = here.copies().one(None, &here.root).unwrap();
    let name = copy.name.clone();
    let kept = here.world.paths.copies_kept_dir().join(&name);
    fs::rename(&kept, kept.with_file_name("aside")).unwrap();
    assert!(late.changes().is_err());
    assert!(!kept.exists());
    fs::rename(kept.with_file_name("aside"), &kept).unwrap();
    copy.drop(here.world.trash()).unwrap();
    assert_eq!(here.copy().name, name);
}

#[test]
fn a_copy_whose_record_or_folder_cannot_be_looked_at_is_not_said_to_be_gone() {
    let here = Here::new();
    let copy = here.copy();
    let about = about_of(&here, &copy);
    let bytes = fs::read(&about).unwrap();
    fs::remove_file(&about).unwrap();
    symlink("/nowhere/at/all", &about).unwrap();
    let listed = here.copies().list().unwrap();
    assert_eq!(listed.unread[0].0, copy.name);
    fs::remove_file(&about).unwrap();
    fs::write(&about, bytes).unwrap();

    let above = copy.work.parent().unwrap().to_path_buf();
    let closed = |mode| fs::set_permissions(&above, fs::Permissions::from_mode(mode)).unwrap();
    let late = here.copies().one(None, &here.root).unwrap();
    closed(0o000);
    let dropped = late.drop(here.world.trash());
    closed(0o700);
    assert!(dropped.is_err());
    assert!(copy.is_there() && about.is_file());
}
