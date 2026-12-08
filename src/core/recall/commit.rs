//! `recall --commit <sha>`: the session that made a commit and the entries
//! that mention it. A transcript is opened as entries only when its bytes
//! hold the first seven characters of the hash: the term index is not asked,
//! because it keeps just the head of a message or of a tool's output, and
//! git's own line may come after a long run of hook output.

use std::fs::File;
use std::io::{self, Read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use anyhow::{Result, bail};

use super::bm25::{self, Term};
use super::entry::{Entry, EntryKind, RESULT_MARK};
use super::scope::TranscriptRef;
use super::search::workers;
use super::show::ShownEntry;

/// The shortest prefix of a hash that is taken, and the longest: a whole
/// SHA-256 object name, as `git::commit_of` takes.
pub const SHA_MIN: usize = 7;
pub const SHA_MAX: usize = 64;
/// How many entries before the one that made the commit say why.
pub const WHY_ENTRIES: usize = 3;
const PROBE_BUFFER: usize = 64 * 1024;

/// `raw` as the lowercase hexadecimal hash it is, or the one line saying what is taken.
pub fn checked(raw: &str) -> Result<String> {
    let hex = raw.bytes().all(|b| b.is_ascii_hexdigit());
    if !hex || !(SHA_MIN..=SHA_MAX).contains(&raw.len()) {
        bail!("a commit is {SHA_MIN} to {SHA_MAX} hexadecimal digits of its hash");
    }
    Ok(raw.to_ascii_lowercase())
}

/// A commit by its full hash, or by the prefix given when git did not
/// resolve it (no repository here, or one that does not hold the commit).
pub struct Wanted {
    full: String,
    resolved: bool,
}

impl Wanted {
    /// The full hash git resolved the prefix to.
    pub fn resolved(full: &str) -> Self {
        Self {
            full: full.to_ascii_lowercase(),
            resolved: true,
        }
    }

    /// The prefix as given, git not knowing it.
    pub fn given(prefix: &str) -> Self {
        Self {
            full: prefix.to_ascii_lowercase(),
            resolved: false,
        }
    }

    /// What the answer is about: the full hash, or the prefix given.
    pub fn hash(&self) -> &str {
        &self.full
    }

    /// A word of the text, at least `SHA_MIN` long, that is a prefix of the
    /// hash; or, when only a prefix is known, a longer hash that starts with it.
    fn names(&self, word: &str) -> bool {
        if word.len() < SHA_MIN {
            return false;
        }
        let (short, long) = match word.len() <= self.full.len() {
            true => (word, self.full.as_str()),
            false if !self.resolved && word.len() <= SHA_MAX => (self.full.as_str(), word),
            false => return false,
        };
        let hex = long.bytes().all(|b| b.is_ascii_hexdigit());
        hex && long.as_bytes()[..short.len()].eq_ignore_ascii_case(short.as_bytes())
    }

    fn mentioned_in(&self, text: &str) -> bool {
        text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|word| self.names(word))
    }

    /// A line of a tool's output that is git's `[<branch> <hash>] <subject>`.
    fn made_by(&self, entry: &Entry) -> bool {
        let EntryKind::Tool(_) = entry.kind else {
            return false;
        };
        let Some((_, output)) = entry.text.split_once(RESULT_MARK) else {
            return false;
        };
        output.lines().any(|line| {
            let inside = line
                .trim_start()
                .strip_prefix('[')
                .and_then(|rest| rest.split_once(']'));
            inside.is_some_and(|(inside, _)| {
                let mut tokens = inside.split_whitespace().rev();
                matches!((tokens.next(), tokens.next()), (Some(hash), Some(_)) if self.names(hash))
            })
        })
    }

    fn probe(&self) -> &[u8] {
        &self.full.as_bytes()[..SHA_MIN]
    }

    /// For `render::snippet`, sorted: every prefix a text may name.
    fn terms(&self) -> Vec<Term> {
        let mut terms: Vec<Term> = (SHA_MIN..=self.full.len())
            .map(|len| bm25::term(&self.full[..len]))
            .collect();
        terms.sort_unstable();
        terms
    }
}

/// The commit's maker, with the entries before it, and the other mentions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub made: Option<Made>,
    /// Newest first, at most the limit given.
    pub mentions: Vec<ShownEntry>,
    /// What `render::snippet` centres its lines on.
    pub terms: Vec<Term>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    /// Git's own commit line was found; else this is only the oldest mention.
    pub line_seen: bool,
    /// Oldest first, up to `WHY_ENTRIES`, from the same transcript.
    pub why: Vec<ShownEntry>,
    pub entry: ShownEntry,
}

/// An entry that names the commit: where it is, and whether it is git's line.
struct Mention {
    slot: usize,
    index: usize,
    made: bool,
}

struct Scanned {
    entries: Vec<Entry>,
    mentions: Vec<usize>,
}

/// The commit `wanted` in `transcripts`.
pub fn find(transcripts: &[TranscriptRef], wanted: &Wanted, limit: usize) -> Found {
    let scanned = scan(transcripts, wanted);
    let shown = |slot: usize, index: usize| {
        let entry = scanned[slot].as_ref().map(|s| s.entries[index].clone());
        entry.map(|entry| ShownEntry {
            address: transcripts[slot].address.clone(),
            format: transcripts[slot].format,
            entry,
        })
    };
    let mut hits: Vec<Mention> = Vec::new();
    for (slot, scan) in scanned.iter().enumerate() {
        let Some(scan) = scan else { continue };
        hits.extend(scan.mentions.iter().map(|&index| Mention {
            slot,
            index,
            made: wanted.made_by(&scan.entries[index]),
        }));
    }
    // Oldest first: the earliest line of git's is the commit's maker.
    hits.sort_by_cached_key(|m| {
        let entry = &scanned[m.slot].as_ref().map(|s| &s.entries[m.index]);
        let time = entry.map(|e| e.time.clone()).unwrap_or_default();
        (time, transcripts[m.slot].address.to_string(), m.index)
    });
    let mut context: Vec<(usize, usize)> = Vec::new();
    // `git commit -q` prints no line: the oldest mention is then first seen.
    let at = hits
        .iter()
        .position(|m| m.made)
        .or_else(|| (!hits.is_empty()).then_some(0));
    let made = at.map(|at| {
        let maker = hits.remove(at);
        let first = maker.index.saturating_sub(WHY_ENTRIES);
        context = (first..=maker.index).map(|i| (maker.slot, i)).collect();
        Made {
            line_seen: maker.made,
            why: (first..maker.index)
                .filter_map(|i| shown(maker.slot, i))
                .collect(),
            entry: shown(maker.slot, maker.index).expect("the maker was scanned"),
        }
    });
    let mentions = hits
        .iter()
        .rev()
        .filter(|m| !context.contains(&(m.slot, m.index)))
        .take(limit)
        .filter_map(|m| shown(m.slot, m.index))
        .collect();
    Found {
        made,
        mentions,
        terms: wanted.terms(),
    }
}

/// Each transcript whose bytes hold the probe, read and searched; the others `None`.
fn scan(transcripts: &[TranscriptRef], wanted: &Wanted) -> Vec<Option<Scanned>> {
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<(usize, Scanned)>> = Mutex::new(Vec::new());
    thread::scope(|scope| {
        for _ in 0..workers(transcripts.len()) {
            scope.spawn(|| {
                loop {
                    let slot = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = transcripts.get(slot) else {
                        break;
                    };
                    if let Some(found) = scan_one(item, wanted)
                        && let Ok(mut guard) = done.lock()
                    {
                        guard.push((slot, found));
                    }
                }
            });
        }
    });
    let mut out: Vec<Option<Scanned>> = (0..transcripts.len()).map(|_| None).collect();
    for (slot, found) in done.into_inner().unwrap_or_default() {
        out[slot] = Some(found);
    }
    out
}

fn scan_one(item: &TranscriptRef, wanted: &Wanted) -> Option<Scanned> {
    if !holds(&item.path, wanted.probe()).unwrap_or(false) {
        return None;
    }
    let entries = item.read().ok()?;
    let mentions: Vec<usize> = (0..entries.len())
        .filter(|&i| wanted.mentioned_in(&entries[i].text))
        .collect();
    (!mentions.is_empty()).then_some(Scanned { entries, mentions })
}

/// Whether the file holds `probe` (lowercase), in any case, read in blocks.
fn holds(path: &std::path::Path, probe: &[u8]) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let keep = probe.len() - 1;
    let mut buffer = vec![0u8; PROBE_BUFFER + keep];
    let mut carried = 0;
    loop {
        let read = file.read(&mut buffer[carried..])?;
        if read == 0 {
            return Ok(false);
        }
        let end = carried + read;
        let found = buffer[..end]
            .windows(probe.len())
            .any(|w| w.eq_ignore_ascii_case(probe));
        if found {
            return Ok(true);
        }
        carried = keep.min(end);
        buffer.copy_within(end - carried..end, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::entry::EntryLog;
    use super::*;

    const FULL: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f80910111213";

    fn wanted() -> Wanted {
        Wanted::resolved(FULL)
    }

    fn tool(input: &str, output: Option<&str>) -> Entry {
        let mut log = EntryLog::default();
        log.tool("2026-12-05 09:00", "Bash", input, input, Some("call"));
        if let Some(output) = output {
            log.result("call", output);
        }
        log.finish().remove(0)
    }

    #[test]
    fn a_word_names_the_commit_by_any_prefix_of_seven_or_more() {
        let w = wanted();
        for word in ["1a2b3c4", "1A2B3C4D", FULL] {
            assert!(w.names(word), "{word}");
        }
        for word in ["1a2b3c", "1a2b3c5", "1a2b3c4d9", &format!("{FULL}0"), ""] {
            assert!(!w.names(word), "{word}");
        }
    }

    #[test]
    fn a_prefix_git_did_not_resolve_also_names_a_longer_hash_that_starts_with_it() {
        let w = Wanted::given("1A2B3C4");
        for word in [
            "1a2b3c4",
            "1a2b3c4d5e",
            FULL,
            &format!("{FULL}{}", "0".repeat(24)),
        ] {
            assert!(w.names(word), "{word}");
        }
        for word in [
            "1a2b3c",
            "1a2b3c5d",
            "1a2b3c4zz",
            &format!("{FULL}{}", "0".repeat(25)),
        ] {
            assert!(!w.names(word), "{word}");
        }
        assert!(
            !wanted().names(&format!("{FULL}0")),
            "a resolved hash is never a prefix of a longer word"
        );
    }

    #[test]
    fn a_word_ends_at_anything_but_a_letter_a_digit_or_an_underscore() {
        let w = wanted();
        for text in [
            "fix 1a2b3c4.",
            "(1a2b3c4)",
            "/commit/1a2b3c4d5e",
            "x-1a2b3c4-y",
        ] {
            assert!(w.mentioned_in(text), "{text}");
        }
        for text in ["x1a2b3c4", "1a2b3c4_more", "1a2b3c4zz", "1a2b3c"] {
            assert!(!w.mentioned_in(text), "{text}");
        }
    }

    #[test]
    fn git_prints_its_line_in_the_three_shapes_it_has() {
        let w = wanted();
        for line in [
            "[main 1a2b3c4] Fix",
            "[feat/x 1a2b3c4d5e] Fix",
            "[main (root-commit) 1a2b3c4] First",
            "[detached HEAD 1a2b3c4] Fix",
        ] {
            let entry = tool("git commit", Some(&format!("noise\n{line}\n 1 file")));
            assert!(w.made_by(&entry), "{line}");
        }
        for line in [
            "[1a2b3c4] no branch",
            "[main 1a2b3c5] other",
            "main 1a2b3c4",
        ] {
            assert!(!w.made_by(&tool("git commit", Some(line))), "{line}");
        }
        assert!(
            !w.made_by(&tool("echo '[main 1a2b3c4] Fix'", None)),
            "a line of the call is not its output"
        );
        let mut log = EntryLog::default();
        log.text(
            "2026-12-05 09:00",
            EntryKind::User,
            "pasted\n=> [main 1a2b3c4] Fix",
        );
        assert!(!w.made_by(&log.finish().remove(0)), "only a tool prints it");
    }

    #[test]
    fn probe_finds_its_bytes_across_a_block_boundary_in_any_case() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let mut body = vec![b'x'; PROBE_BUFFER - 3];
        body.extend_from_slice(b"1A2b3C4 tail");
        std::fs::write(&path, &body).unwrap();
        assert!(holds(&path, b"1a2b3c4").unwrap());
        std::fs::write(&path, vec![b'x'; PROBE_BUFFER * 2]).unwrap();
        assert!(!holds(&path, b"1a2b3c4").unwrap());
    }
}
