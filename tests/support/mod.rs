#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use anyhow::{Result, bail};
use envai::core::agent::AgentKind;
use envai::core::confine::passing;
use envai::core::fsutil::when_not_busy;
use envai::core::install::{InstallProgress, Installer, Origin, SignatureCheck};
use envai::core::nest::Nest;
use envai::core::paths::Paths;
use envai::core::registry::Record;
use envai::core::release::{Artifact, Line, ReleaseSource, Version};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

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

impl World {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap().join("home");
        fs::create_dir_all(home.join("work/app")).unwrap();
        let paths = Paths::new(&home, None);
        Self { dir, home, paths }
    }

    pub fn root(&self) -> PathBuf {
        self.home.join("work/app")
    }

    pub fn nest(&self) -> Nest {
        let nest = Nest::at(&self.root());
        nest.create().unwrap();
        nest
    }

    pub fn write(&self, path: &str, text: &str) -> PathBuf {
        let file = self.home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }

    pub fn installer<'a>(
        &self,
        releases: &'a FakeReleases,
        signature: &'a FakeSignature,
    ) -> Installer<'a> {
        Installer {
            releases,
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

    fn artifact(&self, _: &Version) -> Result<Artifact> {
        Ok(Artifact {
            sha256: hex::encode(Sha256::digest(&self.published)),
            size: self.published.len() as u64,
        })
    }

    fn open(&self, _: &Version) -> Result<Box<dyn Read>> {
        self.downloads.set(self.downloads.get() + 1);
        Ok(Box::new(Cursor::new(self.served.clone())))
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
