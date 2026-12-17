//! Which envai the watch's unit starts: a path that outlives an upgrade,
//! never one that names a version. Homebrew's `bin/envai` link, not the
//! Cellar folder it points into; cargo's `~/.cargo/bin/envai`; and a
//! build under `target/` as it is, said to be one.

use std::path::{Path, PathBuf};

/// What the unit starts, and whether it is a build of envai's own source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Started {
    pub path: PathBuf,
    pub built: bool,
}

/// For the envai whose real path is `real`: the stable path that leads to
/// it, where there is one. `real_of` says where a path really leads.
pub fn stable(real: &Path, home: &Path, real_of: impl Fn(&Path) -> Option<PathBuf>) -> Started {
    let leads_here = |path: PathBuf| (real_of(&path).as_deref() == Some(real)).then_some(path);
    let homebrew = cellar_prefix(real).and_then(|prefix| {
        let name = real.file_name()?;
        leads_here(prefix.join("bin").join(name))
    });
    let cargo = || leads_here(home.join(".cargo/bin/envai"));
    let path = homebrew
        .or_else(cargo)
        .unwrap_or_else(|| real.to_path_buf());
    Started {
        built: is_built(&path),
        path,
    }
}

/// Homebrew's prefix, where `real` lies in its Cellar.
fn cellar_prefix(real: &Path) -> Option<&Path> {
    real.ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "Cellar"))?
        .parent()
}

/// Whether `path` is cargo's build of a source folder: under `target/debug`
/// or `target/release`, with a target triple between them or not.
fn is_built(path: &Path) -> bool {
    let dirs: Vec<_> = path.ancestors().filter_map(Path::file_name).collect();
    let is_target = |at: usize| dirs.get(at).is_some_and(|dir| *dir == "target");
    dirs.iter().enumerate().any(|(at, dir)| {
        matches!(dir.to_str(), Some("debug" | "release"))
            && (is_target(at + 1) || is_target(at + 2))
    })
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    fn real_of(path: &Path) -> Option<PathBuf> {
        path.canonicalize().ok()
    }

    fn write(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "").unwrap();
    }

    #[test]
    fn homebrew_is_started_by_its_link_never_by_the_cellar() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let prefix = root.join("opt/homebrew");
        let kept = prefix.join("Cellar/envai/0.25.0/bin/envai");
        write(&kept);
        let home = root.join("home");
        assert_eq!(
            stable(&kept, &home, real_of).path,
            kept,
            "no link: as it is"
        );
        fs::create_dir_all(prefix.join("bin")).unwrap();
        symlink(&kept, prefix.join("bin/envai")).unwrap();
        let started = stable(&kept, &home, real_of);
        assert_eq!(started.path, prefix.join("bin/envai"));
        assert!(!started.built);
        let older = prefix.join("Cellar/envai/0.24.0/bin/envai");
        write(&older);
        assert_eq!(
            stable(&older, &home, real_of).path,
            older,
            "the link leads elsewhere"
        );
    }

    #[test]
    fn cargo_is_started_from_its_bin_and_a_build_as_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap();
        let cargo = home.join(".cargo/bin/envai");
        write(&cargo);
        assert_eq!(
            stable(&cargo, &home, real_of),
            Started {
                path: cargo.clone(),
                built: false
            }
        );
        let elsewhere = home.join("tools/envai");
        write(&elsewhere);
        fs::remove_file(&cargo).unwrap();
        symlink(&elsewhere, &cargo).unwrap();
        assert_eq!(
            stable(&elsewhere, &home, real_of).path,
            cargo,
            "linked from cargo's bin"
        );
        for built in [
            "work/envai/target/release/envai",
            "work/envai/target/debug/envai",
            "work/envai/target/aarch64-apple-darwin/release/envai",
        ] {
            let built = home.join(built);
            write(&built);
            assert_eq!(
                stable(&built, &home, real_of),
                Started {
                    path: built.clone(),
                    built: true
                }
            );
        }
        for named in [
            "target/envai",
            "work/release/envai",
            "target/a/b/release/envai",
        ] {
            let named = home.join(named);
            write(&named);
            assert!(!stable(&named, &home, real_of).built, "{named:?}");
        }
    }
}
