//! Whether a prompt after a compaction is worth a search, and by what. A
//! short prompt or a plain confirmation ("ok", "go on", "давай") names
//! nothing to search by, and what it would find is noise; one that refers
//! to the past outright ("as we decided", "go back to that variant") names
//! nothing either, but asks for the past, so it is searched by the names of
//! the last assistant turn (`last_turn`) beside its own words.

use crate::core::recall::bm25::{self, Term};

/// A prompt holding fewer content words than this (after stop words and
/// confirmation words; `sqlite_store` is one word, though it is searched
/// by its parts too) is skipped: two words rarely say which earlier entry
/// is meant, and the margin and floor cannot tell a match from chance.
pub(super) const MIN_CONTENT_TERMS: usize = 3;
/// How much of a long prompt (a pasted log) is read for its words.
pub(super) const PROMPT_CHARS: usize = 2000;

/// Words that only say "go on", in the languages the sessions are in.
const CONFIRMATIONS: &str = "ok okay yes yeah yep yup sure go ahead continue proceed please \
    thanks thank fine good great nice perfect lgtm done right correct agreed next keep going \
    да давай ок окей хорошо ага угу продолжай продолжи дальше делай сделай спасибо отлично \
    супер верно годится норм поехали вперед вперёд так добре гаразд продовжуй далі дякую";

/// Phrases that refer to something decided or tried before, lower case.
const PAST_REFERENCES: &[&str] = &[
    "as we decided",
    "we decided",
    "as decided",
    "we agreed",
    "as agreed",
    "go back to",
    "back to that",
    "that variant",
    "that option",
    "that approach",
    "as before",
    "like before",
    "before the compaction",
    "you said",
    "earlier",
    "previously",
    "remember",
    "как решили",
    "мы решили",
    "как договорились",
    "договорились",
    "вернись к",
    "вернёмся к",
    "вернемся к",
    "вернуться к",
    "как раньше",
    "как было",
    "тот вариант",
    "тот же вариант",
    "раньше",
    "ранее",
    "помнишь",
    "ты говорил",
    "ты предлагал",
    "як вирішили",
    "повернись до",
    "як раніше",
    "раніше",
];

/// What a prompt asks of the search.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Ask {
    /// Nothing: too short, or a confirmation.
    Skip,
    /// Its own words, the content terms of its head.
    Words(Vec<Term>),
    /// The past outright: the last assistant turn's names, with these terms.
    Past(Vec<Term>),
}

pub(super) fn ask(prompt: &str) -> Ask {
    let head: String = prompt.chars().take(PROMPT_CHARS).collect();
    let confirmations = bm25::query_terms(CONFIRMATIONS);
    let mut words: Vec<String> = Vec::new();
    let mut terms: Vec<Term> = Vec::new();
    for word in head.split_whitespace() {
        let mut said = bm25::query_terms(word);
        said.retain(|term| confirmations.binary_search(term).is_err());
        if !said.is_empty() {
            words.push(word.to_lowercase());
            terms.extend(said);
        }
    }
    terms.sort_unstable();
    terms.dedup();
    words.sort_unstable();
    words.dedup();
    let lower = head.to_lowercase();
    if PAST_REFERENCES.iter().any(|phrase| lower.contains(phrase)) {
        return Ask::Past(terms);
    }
    match words.len() >= MIN_CONTENT_TERMS {
        true => Ask::Words(terms),
        false => Ask::Skip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_prompts_and_confirmations_are_skipped() {
        for prompt in [
            "",
            "ok",
            "continue",
            "yes, go ahead please",
            "да, давай, продолжай дальше",
            "fix it",
            "ok thanks, looks good, keep going, lgtm",
        ] {
            assert_eq!(ask(prompt), Ask::Skip, "{prompt}");
        }
    }

    #[test]
    fn three_content_terms_are_searched_by() {
        let Ask::Words(terms) = ask("ok, now fix the flaky masks test in fence.rs") else {
            panic!("expected words");
        };
        assert!(terms.len() >= MIN_CONTENT_TERMS);
        assert!(terms.contains(&bm25::term("fence")));
        assert!(!terms.contains(&bm25::term("ok")));
        assert_eq!(
            ask("fix fence test"),
            Ask::Words(bm25::query_terms("fix fence test"))
        );
        assert_eq!(ask("fix fence"), Ask::Skip);
        assert_eq!(ask("sqlite_store"), Ask::Skip, "one identifier is one word");
        assert_eq!(ask("ok RESEND_LIMIT"), Ask::Skip);
    }

    #[test]
    fn an_explicit_reference_to_the_past_asks_even_when_short() {
        assert_eq!(ask("go back to that"), Ask::Past(bm25::query_terms("back")));
        assert_eq!(
            ask("Как решили, так и делай"),
            Ask::Past(bm25::query_terms("как решили"))
        );
        let Ask::Past(terms) = ask("use the sqlite variant as we decided") else {
            panic!("expected past");
        };
        assert!(terms.contains(&bm25::term("sqlite")));
    }

    #[test]
    fn only_the_head_of_a_long_prompt_is_read() {
        let long = format!("{} alpha beta gamma", "ok ".repeat(PROMPT_CHARS));
        assert_eq!(ask(&long), Ask::Skip);
    }
}
