//! install.sh itself, with a release served from a folder.
mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use envai::core::release_key::ENVAI_FINGERPRINT;
use sha2::{Digest, Sha256};
use support::*;

const PROGRAM: &str = "#!/bin/sh\necho envai 9.9.9\n";
const NEWEST: &str = "v9.9.9";
/// The releases page leads to the version named in `newest`; the rest is
/// served from the folder.
const CURL: &str = r#"#!/bin/sh
case "$*" in
*redirect_url*) read -r newest <"$HOME/newest"; printf %s "$ENVAI_RELEASES/$newest" ;;
*) exec /usr/bin/curl "$@" ;;
esac
"#;

struct Mac {
    world: World,
    vars: Vec<(String, String)>,
}

impl Mac {
    fn new() -> Self {
        let world = World::new();
        fs::create_dir_all(world.home.join("tmp")).unwrap();
        let mac = Self {
            world,
            vars: Vec::new(),
        };
        mac.publish(NEWEST, PROGRAM);
        mac.newest(NEWEST);
        mac.stub("curl", CURL);
        mac.stub("page-curl", CURL);
        mac.computer("Darwin", "arm64");
        mac
    }

    fn newest(&self, release: &str) {
        self.world.write("newest", &format!("{release}\n"));
    }

    fn publish(&self, release: &str, program: &str) {
        self.publish_as(release, "envai-macos", program);
    }

    fn publish_as(&self, release: &str, file: &str, program: &str) {
        let dir = format!("releases/{release}/downloads");
        self.world.write(&format!("{dir}/{file}"), program);
        let sum = hex::encode(Sha256::digest(program));
        let sums = format!("{sum}  {file}\n");
        self.world.write(&format!("{dir}/{file}.sha256"), &sums);
        self.world
            .write(&format!("{dir}/{file}.sha256.asc"), &test_key().sign(&sums));
    }

    /// The checksum file of the newest release, signed again as it is now.
    fn sums(&self, text: &str) {
        fs::write(self.asset("envai-macos.sha256"), text).unwrap();
        fs::write(self.asset("envai-macos.sha256.asc"), test_key().sign(text)).unwrap();
    }

    /// The gpg of this computer, found first, whatever PATH the script has.
    fn with_gpg(&self) {
        let gpg = [
            "/opt/homebrew/bin/gpg",
            "/usr/local/bin/gpg",
            "/usr/bin/gpg",
        ]
        .into_iter()
        .find(|gpg| Path::new(gpg).exists())
        .expect("these tests need gpg");
        self.stub("gpg", &format!("#!/bin/sh\nexec {gpg} \"$@\"\n"));
    }

    /// A gpg that cannot run, found first: as if there were none.
    fn without_gpg(&self) {
        self.stub("gpg", "#!/bin/sh\nexit 127\n");
    }

    fn asset(&self, name: &str) -> PathBuf {
        self.world
            .home
            .join(format!("releases/{NEWEST}/downloads"))
            .join(name)
    }

    fn set(mut self, name: &str, value: &str) -> Self {
        self.vars.push((name.into(), value.into()));
        self
    }

    /// A program found before the system's own.
    fn stub(&self, name: &str, script: &str) {
        let file = self.world.write(&format!("stubs/{name}"), script);
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// What the script believes it runs on: the tests run on Linux too.
    fn computer(&self, system: &str, machine: &str) {
        let script = format!("#!/bin/sh\n[ $1 = -s ] && echo {system} || echo {machine}\n");
        self.stub("uname", &script);
    }

    fn dir(&self) -> PathBuf {
        self.world.home.join(".local/bin")
    }

    fn installed(&self) -> Option<String> {
        fs::read_to_string(self.dir().join("envai")).ok()
    }

    /// The script, trusting the tests' key in place of the maintainer's.
    fn run(&self) -> Output {
        let text = fs::read_to_string(script()).unwrap();
        let text = text
            .replace(release_key().trim_end(), test_key().armored().trim_end())
            .replace(ENVAI_FINGERPRINT, &test_key().fingerprint());
        self.run_script(text.as_bytes())
    }

    /// The way `curl | sh` runs it.
    fn run_script(&self, text: &[u8]) -> Output {
        let home = &self.world.home;
        let file = home.join("script");
        fs::write(&file, text).unwrap();
        let output = Command::new("/bin/sh")
            .current_dir(home)
            .env_clear()
            .env("HOME", home)
            .env("TMPDIR", home.join("tmp"))
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin", home.join("stubs").display()),
            )
            .env(
                "ENVAI_RELEASES",
                format!("file://{}/releases", home.display()),
            )
            .envs(self.vars.iter().cloned())
            .stdin(Stdio::from(fs::File::open(file).unwrap()))
            .output()
            .unwrap();
        let left = fs::read_dir(home.join("tmp")).unwrap().count();
        assert_eq!(left, 0, "the working folder stayed behind");
        assert!(!home.join(".gnupg").exists(), "the user's gpg was touched");
        output
    }

    fn ok(&self) -> String {
        let output = self.run();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    /// Fails, says why, and leaves no program and no half of one.
    fn refuses(&self, why: &str) {
        let before = self.installed();
        let output = self.run();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(!output.status.success(), "expected: {why}");
        assert!(said.contains(why), "{why} in {said}");
        assert_eq!(self.installed(), before);
        let half = |dir: &Path| {
            fs::read_dir(dir).is_ok_and(|mut d| {
                d.any(|e| {
                    e.unwrap()
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".envai.")
                })
            })
        };
        assert!(!half(&self.dir()));
    }
}

fn release_key() -> String {
    fs::read_to_string(script().with_file_name("keys/envai-release.asc")).unwrap()
}

fn script() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("install.sh")
}

#[test]
fn installs_an_executable_and_says_how_to_reach_it() {
    let mac = Mac::new();
    let said = mac.ok();
    assert_eq!(mac.installed().as_deref(), Some(PROGRAM));
    let mode = fs::metadata(mac.dir().join("envai"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(said.contains("envai 9.9.9 is in"), "{said}");
    let line = format!("export PATH=\"{}:$PATH\"", mac.dir().display());
    assert!(
        said.contains("not in your PATH") && said.contains(&line),
        "{said}"
    );
    assert!(
        !mac.world.home.join(".zshrc").exists(),
        "the terminal's settings are not its business"
    );
}

#[test]
fn a_bash_user_is_told_of_bashrc() {
    let said = Mac::new().set("SHELL", "/bin/bash").ok();
    assert!(
        said.contains("for bash with") && said.contains(">> ~/.bashrc"),
        "{said}"
    );
    let said = Mac::new().set("SHELL", "/bin/zsh").ok();
    assert!(
        said.contains("for zsh with") && said.contains(">> ~/.zshrc"),
        "{said}"
    );
}

#[test]
fn a_shell_without_a_file_of_its_own_is_told_of_profile() {
    let said = Mac::new().set("SHELL", "/bin/sh").ok();
    assert!(
        said.contains("for sh with") && said.contains(">> ~/.profile"),
        "{said}"
    );
    let said = Mac::new().set("SHELL", "/usr/bin/dash").ok();
    assert!(
        said.contains("for dash with") && said.contains(">> ~/.profile"),
        "{said}"
    );
}

#[test]
fn a_fish_user_is_told_its_own_command() {
    let mac = Mac::new().set("SHELL", "/usr/bin/fish");
    let dir = mac.dir().display().to_string();
    let said = mac.ok();
    assert!(
        said.contains("for fish with") && said.contains(&format!("fish_add_path '{dir}'")),
        "{said}"
    );
    assert!(!said.contains("export PATH"), "{said}");
}

#[test]
fn no_shell_named_is_taken_for_zsh() {
    let said = Mac::new().set("SHELL", "").ok();
    assert!(
        said.contains("for zsh with") && said.contains(">> ~/.zshrc"),
        "{said}"
    );
}

/// On a Mac the watch's notices go through terminal-notifier, installed
/// with Homebrew where it is there; envai is installed whatever becomes of it.
#[test]
fn on_a_mac_terminal_notifier_comes_with_homebrew() {
    let brew = |exit: u8| format!("#!/bin/sh\necho \"$@\" >> \"$HOME/brew-asked\"\nexit {exit}\n");
    let asked =
        |mac: &Mac| fs::read_to_string(mac.world.home.join("brew-asked")).unwrap_or_default();
    let mac = Mac::new();
    let said = mac.ok();
    assert!(
        said.contains("! Without Homebrew") && mac.installed().is_some(),
        "{said}"
    );
    let mac = Mac::new();
    mac.stub("brew", &brew(0));
    let said = mac.ok();
    assert!(said.contains("✓ terminal-notifier is installed"), "{said}");
    assert_eq!(asked(&mac), "install terminal-notifier\n");
    let mac = Mac::new();
    mac.stub("brew", &brew(1));
    let said = mac.ok();
    assert!(
        said.contains("! terminal-notifier could not be installed"),
        "{said}"
    );
    assert!(mac.installed().is_some(), "envai all the same");
    let mac = Mac::new();
    mac.stub("brew", &brew(0));
    mac.stub("terminal-notifier", "#!/bin/sh\n");
    let said = mac.ok();
    assert!(
        !said.contains("terminal-notifier") && asked(&mac).is_empty(),
        "had it: {said}"
    );
    let linux = Mac::new();
    linux.computer("Linux", "x86_64");
    linux.publish_as(NEWEST, "envai-linux-x64", PROGRAM);
    linux.stub("brew", &brew(0));
    let said = linux.ok();
    assert!(
        !said.contains("terminal-notifier") && asked(&linux).is_empty(),
        "{said}"
    );
}

#[test]
fn in_the_path_it_only_says_how_to_begin() {
    let mac = Mac::new();
    mac.stub("terminal-notifier", "#!/bin/sh\n");
    let stubs = mac.world.home.join("stubs");
    let path = format!("{}:{}:/usr/bin:/bin", mac.dir().display(), stubs.display());
    let said = mac.set("PATH", &path).ok();
    assert!(
        said.contains("Run envai to begin") && !said.contains('!'),
        "{said}"
    );
}

#[test]
fn another_copy_that_would_run_instead_is_named() {
    let mac = Mac::new();
    mac.stub("envai", "#!/bin/sh\n");
    let said = mac.ok();
    assert!(said.contains("stubs/envai"), "{said}");
}

#[test]
fn replaces_an_older_one_and_a_link_without_following_it() {
    let mac = Mac::new();
    let target = mac.world.write("elsewhere", "mine");
    fs::create_dir_all(mac.dir()).unwrap();
    symlink(&target, mac.dir().join("envai")).unwrap();
    mac.ok();
    assert_eq!(fs::read_to_string(target).unwrap(), "mine");
    assert!(!mac.dir().join("envai").is_symlink());
    mac.publish("v10.0.0", "#!/bin/sh\necho envai 10.0.0\n");
    mac.newest("v10.0.0");
    assert!(mac.ok().contains("10.0.0"));
}

#[test]
fn goes_where_it_is_told_even_with_spaces() {
    let mac = Mac::new();
    let dir = mac.world.home.join("my tools/bin");
    let mac = mac.set("ENVAI_INSTALL_DIR", dir.to_str().unwrap());
    mac.ok();
    assert!(dir.join("envai").exists());
    assert!(mac.installed().is_none());
    Mac::new()
        .set("ENVAI_INSTALL_DIR", "bin")
        .refuses("full path");
}

#[test]
fn a_version_can_be_named_and_cannot_leave_the_releases() {
    let mac = Mac::new().set("ENVAI_VERSION", "0.1.0");
    mac.publish("v0.1.0", "#!/bin/sh\necho envai 0.1.0\n");
    assert!(mac.ok().contains("0.1.0"));
    for bad in ["../x", "1/2", "v1", "1 2"] {
        Mac::new()
            .set("ENVAI_VERSION", bad)
            .refuses("not a version");
    }
    Mac::new()
        .set("ENVAI_VERSION", "7.7.7")
        .refuses("cannot download");
}

/// Signed and whole, but of another version than its place says.
#[test]
fn another_version_than_the_one_asked_for_is_refused() {
    for program in [
        "#!/bin/sh\necho envai 9.9.8\n",
        "#!/bin/sh\necho envai 9.9.90\n",
        "#!/bin/sh\necho other 9.9.9\n",
        "#!/bin/sh\n",
    ] {
        for asked in ["9.9.9", "latest", ""] {
            let mac = Mac::new().set("ENVAI_VERSION", asked);
            mac.with_gpg();
            mac.ok();
            mac.publish(NEWEST, program);
            mac.refuses("the download is not envai 9.9.9; nothing was installed");
        }
    }
}

/// The page may lead to any number, also to one from before the signatures.
#[test]
fn the_newest_is_signed_whatever_its_number() {
    let old = "v0.16.99";
    for asked in ["latest", ""] {
        let mac = Mac::new().set("ENVAI_VERSION", asked);
        mac.with_gpg();
        mac.publish(old, "#!/bin/sh\necho envai 0.16.99\n");
        mac.newest(old);
        mac.ok();
        let sign = format!("releases/{old}/downloads/envai-macos.sha256.asc");
        fs::remove_file(mac.world.home.join(sign)).unwrap();
        mac.refuses("the download has no signature; nothing was installed");
        mac.without_gpg();
        let said = String::from_utf8(mac.run().stderr).unwrap();
        assert!(said.contains("signature was not"), "{said}");
    }
}

/// The number is asked for first, and everything is fetched under it.
#[test]
fn the_newest_has_to_be_told_by_its_number() {
    for (leads, why) in [
        ("", "cannot tell which version is the newest"),
        ("v", "is not a version"),
        ("vnext", "is not a version"),
        ("v1/../../x", "is not a version"),
        ("main", "cannot tell which version is the newest"),
    ] {
        let mac = Mac::new();
        mac.newest(leads);
        mac.refuses(why);
    }
    let mac = Mac::new();
    mac.stub("curl", "#!/bin/sh\nexit 22\n");
    mac.refuses("cannot tell which version is the newest");
    // A number that is named is not asked for.
    let mac = Mac::new().set("ENVAI_VERSION", "9.9.9");
    mac.newest("main");
    mac.ok();
}

#[test]
fn a_damaged_download_is_refused_over_a_working_one() {
    let mac = Mac::new();
    mac.ok();
    fs::write(mac.asset("envai-macos"), "#!/bin/sh\necho evil\n").unwrap();
    mac.refuses("checksum");
}

#[test]
fn an_empty_or_missing_checksum_is_not_a_match() {
    let mac = Mac::new();
    fs::write(mac.asset("envai-macos.sha256"), "").unwrap();
    mac.refuses("checksum");
    fs::remove_file(mac.asset("envai-macos.sha256")).unwrap();
    mac.refuses("cannot download");
}

/// The curl of macOS 27 with `--retry` ends well after a failed download.
#[test]
fn a_curl_that_says_a_failed_download_went_well_is_not_believed() {
    let program = format!("releases/{NEWEST}/downloads/envai-macos");
    for (missing, why) in [
        (program.clone(), "cannot download"),
        (format!("{program}.sha256"), "cannot download"),
        (format!("{program}.sha256.asc"), "has no signature"),
    ] {
        let mac = Mac::new();
        mac.with_gpg();
        mac.stub(
            "curl",
            &format!(
                "#!/bin/sh\ncase \"$*\" in *{missing}) exit 0;; esac\nexec page-curl \"$@\"\n"
            ),
        );
        mac.refuses(why);
    }
}

/// Half a program is left by a curl that says it failed, and by one that
/// says it went well.
#[test]
fn a_download_cut_short_is_refused() {
    for (code, why) in [(0, "checksum"), (18, "cannot download")] {
        let mac = Mac::new();
        let half = format!(
            r#"#!/bin/sh
case "$*" in *envai-macos) ;; *) exec page-curl "$@" ;; esac
while [ "$1" != -o ]; do shift; done
printf '#!/bin/sh' >"$2"
exit {code}
"#
        );
        mac.stub("curl", &half);
        mac.refuses(why);
    }
}

#[test]
fn two_empty_checksums_are_not_a_match() {
    let mac = Mac::new();
    fs::write(mac.asset("envai-macos.sha256"), "").unwrap();
    mac.stub("shasum", "#!/bin/sh\nexit 1\n");
    mac.stub("sha256sum", "#!/bin/sh\nexit 1\n");
    mac.refuses("checksum");
}

/// A checksum program that answers `sum` for any file.
fn summing(sum: &str) -> String {
    format!("#!/bin/sh\necho '{sum}  file'\n")
}

#[test]
fn sha256sum_counts_where_there_is_one() {
    let mac = Mac::new();
    let sum = "ab".repeat(32);
    mac.sums(&format!("{sum}  envai-macos\n"));
    mac.stub("sha256sum", &summing(&sum));
    mac.stub("shasum", "#!/bin/sh\nexit 1\n");
    mac.ok();
    assert_eq!(mac.installed().as_deref(), Some(PROGRAM));
}

/// Only the programs the script needs, and no sha256sum among them.
#[test]
fn without_sha256sum_shasum_counts() {
    for (said, works) in [
        (hex::encode(Sha256::digest(PROGRAM)), true),
        ("cd".repeat(32), false),
    ] {
        let mac = Mac::new();
        let tools = mac.world.home.join("tools");
        fs::create_dir_all(&tools).unwrap();
        for tool in ["cut", "mkdir", "cp", "chmod", "mv", "rm", "mktemp", "curl"] {
            let found = Command::new("/bin/sh")
                .args(["-c", &format!("command -v {tool}")])
                .output()
                .unwrap();
            let found = String::from_utf8(found.stdout).unwrap();
            symlink(found.trim(), tools.join(tool)).unwrap();
        }
        mac.stub("shasum", &summing(&said));
        let stubs = mac.world.home.join("stubs");
        let mac = mac.set("PATH", &format!("{}:{}", stubs.display(), tools.display()));
        if works {
            mac.ok();
        } else {
            mac.refuses("checksum");
        }
    }
}

#[test]
fn without_a_temporary_folder_nothing_is_fetched() {
    let mac = Mac::new();
    mac.stub("mktemp", "#!/bin/sh\nexit 1\n");
    mac.stub("curl", "#!/bin/sh\ntouch \"$HOME/asked\"\nexit 1\n");
    mac.refuses("temporary folder");
    assert!(!mac.world.home.join("asked").exists());
}

#[test]
fn a_program_this_mac_cannot_run_is_not_installed() {
    let mac = Mac::new();
    mac.publish(NEWEST, "#!/bin/sh\nexit 126\n");
    mac.refuses("this Mac cannot run");
}

#[test]
fn only_a_computer_of_a_known_kind() {
    for (system, machine) in [
        ("Darwin", "ppc"),
        ("Linux", "riscv64"),
        ("Linux", "i686"),
        ("FreeBSD", "amd64"),
    ] {
        let mac = Mac::new();
        mac.computer(system, machine);
        mac.refuses(&format!("no envai for {machine} on {system}"));
    }
}

/// Every file is published, so each computer must pick its own.
#[test]
fn each_computer_installs_the_file_built_for_it() {
    for (system, machine, file) in [
        ("Darwin", "arm64", "envai-macos"),
        ("Darwin", "x86_64", "envai-macos"),
        ("Linux", "x86_64", "envai-linux-x64"),
        ("Linux", "aarch64", "envai-linux-arm64"),
        ("Linux", "arm64", "envai-linux-arm64"),
    ] {
        let mac = Mac::new();
        for each in ["envai-macos", "envai-linux-x64", "envai-linux-arm64"] {
            let program = format!("#!/bin/sh\n# {each}\necho envai 9.9.9\n");
            mac.publish_as(NEWEST, each, &program);
        }
        mac.computer(system, machine);
        mac.ok();
        let installed = mac.installed().unwrap();
        assert!(
            installed.contains(&format!("# {file}\n")),
            "{system} {machine}: {installed}"
        );
    }
}

#[test]
fn a_program_a_linux_computer_cannot_run_is_named_so() {
    let mac = Mac::new();
    mac.publish_as(NEWEST, "envai-linux-x64", "#!/bin/sh\nexit 126\n");
    mac.computer("Linux", "x86_64");
    mac.refuses("this computer cannot run");
}

#[test]
fn nothing_weaker_than_https() {
    let mac = Mac::new();
    mac.stub("curl", "#!/bin/sh\ntouch \"$HOME/asked\"\nexit 1\n");
    let mac = mac.set("ENVAI_RELEASES", "http://127.0.0.1:9/r");
    mac.refuses("over https");
    assert!(
        !mac.world.home.join("asked").exists(),
        "nothing is even asked"
    );
    let mac = Mac::new();
    mac.stub("curl", "#!/bin/sh\necho \"$@\" >&2\nexit 1\n");
    mac.set("ENVAI_RELEASES", "https://127.0.0.1:9/r")
        .refuses("--proto =https");
}

#[test]
fn a_folder_in_its_place_or_a_closed_one_is_left_alone() {
    let mac = Mac::new();
    fs::create_dir_all(mac.dir().join("envai/keep")).unwrap();
    mac.refuses("is a folder");
    assert!(mac.dir().join("envai/keep").exists());
    let mac = Mac::new();
    fs::create_dir_all(mac.dir()).unwrap();
    fs::set_permissions(mac.dir(), fs::Permissions::from_mode(0o555)).unwrap();
    mac.refuses("cannot write");
    let mac = Mac::new();
    mac.world.write(".local", "a file");
    mac.refuses("cannot create");
}

#[test]
fn a_script_cut_off_anywhere_installs_nothing() {
    let mac = Mac::new();
    let text = fs::read(script()).unwrap();
    let end = String::from_utf8_lossy(&text).trim_end().len();
    for cut in (0..end).step_by(97).chain([end - 1, end - 4]) {
        mac.run_script(&text[..cut]);
        assert_eq!(mac.installed(), None, "cut at {cut}");
    }
}

#[test]
fn the_readme_and_the_script_give_one_address() {
    let readme = fs::read_to_string(script().with_file_name("README.md")).unwrap();
    let text = fs::read_to_string(script()).unwrap();
    let line = text
        .lines()
        .find(|line| line.contains("curl -fsSL https"))
        .unwrap();
    assert!(
        readme.contains(line.trim_start_matches(['#', ' '])),
        "{line}"
    );
    // The public home's own copy, not the one of where it is built.
    let home = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/");
    let address = format!("https://raw.githubusercontent.com/{home}/main/install.sh");
    assert!(line.contains(&address), "{line}");
}

/// One public home: the formula's homepage, the one written and the one
/// the script prints, is the crate's `repository`, while its download stays
/// on the releases of GitLab.
#[test]
fn the_formula_s_homepage_is_the_crate_s_repository() {
    let home = format!("homepage \"{}\"", env!("CARGO_PKG_REPOSITORY"));
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/formula.sh");
    let output = Command::new("sh")
        .arg(script)
        .args(["1.0.0", &"ab".repeat(32)])
        .output()
        .unwrap();
    let printed = String::from_utf8(output.stdout).unwrap();
    let written =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Formula/envai.rb")).unwrap();
    for formula in [&printed, &written] {
        assert!(formula.contains(&home), "{formula}");
        assert!(
            formula.contains("url \"https://gitlab.com/dryaglin.andrei/envai/-/releases/"),
            "{formula}"
        );
    }
}

/// `brew install` takes what the formula names.
#[test]
fn the_formula_names_the_version_and_its_checksum() {
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/scripts/formula.sh");
    let sha = "ab".repeat(32);
    let run = |args: &[&str]| {
        let output = Command::new("sh").arg(script).args(args).output().unwrap();
        let printed = String::from_utf8(output.stdout).unwrap();
        output.status.success().then_some(printed)
    };
    let formula = run(&["1.20.3", &sha]).unwrap();
    assert!(formula.contains("/releases/v1.20.3/downloads/envai-macos\""));
    assert!(formula.contains(&format!("sha256 \"{sha}\"")));
    assert!(formula.contains("#{bin}/envai --version"));
    assert!(formula.contains("  depends_on \"terminal-notifier\"\n"));
    for bad in [
        &["1.20.3"][..],
        &["", &sha],
        &["1.2\"", &sha],
        &["1.20.3", &sha[1..]],
        &["1.20.3", &format!("{}Z", &sha[1..])],
    ] {
        assert_eq!(run(bad), None, "{bad:?}");
    }
}

/// The key and fingerprint the script trusts are envai's own, as `envai
/// upgrade` trusts them; the tests swap in theirs only where they run it.
#[test]
fn the_script_trusts_the_maintainer_s_key_alone() {
    let text = fs::read_to_string(script()).unwrap();
    assert!(text.contains(release_key().trim_end()));
    assert!(text.contains(&format!("FINGERPRINT={ENVAI_FINGERPRINT}\n")));
    assert_eq!(text.matches("BEGIN PGP PUBLIC KEY BLOCK").count(), 1);
}

#[test]
fn a_signed_release_is_installed_where_gpg_checks_it() {
    let mac = Mac::new();
    mac.with_gpg();
    let output = mac.run();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(!said.contains("gpg is not on"), "{said}");
    assert_eq!(mac.installed().as_deref(), Some(PROGRAM));
}

#[test]
fn a_signature_by_another_key_is_refused() {
    let mac = Mac::new();
    mac.with_gpg();
    let sums = fs::read_to_string(mac.asset("envai-macos.sha256")).unwrap();
    fs::write(
        mac.asset("envai-macos.sha256.asc"),
        stranger_key().sign(&sums),
    )
    .unwrap();
    mac.refuses("not signed by its maintainer");
}

#[test]
fn a_release_changed_after_signing_is_refused() {
    let mac = Mac::new();
    mac.with_gpg();
    let signed = fs::read(mac.asset("envai-macos.sha256.asc")).unwrap();
    mac.publish(NEWEST, "#!/bin/sh\necho evil 9.9.9\n");
    fs::write(mac.asset("envai-macos.sha256.asc"), signed).unwrap();
    mac.refuses("not signed by its maintainer");
}

#[test]
fn a_missing_or_broken_signature_is_refused() {
    let mac = Mac::new();
    mac.with_gpg();
    fs::write(mac.asset("envai-macos.sha256.asc"), "not a signature").unwrap();
    mac.refuses("not signed by its maintainer");
    fs::remove_file(mac.asset("envai-macos.sha256.asc")).unwrap();
    mac.refuses("has no signature");
}

/// gpg says the signature is good, but by a key of another fingerprint.
#[test]
fn only_the_pinned_fingerprint_counts() {
    let mac = Mac::new();
    mac.with_gpg();
    let real = fs::read_to_string(mac.world.home.join("stubs/gpg")).unwrap();
    let real = real.lines().nth(1).unwrap().to_owned();
    let other = "0".repeat(40);
    mac.stub(
        "gpg",
        &format!(
            "#!/bin/sh\ncase \"$*\" in *--verify*) echo \"[GNUPG:] VALIDSIG {other} x\"; exit 0;; esac\n{real}\n"
        ),
    );
    mac.refuses("not signed by its maintainer");
}

#[test]
fn a_gpg_that_cannot_read_the_key_installs_nothing() {
    let mac = Mac::new();
    mac.with_gpg();
    let real = fs::read_to_string(mac.world.home.join("stubs/gpg")).unwrap();
    let real = real.lines().nth(1).unwrap().to_owned();
    mac.stub(
        "gpg",
        &format!("#!/bin/sh\ncase \"$*\" in *--dearmor*) exit 2;; esac\n{real}\n"),
    );
    mac.refuses("cannot read the release key");
}

/// Without gpg the checksum still counts, and the user is told what was not
/// checked; a release of before 0.17.0 was never signed.
#[test]
fn without_gpg_or_before_signing_only_the_checksum_counts() {
    let mac = Mac::new();
    mac.without_gpg();
    fs::remove_file(mac.asset("envai-macos.sha256.asc")).unwrap();
    let output = mac.run();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{said}");
    assert!(
        said.contains("the maintainer's signature was not"),
        "{said}"
    );
    fs::write(mac.asset("envai-macos"), "#!/bin/sh\necho evil\n").unwrap();
    mac.refuses("checksum");

    for (version, signed) in [
        ("0.16.9", false),
        ("0.17.0", true),
        ("1.0", true),
        ("0.9", false),
    ] {
        let mac = Mac::new().set("ENVAI_VERSION", version);
        mac.with_gpg();
        mac.publish(
            &format!("v{version}"),
            &format!("#!/bin/sh\necho envai {version}\n"),
        );
        fs::remove_file(mac.world.home.join(format!(
            "releases/v{version}/downloads/envai-macos.sha256.asc"
        )))
        .unwrap();
        match signed {
            true => mac.refuses("has no signature"),
            false => {
                let output = mac.run();
                let said = String::from_utf8_lossy(&output.stderr);
                assert!(output.status.success(), "{version}: {said}");
                assert!(!said.contains("gpg"), "{version}: {said}");
            }
        }
    }
}
