use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::fsutil::{private_dir, temp_sibling};
use super::nest::Nest;
use super::os::{Os, THIS_COMPUTER};
use super::release::{Artifact, Version};
use super::signed::SignedReleases;

/// Enough of a file's identity to notice that somebody replaced it without
/// reading 400 MB on every launch. A change of content moves `ctime`, which
/// no program can set back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stamp {
    pub size: u64,
    pub inode: u64,
    pub ctime: i64,
    pub ctime_nanos: i64,
}

impl Stamp {
    pub fn of(path: &Path) -> Result<Self> {
        let meta = fs::symlink_metadata(path).with_context(|| {
            format!("there is no Claude at {}. Run envai update", path.display())
        })?;
        if !meta.is_file() {
            bail!("{} is not a file", path.display())
        }
        Ok(Self {
            size: meta.size(),
            inode: meta.ino(),
            ctime: meta.ctime(),
            ctime_nanos: meta.ctime_nsec(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Installed {
    pub version: Version,
    pub sha256: String,
    pub stamp: Stamp,
}

/// Says whether a binary really comes from its publisher.
pub trait SignatureCheck {
    fn check(&self, binary: &Path) -> Result<()>;
}

/// Anthropic's signature, as macOS itself verifies it.
pub struct AnthropicSignature;

const REQUIREMENT: &str = "anchor apple generic and identifier \"com.anthropic.claude-code\" \
                           and certificate leaf[subject.OU] = \"Q6L2SF6YDW\"";

impl SignatureCheck for AnthropicSignature {
    fn check(&self, binary: &Path) -> Result<()> {
        let output = Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(format!("-R={REQUIREMENT}"))
            .arg(binary)
            .stdin(Stdio::null())
            .output()
            .context("cannot run codesign")?;
        if output.status.success() {
            return Ok(());
        }
        bail!(
            "{} is not signed by Anthropic; it was not installed",
            binary.display()
        )
    }
}

/// On Linux Anthropic signs no binary, only the manifest of a release, so
/// there is nothing to check here: the checksum the binary was matched to
/// came from a manifest whose signature held, and a version without one is
/// never installed on Linux.
pub struct VouchedByManifest;

impl SignatureCheck for VouchedByManifest {
    fn check(&self, _: &Path) -> Result<()> {
        Ok(())
    }
}

/// What checks a binary's own signature on `os`.
pub fn binary_signature(os: Os) -> &'static dyn SignatureCheck {
    match os {
        Os::Mac => &AnthropicSignature,
        Os::Linux => &VouchedByManifest,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Cache,
    OnThisMac,
    Download,
}

/// What a person waiting for the install is told.
pub trait InstallProgress {
    fn found(&self, _version: &Version, _origin: Origin, _size: u64) {}
    fn downloaded(&self, _bytes: u64) {}
}

pub struct Quiet;
impl InstallProgress for Quiet {}

pub struct Installer<'a> {
    pub releases: SignedReleases<'a>,
    pub signature: &'a dyn SignatureCheck,
    pub cache_dir: PathBuf,
    pub official_versions: PathBuf,
}

impl Installer<'_> {
    /// Puts the version into the nest. The copy is a clone where the disk
    /// can make one (APFS, Btrfs, XFS), so a tenth folder with the same
    /// version takes no more disk than the first.
    pub fn install(
        &self,
        nest: &Nest,
        version: &Version,
        progress: &dyn InstallProgress,
    ) -> Result<Installed> {
        let (cached, artifact) = self.kept(version, progress)?;
        self.place(&cached, nest, version, &artifact)
    }

    /// Keeps the version in envai's store, checked and signed, where a
    /// profile takes it from at once; the place it is kept.
    pub fn keep(&self, version: &Version, progress: &dyn InstallProgress) -> Result<PathBuf> {
        self.kept(version, progress).map(|(cached, _)| cached)
    }

    fn kept(
        &self,
        version: &Version,
        progress: &dyn InstallProgress,
    ) -> Result<(PathBuf, Artifact)> {
        let artifact = self.releases.artifact(version)?;
        let cached = self.cached(version, &artifact, progress)?;
        self.signature.check(&cached)?;
        Ok((cached, artifact))
    }

    /// Drops the kept copy of a version nothing uses any more: a Claude that
    /// follows the usual one would otherwise leave 400 MB behind each time.
    pub fn forget(&self, version: &Version) {
        let _ = fs::remove_file(self.cache_dir.join(version.to_string()));
    }

    fn cached(
        &self,
        version: &Version,
        artifact: &Artifact,
        progress: &dyn InstallProgress,
    ) -> Result<PathBuf> {
        let cached = self.cache_dir.join(version.to_string());
        if matches(&cached, artifact) {
            progress.found(version, Origin::Cache, artifact.size);
            return Ok(cached);
        }
        private_dir(&self.cache_dir)?;
        let partial = temp_sibling(&cached);
        let fetched = self.fetch(version, artifact, &partial, progress);
        let placed = fetched
            .and_then(|()| fs::rename(&partial, &cached).context("cannot keep the download"));
        if placed.is_err() {
            let _ = fs::remove_file(&partial);
        }
        placed.map(|()| cached)
    }

    fn fetch(
        &self,
        version: &Version,
        artifact: &Artifact,
        partial: &Path,
        progress: &dyn InstallProgress,
    ) -> Result<()> {
        let local = self.official_versions.join(version.to_string());
        if matches(&local, artifact) {
            progress.found(version, Origin::OnThisMac, artifact.size);
            fs::copy(&local, partial)
                .with_context(|| format!("cannot copy the Claude on {THIS_COMPUTER}"))?;
        } else {
            progress.found(version, Origin::Download, artifact.size);
            self.download(version, artifact, partial, progress)?;
        }
        if !matches(partial, artifact) {
            bail!("Claude {version} does not match its published checksum; it was not installed")
        }
        fs::set_permissions(partial, fs::Permissions::from_mode(0o700))?;
        Ok(())
    }

    fn download(
        &self,
        version: &Version,
        artifact: &Artifact,
        partial: &Path,
        progress: &dyn InstallProgress,
    ) -> Result<()> {
        let mut body = self.releases.open(version)?.take(artifact.size + 1);
        let mut file = File::create_new(partial)?;
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let read = body.read(&mut buffer).context("the download was cut off")?;
            if read == 0 {
                break;
            }
            file.write_all(&buffer[..read])?;
            progress.downloaded(read as u64);
        }
        file.sync_all()?;
        Ok(())
    }

    fn place(
        &self,
        cached: &Path,
        nest: &Nest,
        version: &Version,
        artifact: &Artifact,
    ) -> Result<Installed> {
        let binary = nest.binary();
        let next = temp_sibling(&binary);
        let placed = fs::copy(cached, &next).and_then(|_| fs::rename(&next, &binary));
        if let Err(error) = placed {
            let _ = fs::remove_file(&next);
            return Err(error).context("cannot put Claude into the folder");
        }
        Ok(Installed {
            version: version.clone(),
            sha256: artifact.sha256.clone(),
            stamp: Stamp::of(&binary)?,
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Integrity {
    Untouched,
    /// The same bytes in a new file, as after a restore from a backup.
    Moved(Stamp),
}

/// Whether the binary is still the one that was installed. Only a file that
/// looks different is read in full.
pub fn verify(nest: &Nest, installed: &Installed) -> Result<Integrity> {
    let binary = nest.binary();
    let stamp = Stamp::of(&binary)?;
    if stamp == installed.stamp {
        return Ok(Integrity::Untouched);
    }
    if sha256_of(&binary)? != installed.sha256 {
        bail!(
            "{} is not the Claude that was installed. Nothing was run. \
             Run envai update to install it again",
            binary.display()
        )
    }
    Ok(Integrity::Moved(stamp))
}

fn matches(path: &Path, artifact: &Artifact) -> bool {
    let right_size =
        fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() == artifact.size);
    right_size && sha256_of(path).is_ok_and(|sha| sha == artifact.sha256)
}

pub fn sha256_of(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("cannot read {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(hex::encode(hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}
