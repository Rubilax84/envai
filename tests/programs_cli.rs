//! `envai install`, `uninstall` and `ls-remote`, the built program on a home
//! folder of its own, with scripts in place of npm and the programs.

mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use envai::core::nest::Nest;
use envai::core::os::THIS_COMPUTER;
use envai::core::registry::RegistryStore;
use support::*;

struct Mac {
    world: World,
}

impl Mac {
    fn new() -> Self {
        Self {
            world: World::new(),
        }
    }

    fn home(&self) -> &Path {
        &self.world.home
    }

    /// A runnable script at `path` under the home folder.
    fn script(&self, path: &str, text: &str) -> PathBuf {
        let file = self.world.write(path, &format!("#!/bin/sh\n{text}\n"));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// Whether it went well, and everything it said.
    fn run(&self, args: &[&str]) -> (bool, String) {
        let home = self.home().to_str().unwrap();
        let output = Command::new(env!("CARGO_BIN_EXE_envai"))
            .args(args)
            .current_dir(self.home())
            .env_clear()
            .env("PATH", format!("{home}/tools:{home}/more:/usr/bin:/bin"))
            .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let said = [&output.stdout[..], &output.stderr].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    }

    fn ok(&self, args: &[&str]) -> String {
        let (ok, said) = self.run(args);
        assert!(ok, "{args:?}: {said}");
        said
    }

    fn fails(&self, args: &[&str]) -> String {
        let (ok, said) = self.run(args);
        assert!(!ok, "{args:?}: {said}");
        said
    }

    /// Codex as npm puts it: a link on the path into a global package.
    fn codex(&self) -> PathBuf {
        let _ = fs::remove_dir_all(self.home().join("node"));
        let target = self.script("node/lib/node_modules/@openai/codex/bin/codex.js", "");
        let link = self.home().join("tools/codex");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(target, &link).unwrap();
        link
    }

    /// An npm that writes what it was told, does `does` and ends with `status`.
    fn npm(&self, does: &str, status: i32) {
        let said = self.home().join("npm-said");
        self.script(
            "tools/npm",
            &format!("echo \"$*\" > '{}'\n{does}\nexit {status}", said.display()),
        );
    }

    fn npm_said(&self) -> String {
        fs::read_to_string(self.home().join("npm-said")).unwrap_or_default()
    }

    fn kept(&self, version: &str) -> PathBuf {
        self.world.write(&self.world.cache(version), "claude")
    }

    /// A profile named `name` whose Claude is `version`.
    fn profile_on(&self, name: &str, version: &str) {
        let home = self.world.paths.profiles_dir().join(name).join("home");
        fs::create_dir_all(&home).unwrap();
        let nest = Nest::on_profile(self.home(), &home, &self.world.paths);
        nest.create().unwrap();
        let mut record = self.world.install(&nest, "#!/bin/sh\n");
        record.installed.as_mut().unwrap().version = support::version(version);
        RegistryStore::new(self.world.paths.registry_file())
            .update(|r| {
                r.profiles.insert(home.clone(), record);
                r.names.insert(home, name.into());
                Ok(())
            })
            .unwrap();
    }
}

#[test]
fn a_tool_already_here_is_left_as_it_is() {
    let mac = Mac::new();
    mac.codex();
    mac.npm("", 0);
    assert_eq!(
        mac.ok(&["install", "codex"]),
        "Codex is already here: ~/tools/codex\n"
    );
    assert_eq!(mac.npm_said(), "", "npm never ran");
}

#[test]
fn a_tool_is_installed_by_its_own_installer_and_found_after() {
    let mac = Mac::new();
    let home = mac.home().display().to_string();
    mac.npm(
        &format!("printf '#!/bin/sh\\n' > '{home}/more/codex'; chmod +x '{home}/more/codex'"),
        0,
    );
    fs::create_dir_all(mac.home().join("more")).unwrap();
    assert_eq!(
        mac.ok(&["install", "codex"]),
        "Installing Codex: npm install -g @openai/codex\nCodex is here: ~/more/codex\n"
    );
    assert_eq!(mac.npm_said(), "install -g @openai/codex\n");
}

#[test]
fn an_installer_that_puts_nothing_on_the_path_is_believed_for_a_new_terminal() {
    let mac = Mac::new();
    mac.npm("", 0);
    assert_eq!(
        mac.ok(&["install", "codex"]),
        "Installing Codex: npm install -g @openai/codex\nCodex is installed; a new terminal finds it\n"
    );
}

#[test]
fn an_installer_that_fails_or_is_missing_is_said() {
    let mac = Mac::new();
    let said = mac.fails(&["install", "codex"]);
    assert!(
        said.contains("npm is not here: get it from https://nodejs.org, then run: npm install -g @openai/codex"),
        "{said}"
    );
    mac.npm("", 1);
    let said = mac.fails(&["install", "codex"]);
    assert!(said.contains("npm did not install @openai/codex"), "{said}");
}

#[test]
fn a_name_that_is_not_a_program_is_refused_before_anything_runs() {
    let mac = Mac::new();
    mac.npm("", 0);
    let said = mac.fails(&["install", "codex@0.63.0"]);
    assert!(
        said.contains("its installer does not take a version"),
        "{said}"
    );
    let said = mac.fails(&["uninstall", "nothing", "--yes"]);
    assert!(said.contains("there is no program 'nothing'"), "{said}");
    assert_eq!(mac.npm_said(), "");
}

#[test]
fn a_tool_is_taken_away_by_what_put_it_there_after_the_question() {
    let mac = Mac::new();
    let link = mac.codex();
    mac.npm(&format!("rm '{}'", link.display()), 0);
    let said = mac.fails(&["uninstall", "codex"]);
    assert!(
        said.contains("uninstall asks before it acts; pass --yes to skip the question"),
        "{said}"
    );
    assert!(link.exists(), "nothing ran without an answer");
    assert_eq!(mac.ok(&["uninstall", "codex", "--yes"]), "Codex is gone\n");
    assert_eq!(mac.npm_said(), "uninstall -g @openai/codex\n");
}

#[test]
fn a_second_copy_is_named_and_one_that_stayed_is_an_error() {
    let mac = Mac::new();
    let link = mac.codex();
    mac.script("more/codex", "");
    mac.npm(&format!("rm '{}'", link.display()), 0);
    assert_eq!(
        mac.ok(&["uninstall", "codex", "-y"]),
        "Codex is gone; another copy is still here: ~/more/codex\n"
    );
    fs::remove_file(mac.home().join("more/codex")).unwrap();
    mac.codex();
    mac.npm("", 0);
    let said = mac.fails(&["uninstall", "codex", "-y"]);
    assert!(
        said.contains("Codex is still here: ~/tools/codex"),
        "{said}"
    );
}

#[test]
fn a_program_a_script_put_in_place_goes_to_the_trash() {
    let mac = Mac::new();
    let said = mac.fails(&["uninstall", "agy", "-y"]);
    assert!(
        said.contains(&format!("Antigravity is not on {THIS_COMPUTER}")),
        "{said}"
    );
    let agy = mac.script(".local/bin/agy", "");
    assert_eq!(mac.ok(&["uninstall", "agy", "-y"]), "Antigravity is gone\n");
    assert!(!agy.exists());
    assert!(mac.world.trashed("agy").exists());
}

#[test]
fn codeglance_stays_while_an_agent_starts_it() {
    let mac = Mac::new();
    let codeglance = mac.script(".cargo/bin/codeglance", "");
    mac.world.write(
        ".codex/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"codeglance\"\n",
    );
    let said = mac.fails(&["uninstall", "codeglance", "-y"]);
    assert!(
        said.contains("the agents of codex start codeglance. Turn it off there first"),
        "{said}"
    );
    assert!(codeglance.exists());
    fs::write(mac.home().join(".codex/config.toml"), "").unwrap();
    let said_by = mac.home().join("cargo-said");
    mac.script(
        ".cargo/bin/cargo",
        &format!(
            "echo \"$*\" > '{}'; rm '{}'",
            said_by.display(),
            codeglance.display()
        ),
    );
    assert_eq!(
        mac.ok(&["uninstall", "codeglance", "-y"]),
        "codeglance is gone\n"
    );
    assert_eq!(
        fs::read_to_string(said_by).unwrap(),
        "uninstall codeglance\n"
    );
}

#[test]
fn a_kept_claude_nobody_uses_is_deleted_after_the_question() {
    let mac = Mac::new();
    let kept = mac.kept("2.1.300");
    let said = mac.fails(&["uninstall", "claude@2.1.300"]);
    assert!(said.contains("uninstall asks before it acts"), "{said}");
    assert!(kept.exists());
    assert_eq!(
        mac.ok(&["uninstall", "claude@2.1.300", "--yes"]),
        "Claude 2.1.300 is gone from envai's store\n"
    );
    assert!(!kept.exists());
}

#[test]
fn a_claude_a_profile_uses_or_envai_does_not_keep_stays() {
    let mac = Mac::new();
    mac.profile_on("work", "2.1.330");
    let said = mac.fails(&["uninstall", "claude@2.1.330", "-y"]);
    assert!(
        said.contains("work use Claude 2.1.330. Move them to another first"),
        "{said}"
    );
    assert!(mac.world.paths.cache_dir.join("2.1.330").exists());
    mac.world
        .write(".local/share/claude/versions/2.1.200", "claude");
    let said = mac.fails(&["uninstall", "claude@2.1.200", "-y"]);
    assert!(
        said.contains("Claude 2.1.200 is your usual Claude's own"),
        "{said}"
    );
    assert!(
        mac.home()
            .join(".local/share/claude/versions/2.1.200")
            .exists()
    );
    let said = mac.fails(&["uninstall", "claude@2.1.1", "-y"]);
    assert!(said.contains("envai keeps no Claude 2.1.1"), "{said}");
}

#[test]
fn claude_is_uninstalled_by_its_version_alone() {
    let mac = Mac::new();
    let said = mac.fails(&["uninstall", "claude", "-y"]);
    assert!(
        said.contains("name the version: envai uninstall claude@<version>"),
        "{said}"
    );
    let said = mac.fails(&["uninstall", "claude@stable", "-y"]);
    assert!(
        said.contains("name the version itself, not stable"),
        "{said}"
    );
}

#[test]
fn a_kept_claude_that_cannot_be_deleted_is_said() {
    let mac = Mac::new();
    let kept = mac.kept("2.1.300");
    let store = kept.parent().unwrap().to_path_buf();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o500)).unwrap();
    let said = mac.fails(&["uninstall", "claude@2.1.300", "-y"]);
    fs::set_permissions(&store, fs::Permissions::from_mode(0o700)).unwrap();
    let shown = mac.world.shown(&kept);
    assert!(
        said.contains(&format!("Claude 2.1.300 could not be deleted: {shown}")),
        "{said}"
    );
}

#[test]
fn ls_remote_says_for_each_line_what_could_not_be_told() {
    let mac = Mac::new();
    let said = mac.ok(&["ls-remote"]);
    let names: Vec<&str> = said
        .lines()
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        names,
        [
            "claude@stable",
            "claude@latest",
            "codex",
            "agy",
            "codeglance"
        ]
    );
    assert!(said.contains("codex          cannot tell: "), "{said}");
    assert!(
        said.contains("agy            its installer brings the newest"),
        "{said}"
    );
    assert_eq!(
        mac.ok(&["ls-remote", "agy"]),
        "agy  its installer brings the newest; no versions are listed\n"
    );
    let said = mac.fails(&["ls-remote", "claude@stable"]);
    assert!(said.contains("name it without a version"), "{said}");
}

#[test]
fn a_claude_that_cannot_be_fetched_is_not_kept() {
    let mac = Mac::new();
    let said = mac.fails(&["install", "claude@latest"]);
    assert!(said.contains("cannot"), "{said}");
    assert!(!mac.world.paths.cache_dir.exists());
}
