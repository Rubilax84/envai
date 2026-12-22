use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use envai::core::os::Os;
use envai::core::upgrade::asset;

const PIPELINE: &str = include_str!("../.gitlab-ci.yml");

fn publish() -> (&'static str, &'static str) {
    let job = PIPELINE.split("\npublish:\n").nth(1).unwrap();
    job.split_once("\n  release:\n").unwrap()
}

/// What stands under `release:` becomes part of a shell line, where a tag's
/// own words would be run.
#[test]
fn the_text_of_a_tag_is_never_put_into_a_shell_line() {
    let (_, release) = publish();
    assert!(release.contains("\n    description: release-note.md\n"));
    for variable in ["CI_COMMIT_TAG_MESSAGE", "CI_COMMIT_MESSAGE"] {
        assert!(!release.contains(variable), "{variable}");
    }
}

#[test]
fn a_note_is_published_as_it_was_written() {
    let (job, _) = publish();
    let line = job
        .lines()
        .find_map(|line| line.strip_prefix("    - "))
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let note = "Hides `env` and $(touch ran) and \"$HOME\".\n\n- 'one' %s \\n";
    assert!(
        Command::new("sh")
            .args(["-c", line])
            .env("CI_COMMIT_TAG_MESSAGE", note)
            .current_dir(folder.path())
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("release-note.md")).unwrap(),
        format!("{note}\n")
    );
    assert!(!folder.path().join("ran").exists());
}

/// What envai upgrades from and install.sh installs is what a release
/// builds, checks, uploads and links, file by file.
#[test]
fn every_file_a_computer_takes_is_built_and_published() {
    let built = include_str!("../scripts/build-release.sh");
    let installer = include_str!("../install.sh");
    let mac_upload = include_str!("../scripts/publish-macos.sh");
    let upload = PIPELINE.split("\nupload:\n").nth(1).unwrap();
    let upload = upload.split("\npublish:\n").next().unwrap();
    let words = |line: &str| -> Vec<String> {
        let line = upload
            .lines()
            .find(|l| l.trim_start().starts_with(line))
            .unwrap();
        line.split_whitespace().map(String::from).collect()
    };
    let (_, release) = publish();
    for (os, arch) in [
        (Os::Mac, "aarch64"),
        (Os::Mac, "x86_64"),
        (Os::Linux, "x86_64"),
        (Os::Linux, "aarch64"),
    ] {
        let file = asset(os, arch).unwrap();
        let named = format!("\"$NAME-{}\"", file.strip_prefix("envai-").unwrap());
        assert!(installer.contains(&named), "{file}");
        let sum = format!("{file}.sha256");
        if os == Os::Mac {
            // Built and uploaded on a Mac: it links Core ML, which GitLab's
            // Linux runner lacks.
            assert!(built.contains("-output \"$OUT/$NAME-macos\""), "{file}");
            assert!(
                mac_upload.contains(&format!("for each in {file} {sum}")),
                "{file}"
            );
            assert_linked(release, file, &sum);
            continue;
        }
        let builds = |line: &str| line.trim_start().starts_with("build ") && line.ends_with(&named);
        assert!(built.lines().any(builds), "{file}");
        assert!(words("- cd target/dist").contains(&sum), "{file}");
        assert!(
            words("for file in")
                .iter()
                .any(|word| word.trim_end_matches(';') == file),
            "{file}"
        );
        assert_linked(release, file, &sum);
    }
}

/// The release links a file and its checksum to the package they are uploaded to.
fn assert_linked(release: &str, file: &str, sum: &str) {
    for each in [file, sum] {
        let link = format!(
            "- name: {each}\n          url: $PACKAGE/{each}\n          filepath: /{each}\n"
        );
        assert!(release.contains(&link), "{each}");
    }
}

/// A repository at the tag v1.2.3 with a Mac build in it, and a `cargo` and a
/// `glab` that only write down what they were asked.
struct Publishing {
    dir: tempfile::TempDir,
}

const CLIPPY: &str = "cargo clippy --workspace --locked --all-targets -- -D warnings";
const TESTS: &str = "cargo test --workspace --locked";

impl Publishing {
    fn new() -> Self {
        let this = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        let repo = this.repo();
        for folder in ["repo/scripts", "repo/target/dist", "bin"] {
            fs::create_dir_all(this.dir.path().join(folder)).unwrap();
        }
        let script = include_str!("../scripts/publish-macos.sh");
        fs::write(repo.join("scripts/publish-macos.sh"), script).unwrap();
        fs::write(repo.join("Cargo.toml"), "version = \"1.2.3\"\n").unwrap();
        fs::write(repo.join(".gitignore"), "target\n").unwrap();
        fs::write(repo.join("target/dist/envai-macos"), "built").unwrap();
        this.sh("cd target/dist && shasum -a 256 envai-macos >envai-macos.sha256");
        let asked = "#!/bin/sh\necho \"${0##*/} $*\" >>\"$ASKED\"\n";
        let cargo = format!("{asked}[ \"$1\" != \"$FAILS\" ]\n");
        for (name, text) in [("cargo", cargo.as_str()), ("glab", asked)] {
            fs::write(this.dir.path().join("bin").join(name), text).unwrap();
        }
        this.sh("chmod +x ../bin/*");
        this.sh("git init -q && git add . && git commit -qm one && git tag -a v1.2.3 -m note");
        this
    }

    fn repo(&self) -> PathBuf {
        self.dir.path().join("repo")
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        let bin = self.dir.path().join("bin");
        let path = std::env::var("PATH").unwrap();
        command
            .current_dir(self.repo())
            .env("PATH", format!("{}:{path}", bin.display()))
            .env("ASKED", self.dir.path().join("asked"))
            .env("HOME", self.dir.path())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for who in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{who}_NAME"), "T")
                .env(format!("GIT_{who}_EMAIL"), "t@example.com");
        }
        command
    }

    fn sh(&self, line: &str) {
        let status = self.command("sh").args(["-c", line]).status().unwrap();
        assert!(status.success(), "{line}");
    }

    /// Publishes `tag` while cargo's `fails` command fails.
    fn publish(&self, tag: &str, fails: &str) -> Output {
        self.command("sh")
            .args(["scripts/publish-macos.sh", tag])
            .env("FAILS", fails)
            .output()
            .unwrap()
    }

    /// What cargo and glab were asked, in order.
    fn asked(&self) -> Vec<String> {
        let asked = fs::read_to_string(self.dir.path().join("asked")).unwrap_or_default();
        asked.lines().map(String::from).collect()
    }
}

#[test]
fn the_mac_program_is_uploaded_once_clippy_and_the_tests_pass() {
    let publishing = Publishing::new();
    let done = publishing.publish("v1.2.3", "");
    assert!(done.status.success(), "{done:?}");
    let upload = |file: &str| {
        let package = "projects/dryaglin.andrei%2Fenvai/packages/generic/envai/v1.2.3";
        format!("glab api -X PUT {package}/{file} --input {file}")
    };
    let uploads = [upload("envai-macos"), upload("envai-macos.sha256")];
    let expected = [&[CLIPPY.into(), TESTS.into()], &uploads[..]].concat();
    assert_eq!(publishing.asked(), expected);
}

#[test]
fn nothing_is_uploaded_where_clippy_or_a_test_fails() {
    for (fails, asked) in [("clippy", &[CLIPPY][..]), ("test", &[CLIPPY, TESTS])] {
        let publishing = Publishing::new();
        assert!(!publishing.publish("v1.2.3", fails).status.success());
        assert_eq!(publishing.asked(), asked, "{fails}");
    }
}

/// Each is told before the tests, which take minutes.
#[test]
fn what_is_not_the_tagged_build_is_neither_tested_nor_uploaded() {
    let refused = |spoil: &str, tag: &str, why: &str| {
        let publishing = Publishing::new();
        publishing.sh(spoil);
        let done = publishing.publish(tag, "");
        assert!(!done.status.success(), "{spoil}");
        let said = [done.stdout, done.stderr].concat();
        let said = String::from_utf8_lossy(&said);
        assert!(said.contains(why), "{spoil}: {said}");
        assert_eq!(publishing.asked(), [""; 0], "{spoil}");
    };
    refused("true", "v1.2.4", "v1.2.4 is not the version in Cargo.toml");
    let other = "check out v1.2.3, with nothing changed, first";
    refused("echo >>Cargo.toml", "v1.2.3", other);
    refused("touch new", "v1.2.3", other);
    refused("git commit -q --allow-empty -m two", "v1.2.3", other);
    refused("git tag -d v1.2.3", "v1.2.3", other);
    refused(
        "echo >>target/dist/envai-macos",
        "v1.2.3",
        "envai-macos: FAILED",
    );
}
