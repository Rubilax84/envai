//! Whether a program is the very envai that is reading: the one program an
//! agent may be told to start that needs no reading, for it is already
//! running. Told by the file on the disk, never by a name, a path or a
//! version, which anyone can give another file.

use std::fs::metadata;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Whether `path` is the file this envai runs from. Where that cannot be
/// told, it is not.
pub fn is(path: &Path) -> bool {
    std::env::current_exe().is_ok_and(|running| same_file(path, &running))
}

/// One file on the disk, whatever links name it; a copy of it is another.
fn same_file(one: &Path, other: &Path) -> bool {
    match (metadata(one), metadata(other)) {
        (Ok(one), Ok(other)) => (one.dev(), one.ino()) == (other.dev(), other.ino()),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::symlink;

    use super::*;

    #[test]
    fn only_the_running_file_is_itself_by_whatever_name() {
        let dir = tempfile::tempdir().unwrap();
        let running = std::env::current_exe().unwrap();
        assert!(is(&running));
        let link = dir.path().join("any-name");
        symlink(&running, &link).unwrap();
        assert!(is(&link));
        let named_alike = dir.path().join(running.file_name().unwrap());
        fs::copy(&running, &named_alike).unwrap();
        assert!(!is(&named_alike), "the same name and bytes, another file");
        assert!(!is(&dir.path().join("gone")));
    }

    #[test]
    fn files_that_are_not_there_are_not_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let (here, gone) = (dir.path().join("here"), dir.path().join("gone"));
        fs::write(&here, "x").unwrap();
        assert!(same_file(&here, &here));
        assert!(!same_file(&here, &gone) && !same_file(&gone, &here));
        assert!(!same_file(&gone, &gone));
    }
}
