#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use claude_nest::core::install::{InstallProgress, Installer, Origin, SignatureCheck};
use claude_nest::core::nest::Nest;
use claude_nest::core::paths::Paths;
use claude_nest::core::registry::Record;
use claude_nest::core::release::{Artifact, Channel, ReleaseSource, Version};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

/// A home folder of its own for each test.
pub struct World {
    dir: TempDir,
    pub home: PathBuf,
    pub paths: Paths,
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
        let releases = FakeReleases::of(script.as_bytes());
        let signature = FakeSignature::valid();
        let installed = self
            .installer(&releases, &signature)
            .install(
                &nest,
                &version("2.1.330"),
                &claude_nest::core::install::Quiet,
            )
            .unwrap();
        (
            nest,
            Record {
                config: Default::default(),
                installed: Some(installed),
            },
        )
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
    fn resolve(&self, _: &Channel) -> Result<Version> {
        "2.1.330".parse()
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
