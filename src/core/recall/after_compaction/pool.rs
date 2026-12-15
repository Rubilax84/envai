//! The entries a session's prompts after its compaction are searched in,
//! built once from the transcript when the compaction is confirmed and kept
//! in the session's folder (`store`): a transcript runs to hundreds of
//! megabytes and is never read again per prompt. Every entry before the
//! compaction is in it for its words, so a word the session used anywhere
//! (a tool call's description too) weighs as little as it should; only the
//! person's turns and assistant text can be put back, never a tool's call or
//! output, and never an assistant text that may quote what came from
//! outside (`taint`). Those are cleaned of quotes and long fences
//! (`excerpt::clean`) before their terms are taken, so what matched is what
//! can be shown; every text is masked, as every entry is. Term bags are kept
//! in recall's term cache format, the cleaned texts one JSON string a line
//! (an empty line for an entry that cannot be put back).

use std::path::Path;

use super::excerpt;
use super::store::SessionDir;
use crate::core::recall::cache::{Cache, CachedEntry, Stamp};
use crate::core::recall::entry::{Entry, EntryKind, cut_bytes};

/// The cache key of the bags in the session's folder.
const BAGS_KEY: &str = "pool";
const TEXTS: &str = "texts.jsonl";
/// What of an entry's cleaned text is kept: what its bag is built from.
const TEXT_BYTES: usize = 16 * 1024;

/// The pool's bags in entry order, and which entries may be put back; the
/// texts stay on disk until asked.
pub(super) struct Pool {
    pub entries: Vec<CachedEntry>,
    pub eligible: Vec<bool>,
}

/// Every entry's bag, and the cleaned text of those that may be put back:
/// the person's and the untainted assistant texts (`tainted` sorted) that
/// say anything once cleaned.
pub(super) fn build(
    entries: &[Entry],
    tainted: &[usize],
) -> (Vec<CachedEntry>, Vec<Option<String>>) {
    entries
        .iter()
        .map(|entry| {
            let may = match entry.kind {
                EntryKind::User => true,
                EntryKind::Assistant => tainted.binary_search(&entry.number).is_err(),
                EntryKind::Tool(_) => false,
            };
            let cleaned = may.then(|| excerpt::clean(&entry.text));
            match cleaned.filter(|text| excerpt::says_anything(text)) {
                Some(cleaned) => {
                    let clean = Entry {
                        text: cut_bytes(&cleaned, TEXT_BYTES).to_owned(),
                        ..entry.clone()
                    };
                    (CachedEntry::from_entry(&clean), Some(clean.text))
                }
                None => (CachedEntry::from_entry(entry), None),
            }
        })
        .unzip()
}

impl Pool {
    /// Keeps the pool under `stamp`; `false` when it could not be written.
    pub(super) fn save(
        dir: &SessionDir,
        stamp: Stamp,
        cached: &[CachedEntry],
        texts: &[Option<String>],
    ) -> bool {
        let lines: String = texts
            .iter()
            .map(|text| match text {
                Some(text) => serde_json::to_string(text).unwrap_or_default() + "\n",
                None => "\n".to_owned(),
            })
            .collect();
        if !dir.write(TEXTS, lines.as_bytes()) {
            return false;
        }
        Cache::new(dir.path().to_path_buf()).save(Path::new(BAGS_KEY), stamp, cached);
        true
    }

    /// The pool kept under `stamp`, if it is there whole.
    pub(super) fn load(dir: &SessionDir, stamp: Stamp) -> Option<Self> {
        let entries = Cache::new(dir.path().to_path_buf()).load(Path::new(BAGS_KEY), stamp)?;
        let texts = dir.read(TEXTS)?;
        let eligible: Vec<bool> = texts.lines().map(|line| !line.is_empty()).collect();
        (eligible.len() == entries.len()).then_some(Self { entries, eligible })
    }

    /// The cleaned texts of the entries at `indices`, in that order.
    pub(super) fn texts(dir: &SessionDir, indices: &[usize]) -> Vec<Option<String>> {
        let Some(all) = dir.read(TEXTS) else {
            return vec![None; indices.len()];
        };
        let lines: Vec<&str> = all.lines().collect();
        indices
            .iter()
            .map(|&at| serde_json::from_str(lines.get(at)?).ok())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(number: usize, kind: EntryKind, text: &str) -> Entry {
        Entry {
            number,
            time: "2026-12-03 10:00".to_owned(),
            kind,
            text: text.to_owned(),
        }
    }

    #[test]
    fn every_entry_weighs_but_only_the_person_and_untainted_assistant_text_cleaned_may_come_back() {
        let entries = [
            entry(1, EntryKind::User, "user_words"),
            entry(2, EntryKind::Tool("Bash".into()), "description: toolword"),
            entry(3, EntryKind::Assistant, "tainted_words"),
            entry(4, EntryKind::Assistant, "kept_words\n> quotedword"),
            entry(5, EntryKind::Assistant, "> only a quote"),
            entry(6, EntryKind::Assistant, "```\nnever closed"),
        ];
        let (cached, texts) = build(&entries, &[3]);
        assert_eq!(
            cached.len(),
            entries.len(),
            "every entry counts for its words"
        );
        let may: Vec<usize> = texts
            .iter()
            .zip(&cached)
            .filter(|(text, _)| text.is_some())
            .map(|(_, c)| c.number)
            .collect();
        assert_eq!(
            may,
            [1, 4],
            "a tool, a tainted text, a quote or a fence alone never"
        );
        assert_eq!(texts[3].as_deref(), Some("kept_words\n[quote left out]"));
        let term = crate::core::recall::bm25::term;
        assert_eq!(
            cached[3].bag.count(term("quotedword")),
            0,
            "a quote is not matched on"
        );
        assert!(cached[1].bag.count(term("toolword")) > 0);
    }

    #[test]
    fn a_saved_pool_reads_back_under_its_stamp_only() {
        let cache = tempfile::tempdir().unwrap();
        let dir = SessionDir::at(cache.path(), "s").unwrap();
        assert!(dir.renew());
        let entries = [
            entry(1, EntryKind::User, "alpha\nline two"),
            entry(2, EntryKind::Tool("Read".into()), "file_path: x"),
            entry(3, EntryKind::Assistant, "beta"),
        ];
        let (cached, texts) = build(&entries, &[]);
        let stamp = Stamp {
            length: 3,
            written: 5,
        };
        assert!(Pool::save(&dir, stamp, &cached, &texts));
        let pool = Pool::load(&dir, stamp).unwrap();
        assert_eq!(pool.entries, cached);
        assert_eq!(pool.eligible, [true, false, true]);
        assert!(
            Pool::load(
                &dir,
                Stamp {
                    length: 3,
                    written: 6
                }
            )
            .is_none()
        );
        assert_eq!(
            Pool::texts(&dir, &[2, 1, 0, 9]),
            [
                Some("beta".to_owned()),
                None,
                Some("alpha\nline two".to_owned()),
                None
            ]
        );
    }
}
