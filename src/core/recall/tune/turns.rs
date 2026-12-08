//! What a transcript asks and answers: each question (a person's prompt, or
//! the brief that started a subagent - agents ask recall more than people
//! do) with the assistant texts that followed it, up to the next question.

use crate::core::recall::entry::{Entry, EntryKind};

/// "yes", "go on", "commit": not questions anything could be found by.
pub const MIN_QUESTION_CHARS: usize = 12;
pub const MIN_ANSWER_CHARS: usize = 40;

/// A question and the assistant texts long enough to be an answer, in order,
/// up to the next question.
#[derive(Debug, PartialEq, Eq)]
pub struct Turn<'a> {
    pub question: &'a str,
    pub answers: Vec<&'a str>,
}

pub fn turns_of(entries: &[Entry]) -> Vec<Turn<'_>> {
    let mut turns: Vec<Turn<'_>> = Vec::new();
    for entry in entries {
        match entry.kind {
            EntryKind::User => turns.push(Turn {
                question: &entry.text,
                answers: Vec::new(),
            }),
            EntryKind::Assistant if entry.text.chars().count() >= MIN_ANSWER_CHARS => {
                if let Some(turn) = turns.last_mut() {
                    turn.answers.push(&entry.text);
                }
            }
            EntryKind::Assistant | EntryKind::Tool(_) => {}
        }
    }
    turns.retain(|turn| {
        turn.question.chars().count() >= MIN_QUESTION_CHARS && !turn.answers.is_empty()
    });
    turns
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::core::recall::transcript::entries_from_str;

    pub(in crate::core::recall::tune) fn line(kind: &str, text: &str) -> String {
        serde_json::json!({"type": kind, "timestamp": "2026-12-03T09:00:00Z", "message": {"content": text}})
            .to_string()
    }

    pub(in crate::core::recall::tune) fn answer(text: &str) -> String {
        serde_json::json!({"type": "assistant", "timestamp": "2026-12-03T09:00:00Z",
            "message": {"content": [{"type": "text", "text": text}]}})
        .to_string()
    }

    pub(in crate::core::recall::tune) const Q1: &str = "how do I raise the compaction threshold";
    pub(in crate::core::recall::tune) const A1: &str =
        "Set it in the profile settings; the 300k string is ignored.";
    pub(in crate::core::recall::tune) const A2: &str =
        "Let me look at the settings file first, then decide.";

    #[test]
    fn a_question_gathers_every_answer_until_the_next_question() {
        let lines = [
            line("user", Q1),
            answer(A2),
            answer("Short aside."),
            answer(A1),
            line("user", "ok"),
            answer("Done: the threshold is now read from the profile."),
            line("user", "and what about the second machine there"),
        ];
        let entries = entries_from_str(&lines.join("\n"));
        assert_eq!(
            turns_of(&entries),
            vec![Turn {
                question: Q1,
                answers: vec![A2, A1]
            }],
            "short answers, short questions and unanswered ones are dropped"
        );
        assert_eq!(
            turns_of(&entries_from_str(&answer(A1))),
            vec![],
            "no question yet"
        );
    }
}
