//! Lists the transcripts of an agent that keeps one file per session in a
//! home (Codex, Antigravity): each file under its address, kept when it ran
//! in this folder (or anywhere), newest first. The folder each ran in comes
//! from that agent's book in the cache while the file's stamp holds; a
//! session that records no folder is in none, found only `everywhere`.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};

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
    pub cwd_of: fn(&Path) -> Option<PathBuf>,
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
        let mut here =
            (!everywhere).then(|| (ThisFolder::new(cwd), CwdBook::open(cache_dir, self.book)));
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
}
