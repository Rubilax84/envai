//! Lists the transcripts of an agent that keeps one file per session in a
//! home (Codex, Antigravity): each file under its address, kept when it ran
//! in this folder (or anywhere), newest first. The folder each ran in comes
//! from that agent's book in the cache while the file's stamp holds; a
//! session that records no folder is in none, found only `everywhere`.

use std::cmp::Reverse;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::cache::Stamp;
use super::cwd_book::CwdBook;
use super::folder::ThisFolder;
use super::format::Format;
use super::scope::TranscriptRef;

/// One agent's files and how to read the folder each ran in.
pub(super) struct Sessions<'a> {
    pub format: Format,
    pub book: &'a str,
    pub files: fn(&Path) -> Vec<PathBuf>,
    pub cwd_of: fn(&Path) -> io::Result<Option<PathBuf>>,
    /// How long slow reads of folders may take in all, where another
    /// program is asked for each; none where a file is simply read.
    pub patience: Option<Duration>,
}

impl Sessions<'_> {
    /// The transcripts of `homes` run in this folder, or anywhere.
    pub(super) fn in_scope(
        &self,
        homes: &[PathBuf],
        cwd: &Path,
        everywhere: bool,
        cache_dir: &Path,
    ) -> Vec<TranscriptRef> {
        let mut here = (!everywhere).then(|| (ThisFolder::new(cwd), self.open_book(cache_dir)));
        let mut found = Vec::new();
        for home in homes {
            for path in (self.files)(home) {
                let Some(address) = self.format.address(&path) else {
                    continue;
                };
                let Ok(meta) = fs::metadata(&path) else {
                    continue;
                };
                let (Ok(modified), Some(stamp)) = (meta.modified(), Stamp::of_meta(&meta)) else {
                    continue;
                };
                if let Some((folder, book)) = &mut here
                    && !book
                        .cwd(&path, stamp, self.cwd_of)
                        .is_some_and(|dir| folder.holds(&dir))
                {
                    continue;
                }
                found.push(TranscriptRef {
                    path,
                    profile: home.clone(),
                    modified,
                    address,
                    format: self.format,
                });
            }
        }
        if let Some((_, book)) = here {
            book.save();
        }
        found.sort_by_key(|t| (Reverse(t.modified), t.path.clone()));
        found
    }

    fn open_book(&self, cache_dir: &Path) -> CwdBook {
        let book = CwdBook::open(cache_dir, self.book);
        match self.patience {
            Some(most) => book.patient_for(most),
            None => book,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLLOUT: &str = "rollout-2026-12-01T10-00-00-0195a1b2-c3d4-7e5f-8a9b-0c1d2e3f4a5b.jsonl";

    #[test]
    fn sessions_with_no_patience_left_are_not_read_and_others_always_are() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(ROLLOUT), "{}\n").unwrap();
        let found = |patience| {
            let sessions = Sessions {
                format: Format::Codex,
                book: "book.json",
                files: |home| vec![home.join(ROLLOUT)],
                cwd_of: |_| Ok(Some("/w/app".into())),
                patience,
            };
            let homes = [dir.path().to_path_buf()];
            let found = sessions.in_scope(&homes, Path::new("/w/app"), false, Path::new(""));
            found.len()
        };
        assert_eq!(found(Some(Duration::ZERO)), 0);
        assert_eq!(found(Some(Duration::from_secs(9))), 1);
        assert_eq!(found(None), 1);
    }
}
