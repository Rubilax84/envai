//! A repository on `main` with the version 1.2.3 pushed, and everything a
//! release talks to, played by the programs of `fakes`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use envai::core::release_key::ENVAI_FINGERPRINT;

pub const NOTE: &str = "envai 1.2.3 is quick.\n\n- One.\n";
pub const PROGRAMS: [&str; 3] = ["envai-macos", "envai-linux-x64", "envai-linux-arm64"];
const CLOSED: &str = r#"[{"access_level": 40}]"#;

pub struct World {
    dir: tempfile::TempDir,
    pub commit: String,
}

impl World {
    pub fn new() -> Self {
        let mut this = Self {
            dir: tempfile::tempdir().unwrap(),
            commit: String::new(),
        };
        for folder in ["repo/Formula", "gitlab/package", "gitlab/built", "crates"] {
            fs::create_dir_all(this.at(folder)).unwrap();
        }
        let source = Path::new(env!("CARGO_MANIFEST_DIR"));
        copy(&source.join("tests/releasing/fakes"), &this.at("bin"));
        copy(&source.join("scripts"), &this.at("repo/scripts"));
        fs::rename(
            this.at("bin/build-release.sh"),
            this.at("repo/scripts/build-release.sh"),
        )
        .unwrap();
        for (file, text) in [
            ("repo/Cargo.toml", "[package]\nversion = \"1.2.3\"\n"),
            (
                "repo/Cargo.lock",
                "[[package]]\nname = \"envai\"\nversion = \"1.2.3\"\n",
            ),
            ("repo/README.md", "ENVAI_VERSION=1.2.3 sh\n"),
            ("repo/CHANGELOG.md", "## 1.2.3\n"),
            ("repo/.gitignore", "target\n"),
            (
                "repo/crates/envai-embed/Cargo.toml",
                "version = \"0.1.1\"\n",
            ),
            ("repo/crates/envai-embed/src/lib.rs", "// one\n"),
            ("note", NOTE),
            ("installed", "1.2.2\n"),
            (
                "gitlab/branch",
                &format!(r#"{{"push_access_levels": {CLOSED}, "merge_access_levels": {CLOSED}}}"#),
            ),
            (
                "gitlab/tags",
                &format!(r#"[{{"name": "v*", "create_access_levels": {CLOSED}}}]"#),
            ),
        ] {
            this.write(file, text);
        }
        this.sh("sed -i.old 's/formula.sh [0-9.]*/formula.sh 1.2.3/' scripts/formula.sh && rm scripts/*.old");
        this.sh(&format!(
            "scripts/formula.sh 1.2.2 {} >Formula/envai.rb",
            "0".repeat(64)
        ));
        this.sh(
            "git init -q -b main && git add . && git commit -qm one && git tag -a v1.2.2 -m old
             git commit -q --allow-empty -m 'chore: 1.2.3'
             git init -q --bare -b main ../origin.git && git remote add origin \"$WORLD/origin.git\"
             git push -q origin main v1.2.2",
        );
        this.commit = this.sh("git rev-parse HEAD").trim().to_owned();
        for program in &PROGRAMS[1..] {
            this.write(&format!("gitlab/built/{program}"), program);
            this.sh(&format!(
                "cd ../gitlab/built && shasum -a 256 {program} >{program}.sha256"
            ));
        }
        this.pipelines(&["success"]);
        this.jobs(|_| {});
        this
    }

    pub fn at(&self, path: &str) -> PathBuf {
        self.dir.path().join(path)
    }

    pub fn write(&self, path: &str, text: &str) {
        fs::create_dir_all(self.at(path).parent().unwrap()).unwrap();
        fs::write(self.at(path), text).unwrap();
    }

    /// What `path` holds, or nothing.
    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.at(path)).unwrap_or_default()
    }

    pub fn lines(&self, path: &str) -> Vec<String> {
        self.read(path).lines().map(String::from).collect()
    }

    /// What GitLab says of main's pipeline, one answer after the other.
    pub fn pipelines(&self, statuses: &[&str]) {
        let commit = &self.commit;
        let lines: String = statuses
            .iter()
            .map(|status| {
                format!(
                    "[{{\"id\": 5, \"ref\": \"main\", \"source\": \"push\", \"sha\": \"{commit}\", \"status\": \"{status}\"}}]\n"
                )
            })
            .collect();
        self.write("gitlab/pipelines", &lines);
    }

    /// The jobs of that pipeline, once `spoil` has changed them.
    pub fn jobs(&self, spoil: impl Fn(&mut Vec<serde_json::Value>)) {
        let mut jobs = ["check", "minimum-rust", "build"]
            .iter()
            .zip(5..)
            .map(|(name, id)| {
                serde_json::json!({"id": id, "name": name, "tag": false, "ref": "main",
                    "status": "success", "commit": {"id": self.commit}})
            })
            .collect();
        spoil(&mut jobs);
        self.write("gitlab/jobs", &serde_json::json!(jobs).to_string());
    }

    pub fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        let path = std::env::var("PATH").unwrap();
        command
            .current_dir(self.at("repo"))
            .env("PATH", format!("{}:{path}", self.at("bin").display()))
            .env("WORLD", self.dir.path())
            .env("HOME", self.at("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("ENVAI_RELEASES")
            .env_remove("ENVAI_HEAVY");
        for who in ["AUTHOR", "COMMITTER"] {
            command
                .env(format!("GIT_{who}_NAME"), "T")
                .env(format!("GIT_{who}_EMAIL"), "t@example.com");
        }
        command
    }

    pub fn sh(&self, line: &str) -> String {
        let done = self.command("sh").args(["-ec", line]).output().unwrap();
        assert!(done.status.success(), "{line}: {done:?}");
        String::from_utf8(done.stdout).unwrap()
    }

    /// Runs a script of `scripts` with `with` in its environment.
    pub fn run(&self, script: &str, args: &[&str], with: &[(&str, &str)]) -> Output {
        self.command("sh")
            .arg(format!("scripts/{script}"))
            .args(args)
            .envs(with.iter().copied())
            .output()
            .unwrap()
    }

    pub fn release(&self, with: &[(&str, &str)]) -> Output {
        let args = ["1.2.3", "../note", "--live-checked", &self.commit];
        self.run("release.sh", &args, with)
    }

    /// Where a release keeps what it publishes.
    pub fn kept(&self) -> String {
        format!("home/.local/state/envai-releases/1.2.3-{}", self.commit)
    }

    /// The programs built, as if the steps before had passed.
    pub fn built(&self) -> String {
        let kept = self.kept();
        fs::create_dir_all(self.at(&kept)).unwrap();
        let folder = self.at(&kept).display().to_string();
        ok(&self.run("release/mac.sh", &["1.2.3", &folder], &[]));
        ok(&self.run("release/ci-built.sh", &[&self.commit, &folder], &[]));
        folder
    }

    pub fn asserts_released(&self, when: &str) {
        let kept = self.kept();
        for program in PROGRAMS {
            for end in ["", ".sha256", ".sha256.asc"] {
                let file = format!("{program}{end}");
                let there = self.read(&format!("gitlab/package/{file}"));
                assert!(!there.is_empty(), "{when}: {file}");
                assert_eq!(
                    there,
                    self.read(&format!("{kept}/{file}")),
                    "{when}: {file}"
                );
            }
            let signature = self.read(&format!("gitlab/package/{program}.sha256.asc"));
            assert!(signature.trim().ends_with(ENVAI_FINGERPRINT), "{when}");
        }
        assert!(!self.read("gitlab/release").is_empty(), "{when}");
        for each in ["crates/envai-1.2.3", "crates/envai-embed-0.1.1"] {
            assert!(self.at(each).exists(), "{when}: {each}");
        }
        assert_eq!(self.read("installed"), "1.2.3\n", "{when}");
        let tagged = self.sh("git -C ../origin.git rev-parse 'v1.2.3^{commit}'");
        assert_eq!(tagged.trim(), self.commit, "{when}");
        let since = self.sh("git -C ../origin.git log --format=%s v1.2.3..main");
        assert_eq!(since, "chore: the Homebrew formula of 1.2.3\n", "{when}");
        let formula = self.sh("git -C ../origin.git show main:Formula/envai.rb");
        let sum = self.read(&format!("{kept}/envai-macos.sha256"));
        assert!(formula.contains(&sum[..64]), "{when}: {formula}");
    }
}

pub fn ok(done: &Output) {
    assert!(done.status.success(), "{done:?}");
}

#[track_caller]
pub fn refused(done: &Output, why: &str) {
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(!done.status.success(), "{why}: {done:?}");
    assert!(said.contains(why), "{why}: {said}");
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let into = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &into);
            continue;
        }
        fs::write(&into, fs::read(&path).unwrap()).unwrap();
        fs::set_permissions(&into, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
