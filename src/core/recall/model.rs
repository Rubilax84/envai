//! Where the semantic rerank model lives and how `--get-model` downloads it.
//!
//! Uses macOS's own `curl` and `unzip`, by their full paths so that no
//! program of the same name earlier on `PATH` runs instead, and verifies the
//! pinned SHA-256 with `install::sha256_of` before unpacking anything.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};

use crate::core::install::sha256_of;

pub const MODEL_ID: &str = "multilingual-e5-small-614241f-int8";
pub const MODEL_URL: &str = "https://gitlab.com/api/v4/projects/dryaglin.andrei%2Fenvai/packages/generic/envai-recall-model/614241f/envai-recall-multilingual-e5-small-614241f-int8.zip";
pub const MODEL_SHA256: &str = "d74e7acdeaff23b7eafb6e66de922aa6ec8088bef7ee8affe670885e9e4430b6";

const MODEL_PACKAGE: &str = "model.mlpackage";
const TOKENIZER_FILE: &str = "tokenizer.json";
/// Waiting room beside the target so the last step is an atomic rename.
const STAGING: &str = ".download";
const ZIP_FILE: &str = "model.zip";
const UNPACKED: &str = "unpacked";
const CURL: &str = "/usr/bin/curl";
const UNZIP: &str = "/usr/bin/unzip";

#[derive(Debug, Clone)]
pub struct Package {
    pub url: String,
    pub sha256: String,
}

impl Package {
    pub fn default_model() -> Self {
        Self {
            url: MODEL_URL.to_owned(),
            sha256: MODEL_SHA256.to_owned(),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Already present under `models_dir`; nothing was downloaded.
    Present(PathBuf),
    Installed(PathBuf),
}

pub fn model_dir(models_dir: &Path) -> PathBuf {
    models_dir.join(MODEL_ID)
}

pub fn is_installed(models_dir: &Path) -> bool {
    holds_model(&model_dir(models_dir))
}

/// Whether `dir` holds a package and tokenizer envai can load, the base model's or a tuned one's.
pub fn holds_model(dir: &Path) -> bool {
    dir.join(MODEL_PACKAGE).is_dir() && dir.join(TOKENIZER_FILE).is_file()
}

pub fn unsupported_platform() -> anyhow::Error {
    anyhow!("the model runs on macOS only")
}

/// Downloads and unpacks `package` into `models_dir/<MODEL_ID>/` unless
/// already present. Never leaves a half-download behind.
pub fn install(package: &Package, models_dir: &Path) -> Result<Outcome> {
    if is_installed(models_dir) {
        return Ok(Outcome::Present(model_dir(models_dir)));
    }
    let staging = models_dir.join(STAGING);
    let result = fetch_into(package, models_dir, &staging);
    let _ = fs::remove_dir_all(&staging);
    result?;
    if is_installed(models_dir) {
        Ok(Outcome::Installed(model_dir(models_dir)))
    } else {
        bail!("the package unpacked, but it holds no model and tokenizer envai can use")
    }
}

fn fetch_into(package: &Package, models_dir: &Path, staging: &Path) -> Result<()> {
    let _ = fs::remove_dir_all(staging);
    fs::create_dir_all(staging).with_context(|| format!("cannot create {}", staging.display()))?;
    let zip = staging.join(ZIP_FILE);
    run(
        Command::new(CURL)
            .args(["--fail", "--location", "--progress-bar", "--output"])
            .arg(&zip)
            .arg(&package.url),
        "download the model",
    )?;
    let sum = sha256_of(&zip)?;
    if !sum.eq_ignore_ascii_case(&package.sha256) {
        bail!(
            "the download's checksum is {sum}, not {}: nothing was unpacked",
            package.sha256
        );
    }
    let unpacked = staging.join(UNPACKED);
    run(
        Command::new(UNZIP)
            .arg("-q")
            .arg(&zip)
            .arg("-d")
            .arg(&unpacked),
        "unpack the model",
    )?;
    move_model(&unpacked, models_dir)
}

fn move_model(from: &Path, models_dir: &Path) -> Result<()> {
    let source = from.join(MODEL_ID);
    if !source.is_dir() {
        bail!("the archive did not contain `{MODEL_ID}/`");
    }
    let target = model_dir(models_dir);
    if target.is_dir() {
        fs::remove_dir_all(&target)?;
    } else if target.exists() {
        fs::remove_file(&target)?;
    }
    fs::rename(&source, &target)
        .with_context(|| format!("cannot move the model into {}", target.display()))
}

pub(crate) fn run(command: &mut Command, what: &str) -> Result<()> {
    let status = command
        .status()
        .with_context(|| format!("cannot {what}: {:?} did not start", command.get_program()))?;
    if !status.success() {
        bail!(
            "cannot {what}: {:?} exited with {status}",
            command.get_program()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsupported_platform_reports_macos_only() {
        assert_eq!(
            unsupported_platform().to_string(),
            "the model runs on macOS only"
        );
    }

    #[test]
    fn already_present_returns_present_without_downloading() {
        let dir = tempfile::tempdir().unwrap();
        let models_dir = dir.path().join("models");
        let target = model_dir(&models_dir);
        fs::create_dir_all(target.join(MODEL_PACKAGE)).unwrap();
        fs::write(target.join(TOKENIZER_FILE), "{}").unwrap();

        // Unreachable URL proves nothing is downloaded when already present.
        let pkg = Package {
            url: "file:///nonexistent/should-not-be-read.zip".into(),
            sha256: "0".repeat(64),
        };
        assert_eq!(
            install(&pkg, &models_dir).unwrap(),
            Outcome::Present(target)
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn the_download_runs_the_system_s_own_curl_and_unzip() {
        for tool in [CURL, UNZIP] {
            assert!(
                Path::new(tool).is_absolute() && Path::new(tool).is_file(),
                "{tool}"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn model_id_matches_embed_crate() {
        assert_eq!(MODEL_ID, envai_embed::ID);
    }

    #[cfg(target_os = "macos")]
    fn make_test_zip(dir: &Path) -> (PathBuf, String) {
        let src = dir.join("src");
        let model = src.join(MODEL_ID);
        fs::create_dir_all(model.join(MODEL_PACKAGE)).unwrap();
        fs::write(model.join(MODEL_PACKAGE).join("Manifest.json"), "{}").unwrap();
        fs::write(model.join(TOKENIZER_FILE), "{}").unwrap();
        fs::write(model.join("LICENSE"), "MIT").unwrap();

        let zip = dir.join("model.zip");
        let status = Command::new("zip")
            .args(["-rq"])
            .arg(&zip)
            .arg(MODEL_ID)
            .current_dir(&src)
            .status()
            .unwrap();
        assert!(status.success());
        let sha = sha256_of(&zip).unwrap();
        (zip, sha)
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn installs_from_file_url_and_rejects_wrong_checksum_without_leftovers() {
        let dir = tempfile::tempdir().unwrap();
        let (zip, sha) = make_test_zip(dir.path());
        let url = format!("file://{}", zip.display());

        let models_dir = dir.path().join("models");

        // Wrong checksum: refuses, unpacks nothing, leaves no staging folder.
        let bad = Package {
            url: url.clone(),
            sha256: "0".repeat(64),
        };
        let err = install(&bad, &models_dir).unwrap_err().to_string();
        assert!(err.contains("nothing was unpacked"), "{err}");
        assert!(!model_dir(&models_dir).exists());
        assert!(!models_dir.join(STAGING).exists());

        // Matching checksum: installs and removes staging folder.
        let good = Package { url, sha256: sha };
        let outcome = install(&good, &models_dir).unwrap();
        assert_eq!(outcome, Outcome::Installed(model_dir(&models_dir)));
        assert!(is_installed(&models_dir));
        assert!(!models_dir.join(STAGING).exists());

        // Running again reports Present without re-downloading.
        let again = install(&bad, &models_dir).unwrap();
        assert_eq!(again, Outcome::Present(model_dir(&models_dir)));
    }
}
