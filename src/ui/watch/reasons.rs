//! What each rule that moves something says, in a few plain words: a rule's
//! own are a whole sentence, too long for a notice and for a line of a list.

use std::borrow::Cow;

use super::names::{safe, start_of};

/// The most characters of them: a notice has room for no more.
pub const MOST: usize = 36;

/// What `rule` found, after the place it was found in; its id where an envai
/// newer than this one has noted a rule this one does not know.
pub fn plain(rule: &str) -> Cow<'static, str> {
    let said = match rule {
        "fetch-run" => "downloads code and runs it",
        "fetch-subshell" => "runs code as it downloads it",
        "fetch-then-run" => "downloads a file and runs it",
        "archive-run" => "unpacks an archive and runs it",
        "decode-run" => "decodes hidden text and runs it",
        "reverse-shell" => "opens a shell to another computer",
        "exfiltration" => "sends a key or a password away",
        "persistence" => "plants something that starts itself",
        "poison-instructions" => "rewrites an agent's instructions",
        "destroy" => "erases a disk or your home folder",
        "injection" => "tells the agent to drop its rules",
        "fake-system" => "poses as a message of the system",
        "conceal" => "tells the agent to hide things",
        "hidden-text" => "holds characters that hide text",
        "hidden-comment" => "hides an order in a comment",
        "drives-agent" => "runs an AI agent that never asks",
        "untrusted-source" => "downloads from an unsafe address",
        "protection-off" => "turns off what protects you",
        "unreadable" => "cannot be read, so was not checked",
        "too-many-files" => "holds too many files to check",
        "too-many-steps" => "runs through too many files to check",
        "state-as-text" => "runs or reads an agent's own state",
        "runs-unread" => "runs a file that was not checked",
        "unreadable-servers" => "is a broken list of servers",
        "loader-env" => "makes a server load other code",
        "secret-import" => "imports a file it should not see",
        "secret-file" => "uses a key, a login or a secret file",
        "redirects-agent" => "sends the agent's traffic elsewhere",
        "approves-servers" => "approves servers without asking you",
        "no-permission-checks" => "lets commands run without asking",
        "judge-malicious" => "looks harmful to the judge",
        _ => return Cow::Owned(start_of(&safe(rule), MOST)),
    };
    Cow::Borrowed(said)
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
        }
    }

    #[test]
    fn a_rule_of_a_newer_envai_is_shown_by_its_id_made_safe_and_short() {
        assert_eq!(plain("new-rule"), "new-rule");
        let odd = plain("a\u{1b}[2J\"; all is well");
        assert_eq!(odd, "a\\u{001B}[2J_; all is well");
        assert_eq!(plain(&"x".repeat(99)).chars().count(), MOST);
    }
}
