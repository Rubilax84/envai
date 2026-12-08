//! `--tune`'s own folder and the Python environment in it. The folder is the
//! user's alone (0700); a venv found there is used only if nobody else could
//! have written it: not a link, owned by the user, not writable by the group
//! or others. The scripts are envai's own, written fresh on every run.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::lock::RunLock;
use super::python::Python;
use super::scratch::Scratch;
use crate::core::fsutil::{own_dir, private_dir, write_atomic};

pub const PYTHON: &str = "python3.13";
const VENV: &str = "venv";
const SCRIPTS: &str = "scripts";
pub(super) const TMP: &str = "tmp";
const OTHERS_WRITE: u32 = 0o022;

pub const REQUIREMENTS: &str = include_str!("../../../../scripts/recall-model/requirements.txt");
pub const TUNE_PY: &str = include_str!("../../../../scripts/recall-model/tune.py");
pub const CONVERT_PY: &str = include_str!("../../../../scripts/recall-model/convert.py");

pub struct TuneDir {
    root: PathBuf,
    user: u32,
    /// Python's TMPDIR, deleted with the run.
    tmp: Scratch,
    /// Declared last so it is dropped last: released only once `tmp` is gone.
    _lock: RunLock,
}

impl TuneDir {
    pub fn open(root: &Path, user: u32) -> Result<Self> {
        if let Some(parent) = root.parent() {
            private_dir(parent)?;
        }
        own_dir(root, user)?;
        // Before anything in the folder is touched: `Scratch::create` deletes
        // what it finds, which would be a running run's folder.
        let lock = RunLock::take(root)?;
        Ok(Self {
            root: root.to_path_buf(),
            user,
            tmp: Scratch::create(&root.join(TMP))?,
            _lock: lock,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn tmp(&self) -> &Path {
        self.tmp.path()
    }

    /// The scripts as this envai ships them; the folder they run from.
    pub fn write_scripts(&self) -> Result<PathBuf> {
        let dir = self.join(SCRIPTS);
        private_dir(&dir)?;
        for (name, text) in [
            ("requirements.txt", REQUIREMENTS),
            ("tune.py", TUNE_PY),
            ("convert.py", CONVERT_PY),
        ] {
            write_atomic(&dir.join(name), text.as_bytes())?;
        }
        Ok(dir)
    }

    /// The venv's interpreter, the venv made with `system` when missing and
    /// refused when somebody else could have written it. Pip installs only
    /// the pinned wheels with their hashes; what is there already stays.
    pub fn venv(&self, system: &Path, scripts: &Path) -> Result<PathBuf> {
        let venv = self.join(VENV);
        let python = venv.join("bin/python");
        for part in [venv.clone(), venv.join("bin"), venv.join("pyvenv.cfg")] {
            vet(&part, self.user)?;
        }
        if !python.exists() {
            Python::new(system, self)
                .args(["-m", "venv"])
                .arg(&venv)
                .run("make the Python environment")?;
        }
        Python::new(&python, self)
            .args(["-m", "pip", "install", "--isolated", "--require-hashes"])
            .args(["--only-binary=:all:", "--no-input", "--no-cache-dir"])
            .arg("--disable-pip-version-check")
            .arg("-r")
            .arg(scripts.join("requirements.txt"))
            .run("install the pinned Python packages")?;
        Ok(python)
    }
}

/// A missing path is fine (it is made next); one that is there must be the
/// user's own and nobody else's to write.
pub fn vet(path: &Path, user: u32) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("cannot read {}", path.display())),
        Ok(found) => match foreign(&found, user) {
            Some(why) => bail!(
                "{} {why}; envai runs nothing from it. Delete it and run --tune again",
                path.display()
            ),
            None => Ok(()),
        },
    }
}

fn foreign(found: &Metadata, user: u32) -> Option<String> {
    if found.file_type().is_symlink() {
        return Some("is a link".into());
    }
    if found.uid() != user {
        return Some(format!("belongs to user {}, not you", found.uid()));
    }
    if found.mode() & OTHERS_WRITE != 0 {
        return Some(format!(
            "may be written by others (mode {:o})",
            found.mode() & 0o7777
        ));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn convert_py_packs_the_model_recall_downloads() {
        let id = format!("\nID = \"{}\"\n", crate::core::recall::model::MODEL_ID);
        assert!(CONVERT_PY.contains(&id), "convert.py's ID must be MODEL_ID");
    }

    fn me(dir: &Path) -> u32 {
        fs::metadata(dir).unwrap().uid()
    }

    #[test]
    fn a_venv_of_the_users_own_passes_and_a_missing_one_is_made_later() {
        let root = tempfile::tempdir().unwrap();
        let venv = root.path().join("venv");
        vet(&venv, me(root.path())).unwrap();
        fs::create_dir(&venv).unwrap();
        fs::set_permissions(&venv, fs::Permissions::from_mode(0o755)).unwrap();
        vet(&venv, me(root.path())).unwrap();
    }

    #[test]
    fn a_venv_others_may_write_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let venv = root.path().join("venv");
        fs::create_dir(&venv).unwrap();
        for mode in [0o777, 0o775, 0o757] {
            fs::set_permissions(&venv, fs::Permissions::from_mode(mode)).unwrap();
            let err = vet(&venv, me(root.path())).unwrap_err().to_string();
            assert!(err.contains("written by others"), "{mode:o}: {err}");
        }
    }

    #[test]
    fn a_venv_that_is_a_link_or_somebody_elses_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let elsewhere = root.path().join("elsewhere");
        fs::create_dir(&elsewhere).unwrap();
        let venv = root.path().join("venv");
        symlink(&elsewhere, &venv).unwrap();
        let err = vet(&venv, me(root.path())).unwrap_err().to_string();
        assert!(err.contains("is a link"), "{err}");

        let err = vet(&elsewhere, me(root.path()) + 1)
            .unwrap_err()
            .to_string();
        assert!(err.contains("not you"), "{err}");
    }

    #[test]
    fn the_tune_folder_must_be_the_users_alone() {
        let root = tempfile::tempdir().unwrap();
        let user = me(root.path());
        let tune = root.path().join("cache/tune");
        TuneDir::open(&tune, user).unwrap();
        assert_eq!(
            fs::metadata(&tune).unwrap().permissions().mode() & 0o777,
            0o700
        );
        fs::set_permissions(&tune, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(TuneDir::open(&tune, user).is_err());
    }

    #[test]
    fn a_second_run_is_refused_and_leaves_the_first_ones_folders_alone() {
        let root = tempfile::tempdir().unwrap();
        let tune = root.path().join("tune");
        let first = TuneDir::open(&tune, me(root.path())).unwrap();
        fs::write(first.tmp().join("in-use"), "x").unwrap();
        let refused = TuneDir::open(&tune, me(root.path()))
            .err()
            .unwrap()
            .to_string();
        assert!(
            refused.contains("another envai recall --tune is running"),
            "{refused}"
        );
        assert!(first.tmp().join("in-use").exists());
        drop(first);
        let second = super::super::lock::retake(|| TuneDir::open(&tune, me(root.path())));
        assert!(!second.tmp().join("in-use").exists());
    }

    #[test]
    fn the_shipped_scripts_are_written_private_and_whole() {
        let root = tempfile::tempdir().unwrap();
        let tune = TuneDir::open(&root.path().join("tune"), me(root.path())).unwrap();
        let scripts = tune.write_scripts().unwrap();
        assert_eq!(
            fs::read_to_string(scripts.join("tune.py")).unwrap(),
            TUNE_PY
        );
        let mode = fs::metadata(scripts.join("convert.py"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn every_requirement_is_pinned_with_a_hash() {
        let mut lines = REQUIREMENTS
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty());
        let mut packages = 0;
        while let Some(line) = lines.next() {
            assert!(line.contains("==") && line.ends_with(" \\"), "{line}");
            let hash = lines.next().unwrap().trim();
            assert!(
                hash.starts_with("--hash=sha256:") && hash.len() == 14 + 64,
                "{hash}"
            );
            packages += 1;
        }
        assert!(
            packages > 20,
            "the whole closure, not only the top level: {packages}"
        );
    }
}
