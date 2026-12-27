//! A file of several names: the folders its paths start from by them, and
//! what it is by one of them beside what it is read as by the rest.

use std::path::Path;

use super::super::names::Folders;
use super::super::read::{self, Content, Raw};
use super::super::rules::{OPAQUE, UNREADABLE};
use super::super::walk::Taken;
use super::super::{Finding, members, whole};
use super::{Reading, Told};

/// The most folders the paths of one file are read from, and the most
/// bytes looked through for them.
const FOLDERS: usize = 16;
const THROUGH: usize = 2 * 1024 * 1024;

/// The folders the paths in so many bytes of the text of `taken` start
/// from, by its names.
pub fn folders(taken: &Taken, bytes: usize) -> Folders {
    let most = THROUGH / bytes.max(1);
    Folders::of(taken.names(), most.clamp(1, FOLDERS))
}

impl Reading<'_> {
    /// What the file is by the names `content` does not go by: an archive
    /// to look into, or a file nobody can read, read as text by another.
    pub(super) fn other_kinds(&self, taken: &Taken, raw: &Raw, content: &Content, told: &mut Told) {
        if read::is_packed_too(taken) {
            told.findings.extend(packed(&taken.path, raw));
        }
        let Content::Text(bytes) = content else {
            return;
        };
        if !read::is_opaque_too(taken, bytes) {
            return;
        }
        let sha256 = Some(read::trusted_as(&taken.path, bytes));
        let opaque = whole(taken.path.clone(), &OPAQUE, OPAQUE.why, sha256);
        told.findings.push(opaque);
        if self.starts(taken) {
            told.followed.also(Told::packed().followed);
        }
    }
}

/// What is in the archive at `path`.
fn packed(path: &Path, raw: &Raw) -> Vec<Finding> {
    let mut sha256 = None;
    if let Raw::Whole(bytes) = raw {
        let hash = read::trusted_as(path, bytes);
        if let Some(found) = members::scan(path, bytes, &hash) {
            return found;
        }
        sha256 = Some(hash);
    }
    let why = "cannot check the archive";
    vec![whole(path.to_path_buf(), &UNREADABLE, why, sha256)]
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn the_more_text_there_is_the_fewer_folders_it_is_read_from() {
        let mut taken = Taken::alone(PathBuf::from("/gone/0/a"), false);
        let dir = tempfile::tempdir().unwrap();
        for n in 0..FOLDERS {
            let folder = dir.path().join(n.to_string());
            std::fs::create_dir(&folder).unwrap();
            taken.named.names.push(folder.join("a"));
        }
        let read = |bytes: usize| {
            let folders = folders(&taken, bytes);
            assert!(folders.more);
            folders.iter().count()
        };
        assert_eq!([read(0), read(THROUGH / FOLDERS)], [FOLDERS; 2]);
        assert_eq!(
            [read(THROUGH / 2), read(THROUGH), read(THROUGH + 1)],
            [2, 1, 1]
        );
        taken.named.names.pop();
        assert!(!folders(&taken, 0).more);
    }
}
