//! What one Claude transcript says of an account's limits: the tokens each
//! of its messages used, by the minute, and every window Claude Code
//! recorded when it answered with a limit. A transcript only grows, so
//! each is read on from where the last read stopped; only lines a message
//! of the assistant can be are parsed, and of them only the few fields
//! read here. Nothing a message said is kept.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::windows::{Hit, Kind};
use crate::core::utc;

/// The messages remembered to count each once: Claude writes a message
/// over several lines, one for each of its blocks, each with its usage.
const REMEMBERED: usize = 32;
/// The longest line read: far past any message's, and a line longer than
/// it is skipped rather than held whole in memory.
const LINE_BYTES: usize = 16 * 1024 * 1024;
/// Where in a line its own `type` is looked for: Claude writes it first.
const HEAD: usize = 512;
const TYPE: &[u8] = b"\"type\":\"";
/// The kinds of line that are never a message of the assistant.
const NOT_MESSAGES: &[&[u8]] = &[
    b"user\"",
    b"system\"",
    b"progress\"",
    b"attachment\"",
    b"summary\"",
    b"file-history-snapshot\"",
    b"queue-operation\"",
    b"custom-title\"",
    b"ai-title\"",
    b"last-prompt\"",
];

/// One transcript as read so far.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scanned {
    /// How far it was read: the start of the first line not yet whole.
    pub offset: u64,
    /// Tokens by the first second of their minute.
    pub minutes: BTreeMap<i64, u64>,
    pub hits: Vec<Hit>,
    /// The latest messages counted, and what each counted.
    seen: Vec<(String, u64)>,
}

impl Scanned {
    /// Reads `path` on from where it stopped; a transcript shorter than
    /// that was written anew, and is read from its start.
    pub fn read_on(&mut self, path: &Path) -> std::io::Result<()> {
        self.read_on_within(path, LINE_BYTES)
    }

    /// `read_on` with no line read past `most` bytes: the rest of a longer
    /// one is skipped, and it is passed over once it is whole.
    fn read_on_within(&mut self, path: &Path, most: usize) -> std::io::Result<()> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() < self.offset {
            *self = Self::default();
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let read = (&mut reader)
                .take(most as u64)
                .read_until(b'\n', &mut line)?;
            if line.last() == Some(&b'\n') {
                self.offset += read as u64;
                if may_be_a_message(&line) {
                    self.take(&line);
                }
                continue;
            }
            if read < most {
                return Ok(());
            }
            match skip_line(&mut reader)? {
                Some(rest) => self.offset += read as u64 + rest,
                None => return Ok(()),
            }
        }
    }

    /// Forgets what is older than `since`, in seconds of the Unix time.
    pub fn forget_before(&mut self, since: i64) {
        self.minutes = self.minutes.split_off(&since);
        self.hits.retain(|hit| hit.at >= since);
    }

    fn take(&mut self, line: &[u8]) {
        let Ok(event) = serde_json::from_slice::<Event>(line) else {
            return;
        };
        let Some(at) = event.timestamp.as_deref().and_then(seconds) else {
            return;
        };
        if let Some(quota) = event.quota_limits.as_ref().or(event.rate_limit_info()) {
            self.hit(quota, at);
        }
        let Some(message) = event.message else {
            return;
        };
        let (Some(id), Some(usage)) = (message.id, message.usage) else {
            return;
        };
        let tokens = usage.counted();
        let before = match self.seen.iter_mut().find(|(seen, _)| *seen == id) {
            Some((_, counted)) => {
                let before = *counted;
                *counted = before.max(tokens);
                before
            }
            None => {
                if self.seen.len() == REMEMBERED {
                    self.seen.remove(0);
                }
                self.seen.push((id, tokens));
                0
            }
        };
        let more = tokens.saturating_sub(before);
        if more > 0 {
            let minute = self.minutes.entry(at - at.rem_euclid(60)).or_default();
            *minute = minute.saturating_add(more);
        }
    }

    fn hit(&mut self, quota: &Quota, at: i64) {
        let kind = quota.rate_limit_type.as_deref().and_then(Kind::named);
        let (Some(kind), Some(resets)) = (kind, quota.resets_at) else {
            return;
        };
        let reached = quota.status.as_deref() == Some("rejected");
        self.hits.push(Hit {
            kind,
            at,
            resets,
            reached,
        });
    }
}

/// Reads past the rest of a line: how many bytes, its `\n` among them, or
/// None when the file ends before the line does.
fn skip_line(reader: &mut impl BufRead) -> std::io::Result<Option<u64>> {
    let mut skipped = 0u64;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(None);
        }
        let (length, ends) = match buffer.iter().position(|&b| b == b'\n') {
            Some(at) => (at + 1, true),
            None => (buffer.len(), false),
        };
        reader.consume(length);
        skipped += length as u64;
        if ends {
            return Ok(Some(skipped));
        }
    }
}

/// Whether the line's own type, where it is said early, can be a message
/// of the assistant; one that says it late is parsed to be sure.
fn may_be_a_message(line: &[u8]) -> bool {
    let head = &line[..line.len().min(HEAD)];
    let Some(at) = head.windows(TYPE.len()).position(|part| part == TYPE) else {
        return true;
    };
    let kind = &line[at + TYPE.len()..];
    !NOT_MESSAGES.iter().any(|not| kind.starts_with(not))
}

fn seconds(timestamp: &str) -> Option<i64> {
    let at = utc::parse(timestamp)?;
    let since = at.duration_since(std::time::SystemTime::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Event {
    timestamp: Option<String>,
    message: Option<Message>,
    quota_limits: Option<Quota>,
    api_error_params: Option<ErrorParams>,
}

impl Event {
    fn rate_limit_info(&self) -> Option<&Quota> {
        self.api_error_params.as_ref()?.rate_limit_info.as_ref()
    }
}

#[derive(Deserialize)]
struct ErrorParams {
    rate_limit_info: Option<Quota>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Quota {
    status: Option<String>,
    resets_at: Option<i64>,
    rate_limit_type: Option<String>,
}

#[derive(Deserialize)]
struct Message {
    id: Option<String>,
    usage: Option<Usage>,
}

/// What Claude reports a message used. A read from the cache costs a
/// tenth of a token written, so it is left out of the count.
#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
}

impl Usage {
    fn counted(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_creation_input_tokens)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;

    use serde_json::{Value, json};

    use super::*;

    fn message(at: &str, id: &str, input: u64, output: u64) -> Value {
        json!({"parentUuid": "p", "isSidechain": false, "type": "assistant", "timestamp": at,
            "message": {"id": id, "content": [{"type": "text", "text": "words"}],
                "usage": {"input_tokens": input, "output_tokens": output,
                    "cache_creation_input_tokens": 10, "cache_read_input_tokens": 5000}}})
    }

    fn write(path: &Path, lines: &[Value]) {
        let mut file = File::options()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        for line in lines {
            writeln!(file, "{line}").unwrap();
        }
    }

    const T0: i64 = 1_796_000_400;

    #[test]
    fn tokens_are_counted_once_a_message_by_the_minute_and_cache_reads_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        write(
            &path,
            &[
                message("2026-12-01T10:00:05Z", "m1", 100, 1),
                message("2026-12-01T10:00:06Z", "m1", 100, 40),
                message("2026-12-01T10:00:59Z", "m2", 1, 1),
                message("2026-12-01T10:01:00Z", "m1", 100, 2),
                json!({"type": "user", "timestamp": "2026-12-01T10:02:00Z",
                "message": {"id": "u", "usage": {"input_tokens": 999}}}),
                message("not a time", "m3", 5, 5),
                json!({"type": "assistant", "timestamp": "2026-12-01T10:03:00Z", "message": {"id": "m4"}}),
            ],
        );
        let mut scanned = Scanned::default();
        scanned.read_on(&path).unwrap();
        let minute = utc_seconds("2026-12-01T10:00:00Z");
        assert_eq!(scanned.minutes, BTreeMap::from([(minute, 150 + 12)]));
    }

    fn utc_seconds(text: &str) -> i64 {
        seconds(text).unwrap()
    }

    #[test]
    fn a_transcript_is_read_on_from_where_it_stopped_and_anew_when_it_shrank() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        write(&path, &[message("2026-12-01T10:00:00Z", "m1", 1, 1)]);
        let mut half = File::options().append(true).open(&path).unwrap();
        write!(half, "{{\"type\":\"assistant\",\"timest").unwrap();
        let mut scanned = Scanned::default();
        scanned.read_on(&path).unwrap();
        let first = scanned.offset;
        assert_eq!(scanned.minutes.values().sum::<u64>(), 12);
        writeln!(half, "amp\":\"2026-12-01T10:05:00Z\",\"message\":{{\"id\":\"m2\",\"usage\":{{\"output_tokens\":7}}}}}}").unwrap();
        scanned.read_on(&path).unwrap();
        assert!(scanned.offset > first);
        assert_eq!(
            scanned.minutes.values().sum::<u64>(),
            19,
            "the line finished later"
        );
        scanned.read_on(&path).unwrap();
        assert_eq!(
            scanned.minutes.values().sum::<u64>(),
            19,
            "nothing read twice"
        );
        std::fs::write(
            &path,
            format!("{}\n", message("2026-12-01T11:00:00Z", "m9", 2, 0)),
        )
        .unwrap();
        scanned.read_on(&path).unwrap();
        assert_eq!(scanned.minutes.values().sum::<u64>(), 12, "written anew");
        assert!(
            Scanned::default()
                .read_on(&dir.path().join("none"))
                .is_err()
        );
    }

    #[test]
    fn a_limit_is_kept_from_either_record_and_old_ones_are_forgotten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        write(
            &path,
            &[
                json!({"type": "assistant", "timestamp": "2026-12-01T10:00:00Z", "isApiErrorMessage": true,
                "quotaLimits": {"status": "rejected", "resetsAt": T0, "rateLimitType": "five_hour"},
                "message": {"id": "e1", "usage": {"input_tokens": 0}}}),
                json!({"type": "assistant", "timestamp": "2026-12-02T10:00:00Z",
                "apiErrorParams": {"rate_limit_info": {"status": "allowed_warning", "resetsAt": T0 + 9,
                    "rateLimitType": "seven_day"}}}),
                json!({"type": "assistant", "timestamp": "2026-12-02T10:00:00Z",
                "quotaLimits": {"status": "rejected", "resetsAt": T0, "rateLimitType": "overage"}}),
                json!({"type": "assistant", "timestamp": "2026-12-02T10:00:00Z",
                "quotaLimits": {"status": "rejected", "rateLimitType": "five_hour"}}),
            ],
        );
        let mut scanned = Scanned::default();
        scanned.read_on(&path).unwrap();
        let day_one = utc_seconds("2026-12-01T10:00:00Z");
        let day_two = utc_seconds("2026-12-02T10:00:00Z");
        assert_eq!(
            scanned.hits,
            [
                Hit {
                    kind: Kind::FiveHours,
                    at: day_one,
                    resets: T0,
                    reached: true
                },
                Hit {
                    kind: Kind::Week,
                    at: day_two,
                    resets: T0 + 9,
                    reached: false
                },
            ]
        );
        assert!(scanned.minutes.is_empty(), "a refusal used nothing");
        scanned.minutes.insert(day_one, 3);
        scanned.minutes.insert(day_two, 4);
        scanned.forget_before(day_two);
        assert_eq!(scanned.minutes, BTreeMap::from([(day_two, 4)]));
        assert_eq!(scanned.hits.len(), 1);
    }

    #[test]
    fn only_lines_that_can_be_a_message_are_parsed() {
        assert!(may_be_a_message(
            br#"{"parentUuid":"x","type":"assistant","message":{}}"#
        ));
        assert!(!may_be_a_message(
            br#"{"parentUuid":"x","type":"user","message":{}}"#
        ));
        assert!(!may_be_a_message(br#"{"type":"file-history-snapshot"}"#));
        assert!(
            may_be_a_message(br#"{"type":"usered"}"#),
            "an unknown kind is parsed"
        );
        let late = format!("{{\"pad\":\"{}\",\"type\":\"user\"}}", "x".repeat(HEAD));
        assert!(
            may_be_a_message(late.as_bytes()),
            "said late: parsed to be sure"
        );
    }

    #[test]
    fn huge_token_counts_saturate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        write(
            &path,
            &[
                message("2026-12-01T10:00:05Z", "m1", u64::MAX, u64::MAX),
                message("2026-12-01T10:00:06Z", "m2", u64::MAX, 1),
            ],
        );
        let mut scanned = Scanned::default();
        scanned.read_on(&path).unwrap();
        let minute = utc_seconds("2026-12-01T10:00:00Z");
        assert_eq!(scanned.minutes, BTreeMap::from([(minute, u64::MAX)]));
    }

    #[test]
    fn a_line_past_the_cap_is_skipped_and_the_next_one_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let most = 512;
        let long = message("2026-12-01T10:00:05Z", "m1", 7, 0);
        let mut long = long.to_string();
        long.insert_str(1, &format!("\"pad\":\"{}\",", "x".repeat(2 * most)));
        fs::write(&path, format!("{long}\n{{\"type\":\"assistant\",")).unwrap();
        let mut scanned = Scanned::default();
        scanned.read_on_within(&path, most).unwrap();
        assert!(scanned.minutes.is_empty(), "{:?}", scanned.minutes);
        assert_eq!(
            scanned.offset as usize,
            long.len() + 1,
            "past the long line"
        );

        let open = dir.path().join("open.jsonl");
        fs::write(&open, "x".repeat(3 * most)).unwrap();
        let mut unfinished = Scanned::default();
        unfinished.read_on_within(&open, most).unwrap();
        assert_eq!(unfinished.offset, 0, "a long line not yet whole");

        fs::write(&path, format!("{long}\n")).unwrap();
        write(&path, &[message("2026-12-01T10:01:05Z", "m2", 3, 0)]);
        let mut next = Scanned::default();
        next.read_on_within(&path, most).unwrap();
        let minute = utc_seconds("2026-12-01T10:01:00Z");
        assert_eq!(next.minutes, BTreeMap::from([(minute, 3 + 10)]));
        let mut whole = Scanned::default();
        whole.read_on(&path).unwrap();
        assert_eq!(whole.minutes.len(), 2, "within the real cap both count");
    }

    #[test]
    fn only_the_last_messages_are_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.jsonl");
        let lines: Vec<Value> = (0..=REMEMBERED)
            .map(|n| message("2026-12-01T10:00:00Z", &format!("m{n}"), 1, 0))
            .chain([message("2026-12-01T10:00:00Z", "m0", 1, 0)])
            .collect();
        write(&path, &lines);
        let mut scanned = Scanned::default();
        scanned.read_on(&path).unwrap();
        assert_eq!(scanned.seen.len(), REMEMBERED);
        let each = 11;
        assert_eq!(
            scanned.minutes.values().sum::<u64>(),
            each * (REMEMBERED as u64 + 2)
        );
    }
}
