//! `scripts/sign-release.sh`: the release key signs only what the tag's own
//! build made, whatever the package registry holds by then.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const FILES: [&str; 3] = ["envai-macos", "envai-linux-x64", "envai-linux-arm64"];
const PROJECT: &str = "projects/dryaglin.andrei%2Fenvai";

/// Answers from files of `$SERVED` named by the address with `/` as `_`, and
/// writes down what it is given.
const GLAB: &str = r#"#!/bin/sh
if [ "$2" = -X ]; then
  echo "$4" >>"$SERVED/../uploaded"
else
  cat "$SERVED/$(printf %s "$2" | tr / _)"
fi
"#;
/// Makes the file named after `--output`.
const GPG: &str = r#"#!/bin/sh
while [ $# -gt 0 ]; do
  [ "$1" != --output ] || echo signature >"$2"
  shift
done
"#;

/// A repository at the tag v1.2.3, and a GitLab that holds its builds.
struct Signing {
    dir: tempfile::TempDir,
    commit: String,
}

impl Signing {
    fn new() -> Self {
        let mut this = Self {
            dir: tempfile::tempdir().unwrap(),
            commit: String::new(),
        };
        for folder in ["repo/scripts", "repo/target/dist", "bin", "served"] {
            fs::create_dir_all(this.at(folder)).unwrap();
        }
        for (name, text) in [
            (
                "sign-release.sh",
                include_str!("../scripts/sign-release.sh"),
            ),
            ("ci-built.sh", include_str!("../scripts/ci-built.sh")),
        ] {
            fs::write(this.at("repo/scripts").join(name), text).unwrap();
        }
        fs::write(this.at("repo/Cargo.toml"), "version = \"1.2.3\"\n").unwrap();
        fs::write(this.at("repo/.gitignore"), "target\n").unwrap();
        fs::write(this.at("bin/glab"), GLAB).unwrap();
        fs::write(this.at("bin/gpg"), GPG).unwrap();
        this.sh("chmod +x ../bin/* scripts/*");
        this.sh("git init -q && git add . && git commit -qm one && git tag -a v1.2.3 -m note");
        this.commit = this.sh("git rev-parse HEAD").trim().to_owned();
        for file in FILES {
            this.publish(file, "built");
            let sum = this.served(&format!("packages/generic/envai/v1.2.3/{file}.sha256"));
            let kept = match file {
                "envai-macos" => this.at("repo/target/dist/envai-macos.sha256"),
                _ => this.served(&format!("jobs/7/artifacts/target/dist/{file}.sha256")),
            };
            fs::copy(sum, kept).unwrap();
        }
        let pipelines = format!("pipelines?scope=tags&ref=v1.2.3&sha={}", this.commit);
        fs::write(this.served(&pipelines), r#"[{"id": 5}]"#).unwrap();
        this.job(true, "v1.2.3", &this.commit, "success");
        this
    }

    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    fn served(&self, address: &str) -> PathBuf {
        let name = format!("{PROJECT}/{address}").replace('/', "_");
        self.at("served").join(name)
    }

    /// Puts `file` and its true checksum into the package registry.
    fn publish(&self, file: &str, holds: &str) {
        let package = |name: &str| self.served(&format!("packages/generic/envai/v1.2.3/{name}"));
        fs::write(package(file), holds).unwrap();
        fs::write(self.at("repo/target").join(file), holds).unwrap();
        let sum = self.sh(&format!("cd target && shasum -a 256 {file}"));
        fs::write(package(&format!("{file}.sha256")), sum).unwrap();
    }

    /// The one build job there is, after another one of the pipeline.
    fn job(&self, tag: bool, of: &str, commit: &str, status: &str) {
        let job = |id: u8, name: &str| {
            format!(
                r#"{{"id": {id}, "name": "{name}", "tag": {tag}, "ref": "{of}", "status": "{status}", "commit": {{"id": "{commit}"}}}}"#
            )
        };
        let jobs = format!("[{}, {}]", job(6, "check"), job(7, "build"));
        fs::write(self.served("pipelines/5/jobs?per_page=100"), jobs).unwrap();
    }

    fn command(&self) -> Command {
        let mut command = Command::new("sh");
        let path = std::env::var("PATH").unwrap();
        command
            .current_dir(self.at("repo"))
            .env("PATH", format!("{}:{path}", self.at("bin").display()))
            .env("SERVED", self.at("served"))
            .env("ENVAI_SIGNING_KEY", "KEY")
            .env("HOME", self.dir.path())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for who in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{who}_NAME"), "T")
                .env(format!("GIT_{who}_EMAIL"), "t@example.com");
        }
        command
    }

    fn sh(&self, line: &str) -> String {
        let done = self.command().args(["-c", line]).output().unwrap();
        assert!(done.status.success(), "{line}: {done:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    fn sign(&self) -> Output {
        let script = ["scripts/sign-release.sh", "v1.2.3"];
        self.command().args(script).output().unwrap()
    }

    fn uploaded(&self) -> String {
        fs::read_to_string(self.at("uploaded")).unwrap_or_default()
    }

    fn assert_refused(&self, why: &str) {
        let done = self.sign();
        assert!(!done.status.success(), "{why}: {done:?}");
        assert_eq!(self.uploaded(), "", "{why}: nothing is signed");
    }
}

#[test]
fn what_the_tag_built_is_signed() {
    let signing = Signing::new();
    let done = signing.sign();
    assert!(done.status.success(), "{done:?}");
    let package = format!("{PROJECT}/packages/generic/envai/v1.2.3");
    let expected: String = FILES
        .iter()
        .map(|file| format!("{package}/{file}.sha256.asc\n"))
        .collect();
    assert_eq!(signing.uploaded(), expected);
}

#[test]
fn nothing_is_signed_when_one_file_was_exchanged_since_it_was_built() {
    for file in FILES {
        let signing = Signing::new();
        signing.publish(file, "another program");
        signing.assert_refused(file);
    }
}

#[test]
fn only_a_finished_build_of_the_tag_at_this_commit_counts() {
    let signing = Signing::new();
    let commit = signing.commit.as_str();
    let other = "0".repeat(40);
    for (tag, of, commit, status, why) in [
        (false, "v1.2.3", commit, "success", "a branch of that name"),
        (true, "v1.2.4", commit, "success", "another tag"),
        (true, "v1.2.3", &other, "success", "another commit"),
        (true, "v1.2.3", commit, "failed", "a build that failed"),
    ] {
        signing.job(tag, of, commit, status);
        signing.assert_refused(why);
    }
    signing.job(true, "v1.2.3", commit, "success");
    assert!(signing.sign().status.success());
}

#[test]
fn nothing_is_signed_without_the_tag_or_its_pipeline() {
    let signing = Signing::new();
    let pipelines = format!("pipelines?scope=tags&ref=v1.2.3&sha={}", signing.commit);
    fs::write(signing.served(&pipelines), "[]").unwrap();
    signing.assert_refused("no pipeline");
    signing.sh("git tag -d v1.2.3");
    signing.assert_refused("no tag");
}
