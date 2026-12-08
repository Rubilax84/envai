//! The one Python `--tune` can install into: the venv's requirements are
//! pinned by hash to the wheels of CPython 3.13 on Apple silicon, so any other
//! Python would fail inside pip on a hash or a missing wheel. It is asked
//! what it is before anything is installed, and refused by name.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::python::SYSTEM_PATH;

/// What the pinned hashes were taken for.
pub const SUPPORTED: &str = "CPython 3.13 on Apple silicon (arm64)";
const PROBE: &str = "import platform, sys; \
    print(platform.machine(), sys.implementation.name, *sys.version_info[:2])";
const MACHINE: &str = "arm64";
const IMPLEMENTATION: &str = "cpython";
const VERSION: (&str, &str) = ("3", "13");

/// Refuses `python` unless it is the Python the requirements fit.
pub fn check(python: &Path) -> Result<()> {
    let out = Command::new(python)
        .args(["-I", "-c", PROBE])
        .env_clear()
        .env("PATH", SYSTEM_PATH)
        .output()
        .with_context(|| format!("could not run {}", python.display()))?;
    if !out.status.success() {
        bail!(
            "{} did not say what it is; --tune needs {SUPPORTED}",
            python.display()
        );
    }
    fits(python, &String::from_utf8_lossy(&out.stdout))
}

/// `probe` is what [`PROBE`] printed: `<machine> <implementation> <major> <minor>`.
fn fits(python: &Path, probe: &str) -> Result<()> {
    let found: Vec<&str> = probe.split_whitespace().collect();
    if let [machine, implementation, major, minor] = found[..]
        && machine == MACHINE
        && implementation == IMPLEMENTATION
        && (major, minor) == VERSION
    {
        return Ok(());
    }
    let found = match found[..] {
        [machine, implementation, major, minor] => {
            format!("{implementation} {major}.{minor} on {machine}")
        }
        _ => format!("an answer it could not read ({:?})", probe.trim()),
    };
    bail!(
        "--tune installs only for {SUPPORTED}, and {} is {found}; \
         use an arm64 build of python3.13 (brew install python@3.13 on an Apple silicon Mac)",
        python.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const PYTHON: &str = "/opt/someone/bin/python3.13";

    fn refusal(probe: &str) -> String {
        fits(Path::new(PYTHON), probe).unwrap_err().to_string()
    }

    #[test]
    fn only_cpython_3_13_on_arm64_fits() {
        assert!(fits(Path::new(PYTHON), "arm64 cpython 3 13\n").is_ok());
        for (probe, named) in [
            ("x86_64 cpython 3 13", "cpython 3.13 on x86_64"),
            ("arm64 cpython 3 12", "cpython 3.12 on arm64"),
            ("arm64 pypy 3 13", "pypy 3.13 on arm64"),
            ("arm64 cpython 4 13", "cpython 4.13 on arm64"),
            ("", "could not read"),
            ("arm64 cpython 3 13 extra", "could not read"),
        ] {
            let text = refusal(probe);
            assert!(text.contains(SUPPORTED), "{text}");
            assert!(text.contains(named), "{probe}: {text}");
            assert!(text.contains(PYTHON), "{text}");
        }
    }

    #[cfg(unix)]
    fn fake_python(dir: &Path, script: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("python3.13");
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn the_python_found_is_asked_isolated_and_refused_by_what_it_says() {
        let dir = tempfile::tempdir().unwrap();
        let args = dir.path().join("args");
        let ok = fake_python(
            dir.path(),
            &format!(
                "printf '%s|' \"$@\" \"$PATH\" > '{}'; echo arm64 cpython 3 13",
                args.display()
            ),
        );
        check(&ok).unwrap();
        let seen = std::fs::read_to_string(&args).unwrap();
        assert_eq!(seen, format!("-I|-c|{PROBE}|{SYSTEM_PATH}|"));

        let intel = fake_python(dir.path(), "echo x86_64 cpython 3 13");
        let text = check(&intel).unwrap_err().to_string();
        assert!(text.contains("cpython 3.13 on x86_64"), "{text}");

        let broken = fake_python(dir.path(), "exit 1");
        let text = check(&broken).unwrap_err().to_string();
        assert!(text.contains("did not say what it is"), "{text}");
        assert!(text.contains(SUPPORTED), "{text}");

        let missing = dir.path().join("none");
        assert!(check(&missing).is_err());
    }
}
