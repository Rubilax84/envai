//! `envai config gh-config` end to end: the built program on a home of its
//! own, a fake gh, and the gh wrapper in `~/.local/bin`.
mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use envai::core::nest::Nest;
use envai::core::paths::Paths;
use envai::core::registry::{Registry, RegistryStore};
use serde_json::Value;
use support::*;

const CLAUDE: &str = "#!/bin/sh\necho claude ran\n";

/// gh as doctor asks it: the account of the folder it was given, `personal`
/// in its own, and `leaked` if a token of the caller's got through.
const FAKE_GH: &str = r#"#!/bin/sh
set | grep -q ghp_secret && { echo leaked; exit 0; }
case "${GH_CONFIG_DIR-}" in
  *gh-work) echo AndriiDriahlin ;;
  ""|*/.config/gh) echo Rubilax84 ;;
  *) echo other ;;
esac
"#;

struct Gh {
    world: World,
    work: PathBuf,
    folder: PathBuf,
}

impl Gh {
    /// A profile `work` used in `~/work/Spikerz`, gh in `~/brew`, and
    /// `~/.local/bin` ahead of it on `PATH`.
    fn new() -> Self {
        let world = World::new();
        let work = world.home.join(".claude-work");
        fs::create_dir_all(&work).unwrap();
        let nest = Nest::on_profile(&world.home, &work, &world.paths);
        nest.create().unwrap();
        let mut record = world.install(&nest, CLAUDE);
        record.config.channel = "2.1.330".parse().unwrap();
        let folder = world.home.join("work/Spikerz");
        fs::create_dir_all(folder.join("app")).unwrap();
        fs::create_dir_all(world.home.join(".local/bin")).unwrap();
        let gh = world.write("brew/gh", FAKE_GH);
        fs::set_permissions(gh, fs::Permissions::from_mode(0o755)).unwrap();
        let gh = Self {
            world,
            work: work.clone(),
            folder: folder.clone(),
        };
        gh.store()
            .update(|registry| {
                registry.profiles.insert(work.clone(), record);
                registry.names.insert(work.clone(), "work".into());
                registry.folders.insert(folder, work);
                Ok(())
            })
            .unwrap();
        gh
    }

    fn store(&self) -> RegistryStore {
        RegistryStore::new(self.world.paths.registry_file())
    }

    fn registry(&self) -> Registry {
        self.store().load().unwrap()
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let home = self.world.home.to_str().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_envai"));
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .env(
                "PATH",
                format!("{home}/.local/bin:{home}/brew:/usr/bin:/bin"),
            )
            .envs([("SHELL", "/bin/zsh"), ("HOME", home)])
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .stdin(Stdio::null());
        command
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> (bool, String) {
        let output = fresh(&mut self.command(cwd, args));
        let said = [&output.stdout[..], &output.stderr].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    }

    fn run(&self, args: &[&str]) -> (bool, String) {
        self.run_in(&self.world.home, args)
    }

    fn set(&self, value: &str) -> String {
        let (ok, said) = self.run(&["config", "--profile", "work", "gh-config", value]);
        assert!(ok, "{said}");
        said
    }

    fn settings(&self) -> PathBuf {
        self.work.join("settings.json")
    }

    fn env(&self) -> Value {
        let text = fs::read_to_string(self.settings()).unwrap_or_else(|_| "{}".into());
        let text = text.replace("// mine", "");
        serde_json::from_str::<Value>(&text).unwrap()["env"].clone()
    }

    fn wrapper(&self) -> PathBuf {
        self.world.home.join(".local/bin/gh")
    }

    fn gh_work(&self) -> PathBuf {
        self.world.home.join(".config/gh-work")
    }

    fn gh_config(&self) -> Option<PathBuf> {
        self.registry().profiles[&self.work]
            .config
            .gh_config
            .clone()
    }

    /// What gh says through the wrapper in `cwd`.
    fn gh_in(&self, cwd: &Path) -> String {
        let home = self.world.home.to_str().unwrap();
        let mut sh = Command::new("/bin/sh");
        sh.arg(self.wrapper())
            .current_dir(cwd)
            .env_clear()
            .env("PWD", cwd)
            .env(
                "PATH",
                format!("{home}/.local/bin:{home}/brew:/usr/bin:/bin"),
            );
        String::from_utf8(fresh(&mut sh).stdout)
            .unwrap()
            .trim()
            .to_owned()
    }
}

#[test]
fn a_gh_folder_goes_to_the_settings_and_the_wrapper_and_comes_out_of_both() {
    let gh = Gh::new();
    gh.world.write(
        ".claude-work/settings.json",
        "{\n    // mine\n    \"model\": \"opus\"\n}\n",
    );
    let said = gh.set("~/.config/gh-work");
    assert!(said.contains("gh-config is ~/.config/gh-work"), "{said}");
    assert!(
        said.contains("Sign in: GH_CONFIG_DIR=~/.config/gh-work gh auth login"),
        "no login there yet: {said}"
    );
    assert!(said.contains("terminals too"), "{said}");
    assert_eq!(gh.gh_config(), Some(gh.gh_work()));
    assert_eq!(gh.env()["GH_CONFIG_DIR"], gh.gh_work().to_str().unwrap());
    let text = fs::read_to_string(gh.settings()).unwrap();
    assert!(
        text.contains("// mine") && text.contains("\"model\": \"opus\""),
        "{text}"
    );
    let (ok, said) = gh.run(&["config", "--profile", "work", "gh-config"]);
    assert!(ok && said == "~/.config/gh-work\n", "{said}");
    let gh_work = gh.gh_work();
    let gh_work = gh_work.to_str().unwrap();
    assert_eq!(gh.gh_in(&gh.folder.join("app")), "AndriiDriahlin");
    assert_eq!(gh.gh_in(&gh.world.home), "Rubilax84");
    assert!(fs::read_to_string(gh.wrapper()).unwrap().contains(gh_work));

    let said = gh.set("none");
    assert!(said.contains("gh-config is none"), "{said}");
    assert!(said.contains("is gone"), "{said}");
    assert_eq!(gh.gh_config(), None);
    assert_eq!(gh.env(), Value::Null, "the env it made goes with it");
    let text = fs::read_to_string(gh.settings()).unwrap();
    assert!(
        text.contains("// mine") && text.contains("\"model\": \"opus\""),
        "{text}"
    );
    assert!(!gh.wrapper().exists());
}

#[test]
fn another_folder_takes_the_place_of_the_first_and_a_hand_set_one_stays() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    gh.world
        .write(".config/gh-two/hosts.yml", "github.com:\n    user: x\n");
    let said = gh.set("~/.config/gh-two");
    assert!(!said.contains("Sign in"), "it has a login: {said}");
    let two = gh.world.home.join(".config/gh-two");
    assert_eq!(gh.env()["GH_CONFIG_DIR"], two.to_str().unwrap());
    assert!(fs::read_to_string(gh.wrapper()).unwrap().contains("gh-two"));
    gh.world.write(
        ".claude-work/settings.json",
        "{\"env\": {\"GH_CONFIG_DIR\": \"/mine\", \"A\": \"1\"}}",
    );
    gh.set("none");
    assert_eq!(gh.env()["GH_CONFIG_DIR"], "/mine", "the person's own value");
    assert_eq!(gh.env()["A"], "1");
}

#[test]
fn the_settings_file_keeps_its_mode_and_is_written_through_its_link() {
    let gh = Gh::new();
    let real = gh
        .world
        .write("dotfiles/claude-settings.json", "{\"model\": \"opus\"}\n");
    fs::set_permissions(&real, fs::Permissions::from_mode(0o644)).unwrap();
    symlink(&real, gh.settings()).unwrap();
    gh.set("~/.config/gh-work");
    assert!(gh.settings().is_symlink(), "the link stays");
    let text = fs::read_to_string(&real).unwrap();
    assert!(text.contains("GH_CONFIG_DIR"), "{text}");
    let mode = fs::metadata(&real).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o644);
}

#[test]
fn settings_envai_cannot_read_are_left_alone_and_nothing_is_kept() {
    let gh = Gh::new();
    let broken = "{\"model\": \"opus\",,}";
    gh.world.write(".claude-work/settings.json", broken);
    let (ok, said) = gh.run(&[
        "config",
        "--profile",
        "work",
        "gh-config",
        "~/.config/gh-work",
    ]);
    assert!(!ok, "{said}");
    assert_eq!(fs::read_to_string(gh.settings()).unwrap(), broken);
    assert_eq!(gh.gh_config(), None);
    assert!(!gh.wrapper().exists());
}

#[test]
fn what_is_not_a_folder_is_refused() {
    let gh = Gh::new();
    gh.world.write("file", "x");
    symlink(gh.world.home.join("gone"), gh.world.home.join("dangling")).unwrap();
    for value in ["~/file", "~/dangling", "relative/gh"] {
        let (ok, said) = gh.run(&["config", "--profile", "work", "gh-config", value]);
        assert!(!ok, "{value}: {said}");
    }
    assert_eq!(gh.gh_config(), None);
    assert!(!gh.settings().exists());
}

#[test]
fn a_login_of_envai_github_is_kept_and_the_gh_folder_goes_before_it() {
    let gh = Gh::new();
    let nest = Nest::on_profile(&gh.world.home, &gh.work, &gh.world.paths);
    let own = envai::core::github::dir(&nest);
    fs::create_dir_all(&own).unwrap();
    let hosts = "github.com:\n    user: octo\n";
    fs::write(own.join("hosts.yml"), hosts).unwrap();
    let said = gh.set("~/.config/gh-work");
    assert!(
        said.contains("also has a GitHub login of envai github (octo)")
            && said.contains("envai github --profile work --logout"),
        "{said}"
    );
    assert_eq!(
        fs::read_to_string(own.join("hosts.yml")).unwrap(),
        hosts,
        "kept"
    );
    assert_eq!(gh.env()["GH_CONFIG_DIR"], gh.gh_work().to_str().unwrap());
    let said = gh.set("none");
    assert!(
        !said.contains("envai github"),
        "nothing named, nothing to say: {said}"
    );
    fs::remove_dir_all(&own).unwrap();
    let said = gh.set("~/.config/gh-work");
    assert!(!said.contains("envai github"), "{said}");
    let (ok, said) = gh.run(&["github", "--profile", "work"]);
    assert!(
        !ok && said.contains("gh-config none"),
        "a login it would hide: {said}"
    );
    assert!(!own.exists(), "gh was never asked");
}

#[test]
fn a_gh_of_somebody_elses_in_the_wrappers_place_stays() {
    let gh = Gh::new();
    let hand = "#!/bin/sh\nexec /opt/homebrew/bin/gh \"$@\"\n";
    gh.world.write(".local/bin/gh", hand);
    let said = gh.set("~/.config/gh-work");
    assert!(said.contains("~/.local/bin/gh is not envai's"), "{said}");
    assert_eq!(fs::read_to_string(gh.wrapper()).unwrap(), hand);
    assert_eq!(
        gh.gh_config(),
        Some(gh.gh_work()),
        "the setting is kept all the same"
    );
}

#[test]
fn the_wrapper_follows_the_folders_of_the_profile() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    let (ok, said) = gh.run_in(&gh.folder, &["unuse"]);
    assert!(ok && said.contains("is gone"), "{said}");
    assert!(!gh.wrapper().exists());
    let (ok, said) = gh.run_in(&gh.folder, &["use", "work"]);
    assert!(ok && said.contains("terminals too"), "{said}");
    assert_eq!(gh.gh_in(&gh.folder), "AndriiDriahlin");
    let other = gh.world.home.join("work/other");
    fs::create_dir_all(&other).unwrap();
    let (ok, said) = gh.run_in(&other, &["use", "work"]);
    assert!(ok, "{said}");
    assert_eq!(gh.gh_in(&other), "AndriiDriahlin", "a second folder");
    let (ok, said) = gh.run_in(&other, &["unuse"]);
    assert!(ok && said.contains("terminals too"), "rewritten: {said}");
    assert_eq!(gh.gh_in(&other), "Rubilax84");
}

#[test]
fn folders_of_a_profile_that_names_no_gh_folder_leave_no_word_and_no_file() {
    let gh = Gh::new();
    let (ok, said) = gh.run_in(&gh.folder, &["unuse"]);
    assert!(ok && !said.contains("gh"), "{said}");
    let (ok, said) = gh.run_in(&gh.folder, &["use", "work"]);
    assert!(ok && !said.contains("gh"), "{said}");
    assert!(!gh.wrapper().exists());
}

#[test]
fn doctor_tells_the_account_from_the_real_gh_and_no_token_reaches_it() {
    let gh = Gh::new();
    gh.world
        .write(".config/gh-work/hosts.yml", "github.com:\n    user: x\n");
    gh.world
        .write(".config/gh/hosts.yml", "github.com:\n    user: y\n");
    gh.set("~/.config/gh-work");
    let doctor = |profile: &str| {
        let mut command = gh.command(&gh.folder, &["doctor", profile]);
        command
            .env("GH_TOKEN", "ghp_secret")
            .env("GITHUB_TOKEN", "ghp_secret");
        let output = fresh(&mut command);
        String::from_utf8(output.stdout).unwrap()
    };
    let said = doctor("work");
    assert!(
        said.contains("gh's GitHub account in its folders")
            && said.contains("AndriiDriahlin, ~/.config/gh-work"),
        "{said}"
    );
    let said = doctor("main");
    assert!(
        said.contains("Rubilax84, gh's own login"),
        "not the wrapper's pick here: {said}"
    );
    fs::remove_file(gh.world.home.join(".config/gh-work/hosts.yml")).unwrap();
    let said = doctor("work");
    assert!(
        said.contains("sign in: GH_CONFIG_DIR=~/.config/gh-work gh auth login"),
        "{said}"
    );
}

#[test]
fn a_removed_profile_takes_its_folders_out_of_the_wrapper() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    assert!(gh.wrapper().exists());
    let (ok, said) = gh.run(&["rm", "work", "--yes"]);
    assert!(ok && said.contains("is gone"), "{said}");
    assert!(!gh.wrapper().exists());
}

#[test]
fn without_the_wrapper_ahead_of_gh_or_without_gh_the_setting_says_why() {
    let gh = Gh::new();
    let home = gh.world.home.to_str().unwrap().to_owned();
    let set_on = |path: String| {
        let args = [
            "config",
            "--profile",
            "work",
            "gh-config",
            "~/.config/gh-work",
        ];
        let mut command = gh.command(&gh.world.home, &args);
        command.env("PATH", path);
        let output = fresh(&mut command);
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let said = set_on(format!("{home}/brew:{home}/.local/bin:/usr/bin:/bin"));
    assert!(
        said.contains("~/.local/bin is not on PATH ahead of ~/brew/gh"),
        "{said}"
    );
    let said = set_on("/usr/bin:/bin".into());
    assert!(said.contains("gh is not installed"), "{said}");
    assert!(!gh.wrapper().exists());
    assert_eq!(gh.gh_config(), Some(gh.gh_work()), "kept all the same");
}

#[test]
fn a_wrapper_that_cannot_be_updated_does_not_undo_the_folder() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    let bin = gh.world.home.join(".local/bin");
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o000)).unwrap();
    let (ok, said) = gh.run_in(&gh.folder, &["unuse"]);
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(ok && said.contains("gh wrapper not updated"), "{said}");
    assert!(
        gh.registry().folders.is_empty(),
        "the folder is unused all the same"
    );
}

#[test]
fn another_setting_leaves_the_gh_folder_settings_and_wrapper_alone() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    let hand = "{\"env\": {\"GH_CONFIG_DIR\": \"/mine\"}}";
    gh.world.write(".claude-work/settings.json", hand);
    fs::remove_file(gh.wrapper()).unwrap();
    let (ok, said) = gh.run(&["config", "--profile", "work", "inherit", "on"]);
    assert!(ok && said == "inherit is on\n", "{said}");
    assert_eq!(fs::read_to_string(gh.settings()).unwrap(), hand);
    assert!(!gh.wrapper().exists());
}

/// What it is with `ENVAI_DIR`: the list is another, the home the same.
#[test]
fn a_moved_list_leaves_the_usual_lists_wrapper_and_the_other_way_round() {
    let gh = Gh::new();
    gh.set("~/.config/gh-work");
    let usual = fs::read_to_string(gh.wrapper()).unwrap();
    let dir = gh.world.home.join("try");
    let moved = |cwd: &Path, args: &[&str]| {
        let mut command = gh.command(cwd, args);
        let output = fresh(command.env("ENVAI_DIR", &dir));
        let said = [&output.stdout[..], &output.stderr].concat();
        (output.status.success(), String::from_utf8(said).unwrap())
    };
    let paths = Paths::new(&gh.world.home, Some(&dir));
    RegistryStore::new(paths.registry_file())
        .update(|registry| {
            registry.clone_from(&gh.registry());
            registry
                .profiles
                .get_mut(&gh.work)
                .unwrap()
                .config
                .gh_config = None;
            Ok(())
        })
        .unwrap();

    let (ok, said) = moved(&gh.folder, &["unuse"]);
    assert!(ok && !said.contains("gh"), "{said}");
    assert_eq!(fs::read_to_string(gh.wrapper()).unwrap(), usual);

    let set = ["config", "--profile", "work", "gh-config", "~/.config/two"];
    let (ok, said) = moved(&gh.folder, &["use", "work"]);
    assert!(ok, "{said}");
    let (ok, said) = moved(&gh.folder, &set);
    assert!(ok && said.contains("made for another list"), "{said}");
    assert_eq!(fs::read_to_string(gh.wrapper()).unwrap(), usual);

    fs::remove_file(gh.wrapper()).unwrap();
    let (ok, said) = moved(&gh.folder, &set);
    assert!(ok && said.contains("terminals too"), "{said}");
    let theirs = fs::read_to_string(gh.wrapper()).unwrap();
    let (ok, said) = gh.run_in(&gh.folder, &["unuse"]);
    assert!(ok && !said.contains("is gone"), "{said}");
    assert_eq!(fs::read_to_string(gh.wrapper()).unwrap(), theirs);
}
