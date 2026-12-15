//! What each prompt after a session's compaction is given back unasked:
//! the session's entries from before the compaction that its words match
//! (#2). The first prompt after a compaction the session's own transcript
//! confirms builds the pool once (`pool`): every entry weighs its words,
//! and only the person's turns and the assistant text that quotes nothing
//! from outside, cleaned, can come back; that prompt
//! gets the entries closest to the work in flight (`summary`) and to its
//! own words. Every later prompt is searched in that pool alone, by BM25
//! only (no model is loaded on the path before a reply), under the gates:
//! a short prompt or a confirmation gets nothing, one that names the past
//! outright is searched by the last turn's names (`gate`, `last_turn`); an
//! entry must clear a floor and a margin, add a term, and not have been
//! put back since the compaction (`choose`); each is labelled with its age
//! and the files it names that changed since (`outdated`), inside a
//! wrapper it cannot leave, 2 KB at most (`block`). Each judged entry's
//! numbers go to a local log (`knee_log`). A session that never compacted
//! costs one missing file a prompt; a later prompt that takes longer than
//! [`PROMPT_BUDGET`] gives nothing.

mod block;
mod choose;
mod excerpt;
mod gate;
pub(crate) mod knee_log;
mod last_turn;
mod outdated;
mod pool;
mod seen;
pub(crate) mod store;
mod summary;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use self::block::{EXCERPT_CHARS, Item, block};
use self::choose::{Candidates, Verdict, choose};
use self::gate::Ask;
use self::knee_log::KneeLog;
use self::outdated::Outdated;
use self::pool::Pool;
use self::seen::Seen;
use self::store::SessionDir;
use super::bm25::{self, Bag, Term};
use super::cache::CachedEntry;
use super::entry::Entry;
use super::render::snippet_of;
use super::subagent_start::within;

/// A later prompt's whole search, from reading the pool to the block: far
/// under the 100 ms a person would notice before the reply starts.
pub const PROMPT_BUDGET: Duration = Duration::from_millis(80);
/// The prompt's terms it is searched by: its rarest in the pool, so a long
/// prompt is about its specific words, not its every word.
const PROMPT_TERMS: usize = 16;

/// One prompt of a main session, owned so it can be searched on a timer.
#[derive(Debug, Clone)]
pub struct Prompt {
    /// The real path of the session's transcript.
    pub transcript: PathBuf,
    /// The session's address, as `envai recall --show` takes it.
    pub address: String,
    /// The key its kept state is filed under.
    pub session: String,
    pub cache_dir: PathBuf,
    pub text: String,
    /// The session's folder, for files named relative to it.
    pub cwd: Option<PathBuf>,
}

/// Whether the session's compaction left a pool to search: one file looked for.
pub fn compacted(cache_dir: &Path, session: &str) -> bool {
    SessionDir::at(cache_dir, session).is_some_and(|dir| Seen::load(&dir).is_some())
}

/// The first prompt after a confirmed compaction: builds the pool from the
/// transcript's `entries` (`tainted` the assistant numbers left out) and
/// puts back what the `summary` and the prompt match.
pub fn first(
    prompt: &Prompt,
    entries: &[Entry],
    tainted: &[usize],
    summary: &str,
) -> Option<String> {
    let dir = SessionDir::at(&prompt.cache_dir, &prompt.session)?;
    if !dir.renew() {
        return None;
    }
    let (cached, texts) = pool::build(entries, tainted);
    let built = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_nanos();
    let mut seen = Seen::new(entries.len(), built);
    if !Pool::save(&dir, seen.stamp(), &cached, &texts) || !seen.save(&dir) {
        return None;
    }
    let pool = Pool {
        eligible: texts.iter().map(Option::is_some).collect(),
        entries: cached,
    };
    let bags: Vec<&Bag> = pool.entries.iter().map(|entry| &entry.bag).collect();
    let mut picked = summary::closest(summary, &bags, &pool.eligible);
    let (terms, by_prompt) = search(prompt, &pool, &seen);
    for index in by_prompt {
        if !picked.contains(&index) {
            picked.push(index);
        }
    }
    answer(prompt, &dir, &pool.entries, &mut seen, &picked, &terms)
}

/// Any later prompt, within [`PROMPT_BUDGET`]; nothing when the session
/// never compacted or the prompt is not worth a search.
pub fn later(prompt: Prompt) -> Option<String> {
    within(PROMPT_BUDGET, move || later_now(&prompt)).flatten()
}

fn later_now(prompt: &Prompt) -> Option<String> {
    let dir = SessionDir::at(&prompt.cache_dir, &prompt.session)?;
    let mut seen = Seen::load(&dir)?;
    let pool = Pool::load(&dir, seen.stamp())?;
    let (terms, picked) = search(prompt, &pool, &seen);
    answer(prompt, &dir, &pool.entries, &mut seen, &picked, &terms)
}

/// The prompt's terms and the pool indices it puts back, judged and logged.
fn search(prompt: &Prompt, pool: &Pool, seen: &Seen) -> (Vec<Term>, Vec<usize>) {
    let log = KneeLog::at(&prompt.cache_dir);
    let bags: Vec<&Bag> = pool.entries.iter().map(|entry| &entry.bag).collect();
    let terms = match gate::ask(&prompt.text) {
        Ask::Skip => {
            log.inspect(|log| log.skipped(&prompt.address, "short"));
            return (Vec::new(), Vec::new());
        }
        Ask::Words(terms) => terms,
        Ask::Past(mut terms) => {
            terms.extend(bm25::held(&last_turn::names(&prompt.transcript), &bags));
            terms.sort_unstable();
            terms.dedup();
            terms
        }
    };
    let query = bm25::specific(&terms, &bags, PROMPT_TERMS);
    let numbers: Vec<usize> = pool.entries.iter().map(|entry| entry.number).collect();
    let was_shown = |number: usize| seen.was_shown(number);
    let candidates = Candidates {
        bags: &bags,
        numbers: &numbers,
        eligible: &pool.eligible,
        limit: seen.limit,
        seen: &was_shown,
    };
    let judged = choose(&query, &candidates);
    match &log {
        Some(log) if judged.is_empty() => log.skipped(&prompt.address, "no-match"),
        Some(log) => log.judged(&prompt.address, &judged, &numbers),
        None => {}
    }
    let picked = judged
        .iter()
        .filter(|judged| judged.verdict == Verdict::Picked)
        .map(|judged| judged.index)
        .collect();
    (query, picked)
}

/// The block of the `picked` pool indices, those kept as shown.
fn answer(
    prompt: &Prompt,
    dir: &SessionDir,
    pool: &[CachedEntry],
    seen: &mut Seen,
    picked: &[usize],
    terms: &[Term],
) -> Option<String> {
    if picked.is_empty() {
        return None;
    }
    let mut outdated = Outdated::new(prompt.cwd.as_deref());
    let (numbers, items): (Vec<usize>, Vec<Item>) = picked
        .iter()
        .zip(Pool::texts(dir, picked))
        .filter_map(|(&index, text)| {
            let entry = &pool[index];
            let excerpt = snippet_of(&text?, terms, EXCERPT_CHARS);
            let item = Item {
                address: format!("{}#{}", prompt.address, entry.number),
                time: entry.time.clone(),
                kind: entry.kind.label().to_owned(),
                before: seen.limit.saturating_sub(entry.number) + 1,
                outdated: outdated.since(&excerpt, &entry.time),
                excerpt,
            };
            Some((entry.number, item))
        })
        .unzip();
    let (text, held) = block(&items)?;
    seen.add(numbers.into_iter().take(held));
    seen.save(dir);
    Some(text)
}

#[cfg(test)]
mod tests;
