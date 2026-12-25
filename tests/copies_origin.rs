//! Whose commits a copy holds: those of the project it was made from, also
//! where git keeps them in another folder, and of no repository that knows
//! nothing of the project.
mod support;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use envai::core::agent::AgentKind;
use envai::core::copies::{Copies, Copy, Order};
use support::{World, git};

/// A project, and beside it another repository of the person's.
struct Two {
    world: World,
    root: PathBuf,
    other: PathBuf,
}

/// What git in `root` answers.
fn asked(root: &Path, args: &[&str]) -> String {
    let said = std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .unwrap();
    String::from_utf8(said.stdout).unwrap()
}

const OF_OTHER: &str = "of the other";

fn commit(root: &Path, what: &str) {
    fs::write(root.join("file.txt"), what).unwrap();
    git(root, &["add", "."]);
    let who = ["-c", "user.name=a", "-c", "user.email=a@example.com"];
    git(root, &[&who[..], &["commit", "-qm", what]].concat());
}

fn repository(root: &Path, what: &str) {
    fs::create_dir_all(root).unwrap();
    git(root, &["init", "-q", "-b", "main"]);
    commit(root, what);
}

impl Two {
    fn new() -> Self {
        let world = World::new();
        let root = world.root().canonicalize().unwrap();
        let other = root.with_file_name("other");
        repository(&root, "of the project");
        repository(&other, OF_OTHER);
        Self { world, root, other }
    }

    fn make(&self, project: &Path) -> anyhow::Result<Copy> {
        let env = [
            ("PATH".into(), "/usr/bin:/bin".into()),
            ("HOME".into(), self.world.home.clone().into()),
        ];
        let order = Order {
            project: project.into(),
            inside: PathBuf::new(),
            agent: AgentKind::Codex,
            profile: "codex".into(),
            sealed: false,
        };
        Ok(Copies::of(&self.world.paths, env).make(order)?.0)
    }

    /// What the commits of a copy of `project` say.
    fn copied(&self, project: &Path) -> String {
        let copy = self.make(project).unwrap();
        asked(&copy.work, &["log", "--format=%s"])
    }

    /// Why no copy of the project was made. Nothing at all was.
    fn refused(&self, case: &str) -> String {
        let made = self.make(&self.root);
        let error = match made {
            Ok(copy) => panic!("{case}: {}", asked(&copy.work, &["log", "--format=%s"])),
            Err(error) => format!("{error:#}"),
        };
        let paths = &self.world.paths;
        for dir in [&paths.copies_dir, &paths.copies_kept_dir()] {
            assert!(!dir.exists(), "{case}: something was made");
        }
        error
    }

    fn without_git(&self) -> PathBuf {
        let dot_git = self.root.join(".git");
        fs::rename(&dot_git, self.root.with_file_name("was")).unwrap();
        dot_git
    }
}

/// Every way a project's `.git` can lead to a repository that does not know
/// it: by its file, as a link, as a worktree's or a submodule's would.
#[test]
fn no_commits_come_from_a_repository_that_does_not_know_the_project() {
    type Plant = fn(&Two);
    let plants: [(&str, Plant); 6] = [
        ("a file", |two| {
            let said = format!("gitdir: {}\n", two.other.join(".git").display());
            fs::write(two.without_git(), said).unwrap();
        }),
        ("a link", |two| {
            symlink(two.other.join(".git"), two.without_git()).unwrap();
        }),
        ("commondir", |two| {
            let said = two.other.join(".git").display().to_string();
            fs::write(two.root.join(".git/commondir"), said).unwrap();
        }),
        ("the worktree of another folder", |two| {
            git(&two.other, &["worktree", "add", "-q", "../wt"]);
            let listing = two.other.join(".git/worktrees/wt");
            let said = format!("gitdir: {}\n", listing.display());
            fs::write(two.without_git(), said).unwrap();
        }),
        ("a listing of the project's own making", |two| {
            let dot_git = two.without_git();
            let listing = two.root.join("tools/worktrees/x");
            fs::create_dir_all(&listing).unwrap();
            let said = |path: &Path| format!("{}\n", path.display());
            fs::write(listing.join("HEAD"), "ref: refs/heads/main\n").unwrap();
            fs::write(listing.join("commondir"), said(&two.other.join(".git"))).unwrap();
            fs::write(listing.join("gitdir"), said(&dot_git)).unwrap();
            fs::write(dot_git, format!("gitdir: {}", said(&listing))).unwrap();
        }),
        ("a submodule's folder with another common one", |two| {
            let dot_git = two.without_git();
            let kept = two.root.join("tools");
            fs::create_dir_all(&kept).unwrap();
            fs::write(kept.join("HEAD"), "ref: refs/heads/main\n").unwrap();
            fs::write(kept.join("config"), "[core]\n\tworktree = ..\n").unwrap();
            let common = two.other.join(".git").display().to_string();
            fs::write(kept.join("commondir"), common).unwrap();
            fs::write(dot_git, "gitdir: tools\n").unwrap();
        }),
    ];
    for (case, plant) in plants {
        let two = Two::new();
        plant(&two);
        let error = two.refused(case);
        let other = two.other.display().to_string();
        assert!(error.contains(&other), "{case}: {error}");
        assert!(error.contains("git clone"), "{case}: {error}");
    }
}

/// git reads the name of the folder to its last blank, and so must who
/// checks it: another folder may bear the name without the blank.
#[test]
fn a_git_folder_is_told_by_its_whole_name() {
    let two = Two::new();
    let dot_git = two.without_git();
    let own = two.root.join("own");
    fs::rename(two.root.with_file_name("was"), &own).unwrap();
    git(&own, &["config", "core.worktree", ".."]);
    let used = two.root.join("own ");
    git(&two.root, &["init", "-q", "--bare", "own "]);
    fs::remove_dir_all(used.join("objects")).unwrap();
    symlink(two.other.join(".git/objects"), used.join("objects")).unwrap();
    let head = asked(&two.other, &["rev-parse", "HEAD"]);
    fs::write(used.join("HEAD"), head).unwrap();
    fs::write(dot_git, "gitdir: own \n").unwrap();
    assert!(two.refused("a blank").contains("/own ,"));
}

/// `git init --separate-git-dir` leaves no word of the folder where the
/// commits are, so nothing tells it from a planted file.
#[test]
fn a_git_folder_moved_away_is_refused_with_what_to_do() {
    let two = Two::new();
    let moved = two.root.with_file_name("moved.git");
    let to = format!("--separate-git-dir={}", moved.display());
    git(&two.root, &["init", "-q", &to]);
    let error = two.refused("separate");
    assert!(error.contains(&moved.display().to_string()), "{error}");
    assert!(error.contains("--separate-git-dir"), "{error}");
}

#[test]
fn objects_borrowed_from_another_repository_are_refused() {
    type Borrow = fn(&Path, &Path);
    let head = |two: &Two| asked(&two.other, &["rev-parse", "HEAD"]).trim().to_owned();
    let borrows: [(&str, Borrow); 4] = [
        ("info/alternates", |own, other| {
            fs::create_dir_all(own.join("info")).unwrap();
            let said = format!("# mine\n{}\n", other.display());
            fs::write(own.join("info/alternates"), said).unwrap();
        }),
        ("objects", |own, other| {
            fs::remove_dir_all(own).unwrap();
            symlink(other, own).unwrap();
        }),
        ("pack", |own, other| {
            fs::remove_dir_all(own.join("pack")).unwrap();
            symlink(other.join("pack"), own.join("pack")).unwrap();
        }),
        ("/pack/pack-", |own, other| {
            for pack in fs::read_dir(other.join("pack")).unwrap() {
                let pack = pack.unwrap();
                symlink(pack.path(), own.join("pack").join(pack.file_name())).unwrap();
            }
        }),
    ];
    for (case, borrow) in borrows {
        let two = Two::new();
        git(&two.other, &["repack", "-qad"]);
        let own = two.root.join(".git/objects");
        borrow(&own, &two.other.join(".git/objects"));
        let main = two.root.join(".git/refs/heads/main");
        fs::write(main, format!("{}\n", head(&two))).unwrap();
        let error = two.refused(case);
        assert!(error.contains(case), "{case}: {error}");
        assert!(
            error.contains("git repack") || error.contains("git clone"),
            "{error}"
        );
    }
}

#[test]
fn a_list_of_alternates_that_names_none_stops_nothing() {
    let two = Two::new();
    let list = two.root.join(".git/objects/info/alternates");
    fs::create_dir_all(list.parent().unwrap()).unwrap();
    fs::write(&list, "\n# none\n").unwrap();
    assert_eq!(two.copied(&two.root), "of the project\n");
}

#[test]
fn a_worktree_is_copied_with_its_own_commits() {
    for form in [
        &["worktree", "add", "-q"][..],
        &["worktree", "add", "-q", "--relative-paths"],
    ] {
        let two = Two::new();
        let linked = two.root.with_file_name("linked");
        let args = [form, &["-b", "side", "../linked"]].concat();
        // Not every git knows of relative ones.
        let made = std::process::Command::new("git")
            .args(args)
            .current_dir(&two.root)
            .output();
        if !made.unwrap().status.success() {
            assert!(form.len() > 3);
            continue;
        }
        commit(&linked, "of the worktree");
        assert_eq!(two.copied(&linked), "of the worktree\nof the project\n");
    }
}

/// Also one in a worktree, a worktree of one, and one whose settings git
/// moved to a file of their own.
#[test]
fn a_submodule_is_copied_with_its_own_commits() {
    let two = Two::new();
    let local = ["-c", "protocol.file.allow=always"];
    let add = ["submodule", "--quiet", "add", "../other", "lib"];
    git(&two.root, &[&local[..], &add].concat());
    commit(&two.root, "with a submodule");
    let lib = two.root.join("lib");
    assert_eq!(two.copied(&lib), format!("{OF_OTHER}\n"));

    git(&two.root, &["worktree", "add", "-q", "../linked"]);
    let linked = two.root.with_file_name("linked");
    let update = ["submodule", "--quiet", "update", "--init"];
    git(&linked, &[&local[..], &update].concat());
    assert_eq!(two.copied(&linked.join("lib")), format!("{OF_OTHER}\n"));

    git(&lib, &["worktree", "add", "-q", "../../of-lib"]);
    let of_lib = two.root.with_file_name("of-lib");
    assert_eq!(two.copied(&of_lib), format!("{OF_OTHER}\n"));

    let kept = two.root.join(".git/modules/lib");
    let config = fs::read_to_string(kept.join("config")).unwrap();
    git(&lib, &["config", "extensions.worktreeConfig", "true"]);
    git(&lib, &["config", "--unset", "core.worktree"]);
    fs::write(
        kept.join("config.worktree"),
        "[core]\n\tworktree = ../../../lib\n",
    )
    .unwrap();
    assert!(config.contains("worktree = ../../../lib"));
    assert_eq!(two.copied(&lib), format!("{OF_OTHER}\n"));
}

/// What cannot be read tells nothing of whose the commits are.
#[test]
fn a_git_folder_or_list_that_cannot_be_read_makes_no_copy() {
    let two = Two::new();
    fs::create_dir_all(two.root.join(".git/objects/info/alternates")).unwrap();
    assert!(two.refused("a folder for a list").contains("alternates"));

    let two = Two::new();
    fs::write(two.without_git(), "nothing git knows\n").unwrap();
    assert!(two.refused("no git folder").contains("git could not"));
}
