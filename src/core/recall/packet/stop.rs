//! Why a session stopped, when its transcript says: a usage limit, an
//! error, a compaction it did not go on from, or the person's Esc. Only
//! the end of the transcript is read: what came later in it than any of
//! these (an answer, a call) means the session went on past it, and then
//! the transcript says nothing of a stop. The words kept are masked with
//! the rest of the packet.

use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::Value;

use super::super::entry::cut_bytes;
use super::super::format::Format;
use super::super::mask::mask;
use super::facts::INTERRUPTED;
use crate::core::talks;

/// Far more than the last few events a stop is told by.
const TAIL: u64 = 512 * 1024;
const SAID_CHARS: usize = 200;
/// How much of what an agent said is masked before it is cut to `SAID_CHARS`.
const MASK_BYTES: usize = 64 * 1024;
/// How Codex says it was stopped by a limit.
const CODEX_LIMIT: &str = "usage limit";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    /// The account's limit, in the agent's own words, and when it resets
    /// where the agent said.
    UsageLimit {
        said: String,
        resets: Option<SystemTime>,
    },
    Error(String),
    Compacted,
    ByUser,
}

impl Stop {
    pub fn text(&self) -> String {
        match self {
            Stop::UsageLimit { said, .. } => format!("a usage limit: {said}"),
            Stop::Error(said) => format!("an error: {said}"),
            Stop::Compacted => "a compaction, and nothing after it".to_owned(),
            Stop::ByUser => "the person stopped it (Esc)".to_owned(),
        }
    }
}

/// Why the session whose own transcript is at `path` stopped, if it says.
pub fn of(path: &Path, format: Format) -> Option<Stop> {
    let read: fn(&Value) -> Seen = match format {
        Format::Claude => claude,
        Format::Codex => codex,
        Format::Antigravity => return None,
    };
    last_stop(talks::last_lines(path, TAIL)?.iter().map(read))
}

/// What one event says of a stop.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    Stop(Stop),
    /// The session went on: what stopped it before is over.
    Went,
    Nothing,
}

fn last_stop(seen: impl Iterator<Item = Seen>) -> Option<Stop> {
    let mut stop = None;
    for said in seen {
        match said {
            Seen::Stop(found) => stop = Some(found),
            Seen::Went => stop = None,
            Seen::Nothing => {}
        }
    }
    stop
}

fn claude(event: &Value) -> Seen {
    match (event["type"].as_str(), event["subtype"].as_str()) {
        (Some("assistant"), _) if event["isApiErrorMessage"] == true => claude_error(event),
        (Some("assistant"), _) => Seen::Went,
        (Some("system"), Some("compact_boundary")) => Seen::Stop(Stop::Compacted),
        (Some("system"), Some("api_error")) => {
            let error = &event["error"];
            let said = error["formatted"].as_str().or(error["message"].as_str());
            Seen::Stop(Stop::Error(cut(said.unwrap_or("the API failed"))))
        }
        (Some("user"), _) if interrupted(&event["message"]["content"]) => Seen::Stop(Stop::ByUser),
        _ => Seen::Nothing,
    }
}

fn claude_error(event: &Value) -> Seen {
    let said = first_text(&event["message"]["content"]);
    if event["error"] != "rate_limit" {
        return Seen::Stop(Stop::Error(cut(said.unwrap_or("the API failed"))));
    }
    let params = &event["apiErrorParams"];
    let said = params["plan_limit_line"].as_str().or(said);
    let resets = event["quotaLimits"]["resetsAt"]
        .as_u64()
        .or(params["rate_limit_info"]["resetsAt"].as_u64())
        .and_then(|secs| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(secs)));
    Seen::Stop(Stop::UsageLimit {
        said: cut(said.unwrap_or("the limit is reached")),
        resets,
    })
}

fn codex(event: &Value) -> Seen {
    let payload = &event["payload"];
    match (event["type"].as_str(), payload["type"].as_str()) {
        (Some("event_msg"), Some("turn_aborted")) => Seen::Stop(Stop::ByUser),
        (Some("event_msg"), Some("error")) => {
            let said = cut(payload["message"].as_str().unwrap_or("the API failed"));
            match said.to_lowercase().contains(CODEX_LIMIT) {
                true => Seen::Stop(Stop::UsageLimit { said, resets: None }),
                false => Seen::Stop(Stop::Error(said)),
            }
        }
        (Some("event_msg"), Some("task_started" | "agent_message")) => Seen::Went,
        (Some("response_item"), Some(_)) => Seen::Went,
        _ => Seen::Nothing,
    }
}

/// A user turn the harness wrote when Esc was pressed.
fn interrupted(content: &Value) -> bool {
    first_text(content).is_some_and(|text| text.trim_start().starts_with(INTERRUPTED))
}

fn first_text(content: &Value) -> Option<&str> {
    match content {
        Value::String(text) => Some(text),
        Value::Array(blocks) => blocks.iter().find_map(|block| block["text"].as_str()),
        _ => None,
    }
}

/// Masked whole first, then cut: a secret the cut fell inside would
/// otherwise keep a prefix too short for its rule to know it. What is
/// masked is bounded to `MASK_BYTES`, far past what is kept.
fn cut(text: &str) -> String {
    let masked = mask(cut_bytes(text.trim(), MASK_BYTES));
    super::super::render::cut(masked.trim(), SAID_CHARS)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn claude_stop(events: &[Value]) -> Option<Stop> {
        last_stop(events.iter().map(claude))
    }

    fn limit() -> Value {
        json!({"type": "assistant", "isApiErrorMessage": true, "error": "rate_limit",
            "apiErrorParams": {"plan_limit_line": "You've hit your 5-hour limit · resets 12:10am",
                "rate_limit_info": {"resetsAt": 1_796_767_800_u64}},
            "quotaLimits": {"resetsAt": 1_796_767_800_u64, "rateLimitType": "five_hour"},
            "message": {"content": [{"type": "text", "text": "limit text"}]}})
    }

    fn answer() -> Value {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "done"}]}})
    }

    #[test]
    fn a_usage_limit_says_its_words_and_when_it_resets() {
        let stop = claude_stop(&[answer(), limit()]).unwrap();
        let resets = SystemTime::UNIX_EPOCH + Duration::from_secs(1_796_767_800);
        assert_eq!(
            stop,
            Stop::UsageLimit {
                said: "You've hit your 5-hour limit · resets 12:10am".into(),
                resets: Some(resets),
            }
        );
        let mut bare = limit();
        bare["apiErrorParams"] = json!({});
        bare["quotaLimits"] = json!({});
        let Some(Stop::UsageLimit { said, resets }) = claude_stop(&[bare]) else {
            panic!("still a limit");
        };
        assert_eq!((said.as_str(), resets), ("limit text", None));
        let mut from_info = limit();
        from_info["quotaLimits"] = json!({});
        assert!(matches!(
            claude_stop(&[from_info]),
            Some(Stop::UsageLimit {
                resets: Some(_),
                ..
            })
        ));
    }

    #[test]
    fn a_reset_past_what_time_can_hold_is_unknown() {
        for at in [u64::MAX, i64::MAX as u64 + 1] {
            let mut huge = limit();
            huge["quotaLimits"]["resetsAt"] = json!(at);
            let Some(Stop::UsageLimit { resets, .. }) = claude_stop(&[huge]) else {
                panic!("still a limit");
            };
            assert_eq!(resets, None, "{at}");
        }
    }

    #[test]
    fn a_secret_the_cut_falls_inside_is_masked_whole() {
        let token = format!("ghp_{}", "Ab1Cd2Ef3G".repeat(4));
        for lead in [SAID_CHARS - 10, SAID_CHARS - 4, SAID_CHARS - 30] {
            let text = format!("{} {token} and after", "a".repeat(lead));
            let said = cut(&text);
            assert!(!said.contains("ghp_"), "{lead}: {said}");
            assert!(!said.contains("Ab1C"), "{lead}: {said}");
            assert!(said.ends_with('…') || said.contains("[masked]"), "{said}");
        }
        assert_eq!(cut("  short and plain  "), "short and plain");
    }

    #[test]
    fn an_error_a_compaction_and_an_esc_are_each_a_stop() {
        let failed = json!({"type": "assistant", "isApiErrorMessage": true, "error": "server_error",
            "message": {"content": [{"type": "text", "text": "API Error: 500"}]}});
        assert_eq!(
            claude_stop(&[failed]),
            Some(Stop::Error("API Error: 500".into()))
        );
        let unsaid = json!({"type": "assistant", "isApiErrorMessage": true, "message": {}});
        assert_eq!(
            claude_stop(&[unsaid]),
            Some(Stop::Error("the API failed".into()))
        );
        let retry = json!({"type": "system", "subtype": "api_error",
            "error": {"message": "Connection error.", "formatted": "Can't reach the API server"}});
        assert_eq!(
            claude_stop(std::slice::from_ref(&retry)),
            Some(Stop::Error("Can't reach the API server".into()))
        );
        let plain = json!({"type": "system", "subtype": "api_error", "error": {"message": "m"}});
        assert_eq!(claude_stop(&[plain]), Some(Stop::Error("m".into())));
        let compact = json!({"type": "system", "subtype": "compact_boundary"});
        assert_eq!(claude_stop(&[compact]), Some(Stop::Compacted));
        let esc = json!({"type": "user",
            "message": {"content": [{"type": "text", "text": "[Request interrupted by user]"}]}});
        assert_eq!(claude_stop(&[esc]), Some(Stop::ByUser));
        let esc_text = json!({"type": "user", "message": {"content": "[Request interrupted by user for tool use]"}});
        assert_eq!(claude_stop(&[esc_text]), Some(Stop::ByUser));
        assert_eq!(claude_stop(&[retry, answer()]), None, "it went on");
    }

    #[test]
    fn a_session_that_went_on_or_said_nothing_has_no_stop() {
        let prompt = json!({"type": "user", "message": {"content": "next ask"}});
        let hook = json!({"type": "system", "subtype": "stop_hook_summary"});
        assert_eq!(claude_stop(&[limit(), answer()]), None);
        assert_eq!(claude_stop(&[prompt.clone(), hook]), None);
        assert!(matches!(
            claude_stop(&[limit(), prompt]),
            Some(Stop::UsageLimit { .. })
        ));
        assert_eq!(claude_stop(&[]), None);
    }

    #[test]
    fn codex_says_an_abort_an_error_and_its_limit() {
        let event = |kind: &str, message: &str| {
            json!({"type": "event_msg",
            "payload": {"type": kind, "message": message}})
        };
        let stop = |events: &[Value]| last_stop(events.iter().map(codex));
        assert_eq!(stop(&[event("turn_aborted", "")]), Some(Stop::ByUser));
        assert_eq!(
            stop(&[event("error", "boom")]),
            Some(Stop::Error("boom".into()))
        );
        assert_eq!(
            stop(&[event("error", "You've hit your Usage Limit")]),
            Some(Stop::UsageLimit {
                said: "You've hit your Usage Limit".into(),
                resets: None
            })
        );
        let item = json!({"type": "response_item", "payload": {"type": "message"}});
        assert_eq!(stop(&[event("error", "boom"), item]), None);
        assert_eq!(
            stop(&[event("error", "boom"), event("task_started", "")]),
            None
        );
        assert_eq!(stop(&[event("token_count", "")]), None);
    }

    #[test]
    fn only_the_end_of_a_transcript_is_read_and_antigravity_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let filler = answer().to_string();
        let mut body = format!("{}\n", limit());
        while body.len() < TAIL as usize + 1024 {
            body.push_str(&filler);
            body.push('\n');
        }
        body.push_str(&json!({"type": "system", "subtype": "compact_boundary"}).to_string());
        std::fs::write(&path, &body).unwrap();
        assert_eq!(of(&path, Format::Claude), Some(Stop::Compacted));
        assert_eq!(of(&path, Format::Antigravity), None);
        assert_eq!(of(&dir.path().join("none.jsonl"), Format::Claude), None);
        let texts = [
            Stop::UsageLimit {
                said: "x".into(),
                resets: None,
            }
            .text(),
            Stop::Error("e".into()).text(),
            Stop::Compacted.text(),
            Stop::ByUser.text(),
        ];
        assert_eq!(texts[0], "a usage limit: x");
        assert!(texts[1..].iter().all(|text| !text.is_empty()));
    }
}
