use std::fs;

use super::*;

struct Project {
    dir: tempfile::TempDir,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("app")).unwrap();
        Self { dir }
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("app")
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config")
    }

    fn write(&self, name: &str, text: &str) {
        let file = self.root().join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn now_short(&self, listed: &[&str], short: Option<Short>) -> Now {
        let paths = listed.iter().map(|name| self.root().join(name)).collect();
        now(&self.root(), |_| Listed { paths, short })
    }

    fn now(&self, listed: &[&str]) -> Now {
        self.now_short(listed, None)
    }

    fn keep(&self, listed: &[&str]) {
        self.now(listed).keep(&self.config()).unwrap();
    }

    fn changed(&self, listed: &[&str]) -> Vec<(String, bool)> {
        match self.now(listed).since(&self.config()) {
            Since::Changed(told) => told
                .into_iter()
                .map(|told| (told.file.to_string_lossy().into_owned(), told.is_new))
                .collect(),
            Since::Unknown { .. } => panic!("nothing kept"),
        }
    }
}

#[test]
fn a_file_is_told_by_its_name_in_any_folder_and_case() {
    let role = |path: &str| role_of(Path::new(path));
    assert_eq!(role("conftest.py"), Some(Role::Tests));
    assert_eq!(role("a/b/conftest.py"), Some(Role::Tests));
    assert_eq!(role("a/Package.json"), Some(Role::Installs));
    assert_eq!(role("my-conftest.py"), None);
    assert_eq!(role("jest.config.mjs"), Some(Role::Tests));
    assert_eq!(role("a/jest.config.ts"), Some(Role::Tests));
    assert_eq!(role("a/jest.config.d/x"), None);
    assert_eq!(role(".github/workflows/ci.yml"), Some(Role::Pipelines));
    assert_eq!(role("a/.github/workflows/ci.yml"), Some(Role::Pipelines));
    assert_eq!(role("x.github/workflows/ci.yml"), None);
    assert_eq!(role(".github/workflows/old/ci.yml"), None);
    assert_eq!(role("a/.cargo/config.toml"), Some(Role::Builds));
    assert_eq!(role("config.toml"), None);
    assert_eq!(role("Cargo.lock"), Some(Role::Sources));
    assert_eq!(role("README.md"), None);
}

#[test]
fn nothing_kept_is_unknown_and_then_only_a_change_is_told() {
    let p = Project::new();
    p.write("conftest.py", "a");
    p.write("sub/Makefile", "a");
    let files = ["conftest.py", "sub/Makefile"];
    assert_eq!(
        p.now(&files).since(&p.config()),
        Since::Unknown { files: 2 }
    );
    p.keep(&files);
    assert_eq!(p.changed(&files), []);
    p.write("sub/Makefile", "b");
    let told = [("sub/Makefile".to_string(), false)];
    assert_eq!(p.changed(&files), told);
    assert_eq!(p.changed(&files), told, "until it is kept");
    p.keep(&files);
    assert_eq!(p.changed(&files), []);
}

#[test]
fn the_same_bytes_under_another_name_are_new() {
    let p = Project::new();
    p.write("conftest.py", "a");
    p.keep(&["conftest.py"]);
    p.write("sub/conftest.py", "a");
    let files = ["conftest.py", "sub/conftest.py"];
    assert_eq!(p.changed(&files), [("sub/conftest.py".into(), true)]);
}

#[test]
fn a_file_gone_and_back_is_new_but_one_not_listed_is_kept() {
    let p = Project::new();
    p.write("sub/conftest.py", "a");
    p.keep(&["sub/conftest.py"]);
    let late = || Some(Short::Most(1));
    p.now_short(&[], late()).keep(&p.config()).unwrap();
    assert_eq!(p.changed(&["sub/conftest.py"]), [], "git stopped short");
    p.keep(&[]);
    assert_eq!(
        p.changed(&["sub/conftest.py"]),
        [("sub/conftest.py".into(), true)]
    );
}

#[test]
fn a_file_of_the_folder_itself_is_found_where_git_ignores_it() {
    let p = Project::new();
    p.keep(&[]);
    p.write(".envrc", "a");
    p.write("notes.txt", "a");
    assert_eq!(p.changed(&["notes.txt"]), [(".envrc".into(), true)]);
}

#[test]
fn what_cannot_be_read_is_told_once_and_again_when_it_can() {
    let p = Project::new();
    fs::create_dir(p.root().join("Makefile")).unwrap();
    p.keep(&[]);
    assert_eq!(p.changed(&[]), []);
    fs::remove_dir(p.root().join("Makefile")).unwrap();
    p.write("Makefile", "");
    assert_eq!(p.changed(&[]).len(), 1, "an empty one is not an unread one");
}

#[test]
fn a_file_too_large_is_not_read() {
    let p = Project::new();
    p.write("Makefile", "a");
    let mut opening = fs::File::options();
    let file = opening.write(true).open(p.root().join("Makefile")).unwrap();
    file.set_len(LARGEST).unwrap();
    assert_ne!(p.now(&[]).files["Makefile"], UNREAD);
    file.set_len(LARGEST + 1).unwrap();
    assert_eq!(p.now(&[]).files["Makefile"], UNREAD);
}

#[test]
fn projects_stand_apart_and_one_gone_is_forgotten() {
    let (p, other) = (Project::new(), Project::new());
    p.write("conftest.py", "a");
    p.keep(&["conftest.py"]);
    other.write("conftest.py", "a");
    let of_other = other.now(&["conftest.py"]);
    assert_eq!(of_other.since(&p.config()), Since::Unknown { files: 1 });
    of_other.keep(&p.config()).unwrap();
    fs::remove_dir_all(other.root()).unwrap();
    p.write("conftest.py", "b");
    p.keep(&["conftest.py"]);
    let kept: BTreeMap<String, Digests> = store::load(&p.config(), FILE);
    assert_eq!(kept.len(), 1);
}

#[test]
fn what_did_not_change_is_not_written_again() {
    let p = Project::new();
    p.write("conftest.py", "a");
    p.keep(&["conftest.py"]);
    let file = store::file(&p.config(), FILE);
    let spaced = fs::read_to_string(&file).unwrap() + "\n ";
    fs::write(&file, &spaced).unwrap();
    p.keep(&["conftest.py"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), spaced);
}

#[test]
fn a_file_led_out_of_the_project_is_told_by_its_name_in_it() {
    let p = Project::new();
    fs::write(p.dir.path().join("away"), "a").unwrap();
    std::os::unix::fs::symlink("../away", p.root().join("conftest.py")).unwrap();
    p.keep(&["conftest.py"]);
    fs::write(p.dir.path().join("away"), "b").unwrap();
    assert_eq!(p.changed(&["conftest.py"]), [("conftest.py".into(), false)]);
}
