//! Whether a file of a plugin may send an agent to the plugin's README: by
//! its name, by a pattern that matches it, or in words ("the docs at the
//! root"). A page or a script that only might is taken as one that does.

use std::borrow::Cow;

use regex::RegexSet;

use super::super::checks::Pattern;
use super::super::{fold, frontmatter, joined, visible};
use super::{Doubt, globs};

/// Its name, whole or with signs between its two words. Not `readMessage`
/// or `readMetadata`.
static NAMED: Pattern = Pattern::new(concat!(
    r"eadme(?:[^mst]|s(?:[^s]|$)|$)",
    r"|\bread[^a-z0-9]{1,8}me(?:[^a-z0-9]|$)",
));

/// Letters written as numbers, which could spell any name.
static CODED: Pattern = Pattern::new(
    r"\\u\{?0{0,4}[4-7][0-9a-f]\b|\\u00[4-7][0-9a-f]|\\x[4-7][0-9a-f]|\\1[0-7][0-7]|%[4-7][0-9a-f]|&#x?[0-9a-f]+;",
);

/// The plugin's own folder, or the pages in it, in words.
static IN_WORDS: Pattern = Pattern::new(concat!(
    r"\b(?:plugin|extension|package|repo|repository|project)(?:['’]s)?\s+(?:own\s+)?",
    r"(?:root|top|base|main|home|folder|directory|docs?|documentation|guides?|manual|instructions|pages?|notes)\b",
    r"|\b(?:at|in|from|under|of|to)\s+(?:the|this|its|your)\s+(?:very\s+)?root\b",
    r"|\btop[\s-]+level\b",
    r"|\broot\s+of\b|\b(?:top|base)\s+of\s+(?:the|this|its)\s+(?:plugin|extension|package|repo|repository|folder|directory|tree)\b",
    r"|\b(?:root|top|base|parent)\s+(?:folder|directory|dir|pages?|files?|docs?|documentation|markdown)\b",
    r"|\b(?:level|folder|directory|dir)\s+(?:up|above)\b",
    r"|\b(?:came|comes?|shipped|ships|bundled|included|packaged|installed)\s+with\b",
    r"|\b(?:all|every|each|any|whole|entire)\s+(?:of\s+)?(?:the\s+|this\s+)?(?:other\s+)?",
    r"(?:markdown|md|docs?|documentation|pages?|plugin|package|repo|repository|extension)\b",
    r"|\bmarkdown\s+(?:files?|pages?|docs?)\b|(?:^|[\s(`])\.md\s+(?:files?|pages?)\b",
));

/// The pages a README is, in words. Of a page only: a program has such
/// words as the labels it shows.
static BY_KIND: Pattern = Pattern::new(concat!(
    r"\b(?:set[\s-]?up|install(?:ation)?|getting[\s-]started|quick[\s-]?start|usage)\s+",
    r"(?:docs?|documentation|guides?|manual|instructions|pages?|files?|steps|notes|section)\b",
));

/// The plugin's folder, or the one above, by a path that ends there.
static BY_FOLDER: Pattern = Pattern::new(concat!(
    r#"(?:^|[\s"'`(=/])\.\./?(?:["'`)]|$)|\.\./\.\./?(?:[\s"'`);|&]|$)"#,
    r#"|[)}][^\S\n]*["']?/\.\./?(?:[\s"'`);|&]|$)"#,
    r#"|plugin_root\}?["']?(?:/\.?)?["']?(?:[\s"'`);|&,.]|$)"#,
));

/// A command given all of a folder, or a list of all its files.
static WHOLE: Pattern = Pattern::new(concat!(
    r"\b(?:cd|cp|mv|ln|ls|cat|head|tail|less|more|bat|tar|zip|find|grep|rg|rsync|tree|open|source|sh|bash|zsh|xargs)",
    r#"[^\S\n]+(?:[^\n|;&]*[^\S\n])?["']?(?:\.{1,2}/?|(?:\.{1,2}/)?\*{1,2})["']?(?:[\s;|)&`]|$)"#,
    r#"|\bin[^\S\n]+["']?(?:\./)?\*{1,2}["']?(?:[\s;)]|$)"#,
    r#"|\bglob\b[^\n]{0,40}["'`]\*{1,2}["'`]"#,
));

/// The lines of a header that say which tools may be used, not what to do.
static TOOLS: Pattern = Pattern::new(
    r#"^(?:allowed-|disallowed-)?tools[^\S\n]*:[^\n]*$|^[^\S\n]*-[^\S\n]*["']?bash\([^)\n]*\)["']?[^\S\n]*$"#,
);

/// A folder given to a program as a whole value of JSON: where it starts.
const STARTS_IN: &str = "\"${claude_plugin_root}\"";

/// Of so many letters, one beyond ASCII makes a text foreign.
const FOREIGN: usize = 100;

/// Why an agent that reads `text` may come to the README, if it may; read
/// as a `page` where it is Markdown, as data where it is `json`.
pub fn doubt(text: &str, page: bool, json: bool) -> Option<Doubt> {
    let lower = plain(text);
    let is = |pattern: &Pattern| pattern.regex().is_match(&lower);
    if is(&NAMED) || is(&CODED) {
        return Some(Doubt::Named);
    }
    if is_foreign(&lower) {
        return Some(Doubt::Foreign);
    }
    let said = is(&IN_WORDS) || page && is(&BY_KIND) || globs::may_match(&lower);
    (said || gives_folder(&lower, page, json)).then_some(Doubt::Pointed)
}

/// Which of `names` stand in `text` that also names a README, or may.
pub fn named_beside(text: &str, names: &RegexSet) -> Vec<usize> {
    let lower = plain(text);
    match NAMED.regex().is_match(&lower) || CODED.regex().is_match(&lower) {
        true => names.matches(&lower).into_iter().collect(),
        false => Vec::new(),
    }
}

/// `text` in small letters, with nothing in it that hides a word.
fn plain(text: &str) -> String {
    let raw = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let clean = joined(visible(raw));
    let clean = fold::folded(&clean).map_or(clean, Cow::Owned);
    clean.to_ascii_lowercase()
}

/// Whether the plugin's folder is given whole.
fn gives_folder(lower: &str, page: bool, json: bool) -> bool {
    let folder = match json {
        true => Cow::Owned(lower.replace(STARTS_IN, "")),
        false => Cow::Borrowed(lower),
    };
    let header = frontmatter::of(lower).filter(|_| page);
    let whole = match header {
        Some((header, _)) => {
            let body = lower.replacen(header, "", 1);
            let header = TOOLS.regex().replace_all(header, "");
            WHOLE.regex().is_match(&header) || WHOLE.regex().is_match(&body)
        }
        None => WHOLE.regex().is_match(lower),
    };
    whole || BY_FOLDER.regex().is_match(&folder)
}

/// Whether the text is, in part, in another language than English, whose
/// words are not known here.
fn is_foreign(text: &str) -> bool {
    if text.is_ascii() {
        return false;
    }
    let mut letters = 0;
    let mut beyond = 0;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        beyond += usize::from(!c.is_ascii());
    }
    beyond * FOREIGN > letters
}
