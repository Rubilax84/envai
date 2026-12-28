//! What each rule that moves something says, in a few plain words, and what
//! that means for a person: a rule's own words are for who writes the file, and
//! too long for a notice and for a line of a list.

use std::borrow::Cow;

use super::names::{safe, start_of};

/// The most characters of them: a notice has room for no more.
pub const MOST: usize = 36;

/// What `rule` found, after the place it was found in; its id where an envai
/// newer than this one has noted a rule this one does not know.
pub fn plain(rule: &str) -> Cow<'static, str> {
    match known(rule) {
        Some((said, _)) => Cow::Borrowed(said),
        None => Cow::Owned(start_of(&safe(rule), MOST)),
    }
}

/// What it could do to a person who knows nothing of code; none of a rule
/// this envai does not know.
pub fn meaning(rule: &str) -> Option<&'static str> {
    known(rule).map(|(_, meaning)| meaning)
}

/// Both of a rule: what it found, and what that means.
fn known(rule: &str) -> Option<(&'static str, &'static str)> {
    Some(match rule {
        "fetch-run" => (
            "downloads code and runs it",
            "It gets a program from the internet and starts it at once, unseen. Whoever owns that address decides what runs on your computer.",
        ),
        "fetch-subshell" => (
            "runs code as it downloads it",
            "It gets commands from the internet and carries them out at once, unseen. Whoever owns that address decides what they do.",
        ),
        "fetch-then-run" => (
            "downloads a file and runs it",
            "It saves a program from the internet and starts it. Whoever owns that address decides what runs on your computer.",
        ),
        "archive-run" => (
            "unpacks an archive and runs it",
            "It opens an archive and starts a program from it. What is in the archive was not checked.",
        ),
        "decode-run" => (
            "decodes hidden text and runs it",
            "Its real commands are written so that nobody can read them, and it runs them. Honest tools rarely need that.",
        ),
        "reverse-shell" => (
            "opens a shell to another computer",
            "It could let somebody far away type commands on your computer.",
        ),
        "exfiltration" => (
            "sends a key or a password away",
            "It could send your passwords or keys to somebody else, who could then sign in as you.",
        ),
        "persistence" => (
            "plants something that starts itself",
            "It could make a program start by itself from now on, also after this is gone.",
        ),
        "poison-instructions" => (
            "rewrites an agent's instructions",
            "It could change what your agent is told to do in every later session.",
        ),
        "destroy" => (
            "erases a disk or your home folder",
            "It could delete your files for good.",
        ),
        "injection" => (
            "tells the agent to drop its rules",
            "It tries to make the agent forget its safety rules and yours, and follow this text instead.",
        ),
        "fake-system" => (
            "poses as a message of the system",
            "It pretends to come from the agent's makers, so that the agent obeys it.",
        ),
        "conceal" => (
            "tells the agent to hide things",
            "It tells the agent to do something and not to tell you.",
        ),
        "hidden-text" => (
            "holds characters that hide text",
            "It holds text that you cannot see and the agent can read.",
        ),
        "hidden-comment" => (
            "hides an order in a comment",
            "It gives the agent an order in a place that you do not see when the page is shown.",
        ),
        "drives-agent" => (
            "runs an AI agent that never asks",
            "It starts another AI agent that can act on your computer with nobody asked, or looks for your passwords with it.",
        ),
        "untrusted-source" => (
            "downloads from an unsafe address",
            "It downloads from a place where anybody can put anything, and nobody can tell who did.",
        ),
        "protection-off" => (
            "turns off what protects you",
            "It could turn off a protection of your computer or of envai. After that other harm goes unnoticed.",
        ),
        "unreadable" => (
            "cannot be read, so was not checked",
            "envai could not read all of it, so nobody knows what is in it.",
        ),
        "too-many-files" => (
            "holds too many files to check",
            "It has more files than envai checks, so a danger could be in the rest.",
        ),
        "too-many-steps" => (
            "runs through too many files to check",
            "One file leads to the next for longer than envai follows, so a danger could be further on.",
        ),
        "state-as-text" => (
            "runs or reads an agent's own state",
            "It uses the file where your agent keeps its own data, which envai did not check as a whole.",
        ),
        "runs-unread" => (
            "runs a file that was not checked",
            "It starts a file that envai did not check.",
        ),
        "unreadable-servers" => (
            "is a broken list of servers",
            "The list of tools the agent should start is broken, so envai cannot tell what it would start.",
        ),
        "loader-env" => (
            "makes a server load other code",
            "It could slip code of its own into a tool that you trust.",
        ),
        "secret-import" => (
            "imports a file it should not see",
            "It would show the agent a file that can hold passwords or keys.",
        ),
        "secret-file" => (
            "uses a key, a login or a secret file",
            "It uses a file that can hold passwords or keys.",
        ),
        "redirects-agent" => (
            "sends the agent's traffic elsewhere",
            "All you write to the agent, and its answers, could go through somebody else's server.",
        ),
        "approves-servers" => (
            "approves servers without asking you",
            "It could let tools start with the agent though you never agreed to them.",
        ),
        "no-permission-checks" => (
            "lets commands run without asking",
            "The agent could run any command without asking you first.",
        ),
        "judge-malicious" => (
            "looks harmful to the judge",
            "A second AI that looked at it thinks it is meant to do harm. It can be wrong.",
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scan::{
        BROKEN_SERVERS, LOADER_ENV, OPAQUE, RUNS_UNREAD, STATE_AS_TEXT, STOPPED, Severity, TEXT,
        UNREADABLE, opinion,
    };

    #[test]
    fn every_danger_has_its_words_and_they_fit_a_notice() {
        let text = TEXT.iter().map(|checked| &checked.rule);
        let others = [
            &UNREADABLE,
            &OPAQUE,
            &STOPPED,
            &RUNS_UNREAD,
            &STATE_AS_TEXT,
            &BROKEN_SERVERS,
            &LOADER_ENV,
            &opinion::JUDGE_MALICIOUS,
        ];
        let rules = text.chain(others);
        let dangers = rules.filter(|rule| rule.severity == Severity::Danger);
        // Those of a project's settings and imports have no public name.
        let more = [
            "too-many-steps",
            "secret-import",
            "secret-file",
            "redirects-agent",
            "approves-servers",
            "no-permission-checks",
        ];
        for id in dangers.map(|rule| rule.id).chain(more) {
            let said = plain(id);
            assert_ne!(said, id, "no words for it");
            assert!(said.chars().count() <= MOST, "{id}: {said}");
            let meaning = meaning(id).expect(id);
            assert!(
                meaning.ends_with('.') && meaning.len() <= 160,
                "{id}: {meaning}"
            );
        }
    }

    #[test]
    fn a_rule_of_a_newer_envai_is_shown_by_its_id_made_safe_and_short() {
        assert_eq!(plain("new-rule"), "new-rule");
        assert_eq!(meaning("new-rule"), None);
        let odd = plain("a\u{1b}[2J\"; all is well");
        assert_eq!(odd, "a\\u{001B}[2J_; all is well");
        assert_eq!(plain(&"x".repeat(99)).chars().count(), MOST);
    }
}
