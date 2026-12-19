#![allow(dead_code)]

pub mod cli;

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use anyhow::{Result, bail};
use envai::core::agent::AgentKind;
use envai::core::confine::passing;
use envai::core::fsutil::{tilde, when_not_busy};
use envai::core::install::{InstallProgress, Installer, Origin, SignatureCheck};
use envai::core::nest::Nest;
use envai::core::os::{Os, Places};
use envai::core::paths::Paths;
use envai::core::platform::Platform;
use envai::core::registry::Record;
use envai::core::release::{Line, ReleaseSource, Version};
use envai::core::release_key::ReleaseKey;
use envai::core::signed::SignedReleases;
use envai::core::trash::Trash;
use pgp::composed::{
    ArmorOptions, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedPublicKey,
    SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::types::{KeyDetails, Password};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// `program args…` started under a terminal of its own, by `script`, with
/// `like`'s environment and nothing else. `script` takes its command one way
/// on macOS and another on Linux (util-linux), where it starts the command
/// through `$SHELL`: there `/bin/sh` does, and the command gets `like`'s.
pub fn at_a_terminal(like: &Command, program: &str, args: &[&str]) -> Command {
    let mut script = Command::new("/usr/bin/script");
    script.env_clear();
    for (name, value) in like.get_envs() {
        if let Some(value) = value {
            script.env(name, value);
        }
    }
    if cfg!(target_os = "macos") {
        script.args(["-q", "/dev/null", program]).args(args);
        return script;
    }
    let quoted = |word: &str| format!("'{}'", word.replace('\'', "'\\''"));
    let shell = like
        .get_envs()
        .find(|(name, _)| *name == "SHELL")
        .and_then(|(_, value)| value)
        .map(|value| format!("SHELL={} ", quoted(&value.to_string_lossy())))
        .unwrap_or_default();
    let line: Vec<String> = std::iter::once(program)
        .chain(args.iter().copied())
        .map(quoted)
        .collect();
    let line = format!("{shell}exec {}", line.join(" "));
    script.env("SHELL", "/bin/sh");
    script.args(["-qec", &line, "/dev/null"]);
    script
}

/// Runs a program this test wrote a moment ago. Another test's fork may
/// still hold the handle it was written through, and until that child starts
/// its own program Linux refuses this one as busy.
pub fn fresh(command: &mut Command) -> Output {
    when_not_busy(|| command.output()).unwrap()
}

/// A home folder of its own for each test.
pub struct World {
    dir: TempDir,
    pub home: PathBuf,
    pub paths: Paths,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir(passing(&Nest::at(&self.root())));
    }
}

/// Writes a script that a test starts right after. Another program writes
/// it: a file this one held open for writing would be held by every child
/// that the tests beside it fork meanwhile, and Linux starts no program
/// that is still open for writing.
pub fn write_script(file: &Path, text: &str) {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", "cat > \"$1\"", "sh"])
        .arg(file)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut script = writer.stdin.take().unwrap();
    script.write_all(text.as_bytes()).unwrap();
    drop(script);
    assert!(writer.wait().unwrap().success(), "{}", file.display());
}

impl World {
    /// The world lies in Cargo's folder for test files, never in the
    /// system's temporary folder itself: `/tmp` and `TMPDIR` are places
    /// nobody is at work in (`sessions::passing_places`). Cargo's folder
    /// may lie under `/tmp` all the same, even under Claude's own place
    /// there: a home in a passing place is still where people work, and
    /// the walls shut what is beside it, not it.
    pub fn new() -> Self {
        let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
        let home = dir.path().canonicalize().unwrap().join("home");
        fs::create_dir_all(home.join("work/app")).unwrap();
        let paths = Paths::new(&home, None);
        // The judge is on by default: no test asks one unless it sets it.
        let scan = paths.config_dir.join("scan");
        fs::create_dir_all(&scan).unwrap();
        fs::write(scan.join("settings.json"), r#"{"judge": "off"}"#).unwrap();
        // The watch is turned on by `init`: no test reaches the system's
        // own launchctl or systemctl unless it fakes them and says so.
        fs::write(scan.join("watch.json"), r#"{"turned_off": true}"#).unwrap();
        Self { dir, home, paths }
    }

    /// `place` as a person writes it, `~/...`.
    pub fn shown(&self, place: &Path) -> String {
        tilde(place, &self.home)
    }

    /// `place` under the home folder, as `write` takes it.
    pub fn under_home(&self, place: &Path) -> String {
        let under = place.strip_prefix(&self.home).unwrap();
        under.to_str().unwrap().to_owned()
    }

    /// Stand-ins for the programs Claude's sandbox needs on Linux, in `dir`
    /// under the home folder, which a test puts on `PATH`: a confined
    /// session is refused without them.
    pub fn sandbox_programs(&self, dir: &str) -> PathBuf {
        for program in envai::core::sandbox::LINUX_NEEDS {
            let file = self.write(&format!("{dir}/{program}"), "#!/bin/sh\n");
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
        }
        self.home.join(dir)
    }

    /// A `PATH` with the sandbox's programs on it, and the system's.
    pub fn sandbox_path(&self) -> String {
        let dir = self.sandbox_programs("sandbox");
        format!("{}:/usr/bin:/bin", dir.display())
    }

    /// `name` in envai's cache, as `write` takes it.
    pub fn cache(&self, name: &str) -> String {
        self.under_home(&self.paths.cache_dir.join(name))
    }

    /// The places `os` keeps things in, under this home folder.
    pub fn paths_of(&self, os: Os) -> Paths {
        Paths::with(&self.home, None, Places::of(os, &self.home, |_| None))
    }

    /// This system's Trash under the home folder.
    pub fn trash(&self) -> &Trash {
        &self.paths.places.trash
    }

    /// Where a thing put into the Trash as `name` lies.
    pub fn trashed(&self, name: &str) -> PathBuf {
        match self.trash() {
            Trash::Mac(dir) => dir.join(name),
            Trash::Freedesktop(dir) => dir.join("files").join(name),
        }
    }

    pub fn root(&self) -> PathBuf {
        self.home.join("work/app")
    }

    /// A temporary folder of the world's own, for envai's `TMPDIR`: the
    /// system's is a place nobody is at work in.
    pub fn temp(&self) -> PathBuf {
        let temp = self.home.with_file_name("tmp");
        fs::create_dir_all(&temp).unwrap();
        temp
    }

    pub fn nest(&self) -> Nest {
        let nest = Nest::at(&self.root());
        nest.create().unwrap();
        nest
    }

    pub fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        match text.starts_with("#!") {
            true => write_script(&file, text),
            false => fs::write(&file, text).unwrap(),
        }
        file
    }

    pub fn installer<'a>(
        &self,
        releases: &'a FakeReleases,
        signature: &'a FakeSignature,
    ) -> Installer<'a> {
        Installer {
            releases: SignedReleases {
                source: releases,
                key: test_key().pinned(),
                platform: Platform::here().unwrap(),
            },
            signature,
            cache_dir: self.paths.cache_dir.clone(),
            official_versions: self.paths.official_versions(),
        }
    }

    /// A nest whose Claude is a shell script.
    pub fn installed(&self, script: &str) -> (Nest, Record) {
        let nest = self.nest();
        let record = self.install(&nest, script);
        (nest, record)
    }

    pub fn install(&self, nest: &Nest, script: &str) -> Record {
        let releases = FakeReleases::of(script.as_bytes());
        let signature = FakeSignature::valid();
        let installed = self
            .installer(&releases, &signature)
            .install(nest, &version("2.1.330"), &envai::core::install::Quiet)
            .unwrap();
        // A file's time on Linux moves in steps of 4 ms, unlike on a Mac.
        std::thread::sleep(std::time::Duration::from_millis(20));
        Record {
            agent: AgentKind::Claude,
            config: Default::default(),
            installed: Some(installed),
        }
    }
}

/// A Claude transcript's body as Claude writes it: every line that is a
/// JSON object records the folder the session ran in, unless it names one.
pub fn in_folder(folder: &Path, lines: &[String]) -> String {
    let recorded = |line: &String| match serde_json::from_str::<serde_json::Value>(line) {
        Ok(mut event) if event.is_object() && event.get("cwd").is_none() => {
            event["cwd"] = folder.to_string_lossy().into();
            event.to_string()
        }
        _ => line.clone(),
    };
    lines.iter().map(recorded).collect::<Vec<_>>().join("\n") + "\n"
}

/// The organization test accounts sign in to: profiles of one email are
/// one account, as when a person has one organization.
pub const TEST_ORGANIZATION: &str = "0e9a7c1d-0000-4000-8000-00000000f00d";

/// Signs the Claude profile `profile_rel` in to `email` in the test
/// organization; the usual profile's file lies beside its folder.
pub fn write_account(world: &World, profile_rel: &str, email: &str) {
    write_account_in(world, profile_rel, email, Some(TEST_ORGANIZATION));
}

/// Signs the Claude profile in to `email` in `organization`, or in none.
pub fn write_account_in(world: &World, profile_rel: &str, email: &str, organization: Option<&str>) {
    let mut account = serde_json::json!({ "emailAddress": email });
    if let Some(organization) = organization {
        account["organizationUuid"] = organization.into();
    }
    let json = serde_json::json!({ "oauthAccount": account }).to_string();
    match profile_rel {
        ".claude" => {
            world.write(".claude/.keep", "");
            world.write(".claude.json", &json);
        }
        _ => {
            world.write(&format!("{profile_rel}/.claude.json"), &json);
        }
    }
}

pub fn version(raw: &str) -> Version {
    raw.parse().unwrap()
}

pub fn env(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
    pairs
        .iter()
        .map(|(name, value)| (name.into(), value.into()))
        .collect()
}

pub fn args(list: &[&str]) -> Vec<OsString> {
    list.iter().map(OsString::from).collect()
}

pub struct FakeReleases {
    pub published: Vec<u8>,
    pub served: Vec<u8>,
    pub downloads: Cell<u32>,
}

impl FakeReleases {
    pub fn of(bytes: &[u8]) -> Self {
        Self {
            published: bytes.into(),
            served: bytes.into(),
            downloads: Cell::new(0),
        }
    }
}

impl ReleaseSource for FakeReleases {
    fn newest(&self, line: Line) -> Result<Version> {
        match line {
            Line::Stable => "2.1.330",
            Line::Latest => "2.1.333",
        }
        .parse()
    }

    fn manifest(&self, _: &Version) -> Result<String> {
        Ok(manifest(&self.published))
    }

    fn manifest_signature(&self, version: &Version) -> Result<Option<String>> {
        Ok(Some(test_key().sign(&self.manifest(version)?)))
    }

    fn open(&self, _: &Version, _: Platform) -> Result<Box<dyn Read>> {
        self.downloads.set(self.downloads.get() + 1);
        Ok(Box::new(Cursor::new(self.served.clone())))
    }
}

/// A manifest as Anthropic writes one, promising `binary` for every
/// platform.
pub fn manifest(binary: &[u8]) -> String {
    let entry = serde_json::json!({
        "binary": "claude",
        "checksum": hex::encode(Sha256::digest(binary)),
        "size": binary.len(),
    });
    let names = [
        "darwin-arm64",
        "darwin-x64",
        "linux-arm64",
        "linux-x64",
        "linux-arm64-musl",
        "linux-x64-musl",
    ];
    let platforms: serde_json::Map<_, _> = names
        .iter()
        .map(|name| (name.to_string(), entry.clone()))
        .collect();
    serde_json::json!({ "version": "2.1.330", "platforms": platforms }).to_string()
}

/// A signing key of the tests' own, made once for each test program: what it
/// signs passes only where an installer was told to trust it.
pub struct TestKey {
    secret: SignedSecretKey,
}

/// The key the installers of the tests trust.
pub fn test_key() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(TestKey::new)
}

/// Another one, which nobody trusts.
pub fn stranger_key() -> &'static TestKey {
    static KEY: OnceLock<TestKey> = OnceLock::new();
    KEY.get_or_init(TestKey::new)
}

impl TestKey {
    fn new() -> Self {
        let mut params = SecretKeyParamsBuilder::default();
        params
            .key_type(KeyType::Ed25519Legacy)
            .can_certify(true)
            .can_sign(true)
            .primary_user_id("Test Release Signing <test@example.invalid>".into());
        let secret = params
            .build()
            .unwrap()
            .generate(rand::thread_rng())
            .unwrap();
        Self { secret }
    }

    pub fn armored(&self) -> String {
        let public = SignedPublicKey::from(self.secret.clone());
        public.to_armored_string(ArmorOptions::default()).unwrap()
    }

    pub fn fingerprint(&self) -> String {
        hex::encode_upper(self.secret.fingerprint().as_bytes())
    }

    /// This key, trusted by its own fingerprint.
    pub fn pinned(&self) -> ReleaseKey {
        ReleaseKey::pinned(self.armored(), self.fingerprint())
    }

    /// A detached signature over `text`, armored.
    pub fn sign(&self, text: &str) -> String {
        let signature = DetachedSignature::sign_binary_data(
            rand::thread_rng(),
            &self.secret.primary_key,
            &Password::empty(),
            HashAlgorithm::Sha256,
            text.as_bytes(),
        )
        .unwrap();
        signature
            .to_armored_string(ArmorOptions::default())
            .unwrap()
    }
}

pub struct FakeSignature {
    valid: bool,
}

impl FakeSignature {
    pub fn valid() -> Self {
        Self { valid: true }
    }

    pub fn forged() -> Self {
        Self { valid: false }
    }
}

impl SignatureCheck for FakeSignature {
    fn check(&self, _: &Path) -> Result<()> {
        if self.valid {
            Ok(())
        } else {
            bail!("not signed")
        }
    }
}

#[derive(Default)]
pub struct Watched {
    pub origin: RefCell<Option<Origin>>,
    pub bytes: Cell<u64>,
}

impl InstallProgress for Watched {
    fn found(&self, _: &Version, origin: Origin, _: u64) {
        self.origin.replace(Some(origin));
    }

    fn downloaded(&self, bytes: u64) {
        self.bytes.set(self.bytes.get() + bytes);
    }
}

/// Everything left in a folder that looks like an unfinished write.
pub fn leftovers(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    read.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "tmp"))
        .collect()
}

pub fn git(dir: &Path, args: &[&str]) {
    let done = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

/// A process `ps` shows as an agent with what it was asked, holding a file of
/// its profile open, as a real one holds its databases.
#[cfg(target_os = "macos")]
pub struct Working(pub std::process::Child);

#[cfg(target_os = "macos")]
impl Working {
    const SCRIPT: &str = r#"open(my $held, "<", $ARGV[1]) or die; $0 = $ARGV[0]; sleep 30"#;

    pub fn on(held: &Path, folder: &Path, args: &str) -> Self {
        let child = Command::new("/usr/bin/perl")
            .args(["-e", Self::SCRIPT, args, held.to_str().unwrap()])
            .current_dir(folder)
            .stdin(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let named = Self(child);
        let shown = |pid: u32| {
            let mut ps = Command::new("/bin/ps");
            let said = ps.args(["-o", "args=", "-p", &pid.to_string()]).output();
            String::from_utf8(said.unwrap().stdout).unwrap()
        };
        for _ in 0..100 {
            if shown(named.0.id()).starts_with(args) {
                return named;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        panic!("{args} never showed");
    }
}

#[cfg(target_os = "macos")]
impl Drop for Working {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
