//! Where a Claude transcript carries an agent's report outside a tool
//! result: a background task's `<task-notification>` (a user text, or a
//! `queued_command` attachment when it waited in the queue) and a
//! subagent's hand-back, an `<agent-message>` in a meta user text. None of
//! them is the person's; each may retell what the agent read.

use serde_json::Value;

use crate::core::recall::noise::strip_tags;

const REPORT_TAGS: &[&str] = &["task-notification", "agent-message"];
const ATTACHMENT: &str = "attachment";
const QUEUED_COMMAND: &str = "queued_command";

/// Whether `text` holds an agent's report.
pub(super) fn holds(text: &str) -> bool {
    strip_tags(text, REPORT_TAGS) != text
}

/// Whether `event`, one the reader keeps no entry of (an attachment, a meta
/// user text), brings an agent's report.
pub(super) fn arrives_unlogged(event: &Value) -> bool {
    let text = match event["type"].as_str() {
        Some(ATTACHMENT) if event[ATTACHMENT]["type"] == QUEUED_COMMAND => {
            &event[ATTACHMENT]["prompt"]
        }
        Some("user") if event["isMeta"] == true => &event["message"]["content"],
        _ => return false,
    };
    texts(text).any(holds)
}

/// A content's texts: the string, or each text block's.
fn texts(content: &Value) -> impl Iterator<Item = &str> {
    let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
    content
        .as_str()
        .into_iter()
        .chain(blocks.iter().filter_map(|block| block["text"].as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_report_tag_is_told_from_text_that_only_names_it() {
        assert!(holds(
            "<task-notification>\n<status>done</status>\n</task-notification>"
        ));
        assert!(holds(
            "Another Claude session sent a message:\n<agent-message from=\"a1\">x</agent-message>"
        ));
        assert!(!holds("plain words"));
        assert!(!holds("<task-notifications>x</task-notifications>"));
    }

    #[test]
    fn a_queued_notification_and_a_meta_hand_back_arrive_unlogged() {
        let queued = |prompt: Value| json!({"type": "attachment", "attachment": {"type": "queued_command", "prompt": prompt}});
        assert!(arrives_unlogged(&queued(json!(
            "<task-notification>x</task-notification>"
        ))));
        assert!(arrives_unlogged(&queued(
            json!([{"type": "text", "text": "<agent-message from=\"a\">x</agent-message>"}])
        )));
        assert!(!arrives_unlogged(&queued(json!("typed while it worked"))));
        let other = json!({"type": "attachment", "attachment": {"type": "hook_success", "content": "<task-notification>x</task-notification>"}});
        assert!(!arrives_unlogged(&other));
        let meta =
            |text: &str| json!({"type": "user", "isMeta": true, "message": {"content": text}});
        assert!(arrives_unlogged(&meta(
            "Another Claude session sent a message:\n<agent-message from=\"a\">r</agent-message>"
        )));
        assert!(!arrives_unlogged(&meta("Caveat: injected")));
        let plain = json!({"type": "user", "message": {"content": "<task-notification>x</task-notification>"}});
        assert!(
            !arrives_unlogged(&plain),
            "a plain user text is read by push_text"
        );
    }
}
