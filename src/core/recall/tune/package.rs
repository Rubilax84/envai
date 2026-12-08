//! A tuned Core ML package as recall keeps it: in the models folder, in a
//! folder named after the digest of what it holds, readable by the user only
//! (the weights were learnt from their sessions).

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use crate::core::fsutil::PRIVATE_DIR;
use crate::core::install::sha256_of;
use crate::core::recall::active_model::TUNED_PREFIX;

/// What the model is: the compiled `.mlmodelc` Core ML makes beside it is not.
const HELD: [&str; 2] = ["model.mlpackage", "tokenizer.json"];
const DIGEST_CHARS: usize = 16;

/// The sha256 over every file the package holds, by relative path and the
/// file's own sha256, in path order; a link anywhere is refused, never followed.
pub fn digest(dir: &Path) -> Result<String> {
    let mut files = Vec::new();
    for name in HELD {
        collect(dir, &dir.join(name), &mut files)?;
    }
    files.sort();
    let mut hasher = Sha256::new();
    for (relative, path) in files {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        hasher.update(sha256_of(&path)?.as_bytes());
        hasher.update(b"\n");
    }
    Ok(hex::encode(hasher.finalize()))
}

fn collect(root: &Path, path: &Path, files: &mut Vec<(String, PathBuf)>) -> Result<()> {
    let found =
        fs::symlink_metadata(path).with_context(|| format!("cannot read {}", path.display()))?;
    if found.file_type().is_symlink() {
        bail!(
            "{} is a link; the package must hold its own files",
            path.display()
        );
    }
    if found.is_dir() {
        for entry in fs::read_dir(path)? {
            collect(root, &entry?.path(), files)?;
        }
    } else {
        let relative = path.strip_prefix(root)?.to_string_lossy().into_owned();
        files.push((relative, path.to_path_buf()));
    }
    Ok(())
}

/// Moves the package from `staging` into the models folder as
/// `tuned-<digest>`; its id.
pub fn install(staging: &Path, models_dir: &Path) -> Result<String> {
    let id = format!("{TUNED_PREFIX}{}", &digest(staging)?[..DIGEST_CHARS]);
    let target = models_dir.join(&id);
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(staging, &target)
        .with_context(|| format!("cannot move the tuned model into {}", target.display()))?;
    fs::set_permissions(&target, fs::Permissions::from_mode(PRIVATE_DIR))?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::active_model::valid_id;
    use crate::core::recall::model::holds_model;

    fn package(dir: &Path, weights: &str) {
        fs::create_dir_all(dir.join("model.mlpackage/Data")).unwrap();
        fs::write(dir.join("model.mlpackage/Data/weight.bin"), weights).unwrap();
        fs::write(dir.join("tokenizer.json"), "{}").unwrap();
    }

    #[test]
    fn the_digest_follows_the_weights_and_ignores_the_compiled_copy() {
        let root = tempfile::tempdir().unwrap();
        let (a, b) = (root.path().join("a"), root.path().join("b"));
        package(&a, "one");
        package(&b, "one");
        assert_eq!(digest(&a).unwrap(), digest(&b).unwrap());
        fs::create_dir(a.join("model.mlmodelc")).unwrap();
        fs::write(a.join("model.mlmodelc/x"), "compiled").unwrap();
        assert_eq!(digest(&a).unwrap(), digest(&b).unwrap());
        fs::write(b.join("model.mlpackage/Data/weight.bin"), "two").unwrap();
        assert_ne!(digest(&a).unwrap(), digest(&b).unwrap());
    }

    #[test]
    fn a_link_inside_the_package_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("p");
        package(&dir, "w");
        std::os::unix::fs::symlink("/etc/hosts", dir.join("model.mlpackage/Data/extra")).unwrap();
        assert!(digest(&dir).unwrap_err().to_string().contains("is a link"));
    }

    #[test]
    fn install_moves_it_under_its_digest_private_and_loadable() {
        let root = tempfile::tempdir().unwrap();
        let (staging, models) = (root.path().join("package"), root.path().join("models"));
        fs::create_dir(&models).unwrap();
        package(&staging, "w");
        let id = install(&staging, &models).unwrap();
        assert!(valid_id(&id), "{id}");
        assert!(!staging.exists());
        assert!(holds_model(&models.join(&id)));
        let mode = fs::metadata(models.join(&id)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
}
