//! The account's own count of its five hours and week: the endpoint Claude
//! Code's `/usage` and its status line read, asked with the profile's login.
//!
//! The token is read where Claude Code keeps it (`.credentials.json` in the
//! profile, else the macOS Keychain), held in memory for the one request and
//! sent to api.anthropic.com alone, over https with no redirect. It is never
//! written, printed or renewed: a token about to expire is not used, and the
//! estimate from the transcripts stands until Claude Code renews it. Whatever
//! goes wrong (no login, no network, a refusal, an answer of another shape)
//! is the same `None`, so nothing of the token reaches an error.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use ureq::Agent;

use super::keychain;
use super::windows::{Limits, Window};
use crate::core::plain_file;
use crate::core::{net, utc};

const ADDRESS: &str = "https://api.anthropic.com/api/oauth/usage";
/// The header Claude Code sends with its login's token.
const BETA: (&str, &str) = ("anthropic-beta", "oauth-2025-04-20");
/// The longest a look at the limits waits for the answer, all of it.
const WAIT: Duration = Duration::from_secs(5);
/// A token that expires within this many seconds is left to Claude Code.
const SPARE: i64 = 60;
const CREDENTIALS: &str = ".credentials.json";

/// Tells a profile's windows as its account's server counts them.
pub trait Server: Sync {
    /// None where it cannot be told; the caller estimates then.
    fn limits(&self, profile: &Path, now: i64) -> Option<Limits>;
}

/// Anthropic's own server, asked with the profile's login.
pub struct Anthropic;

impl Server for Anthropic {
    fn limits(&self, profile: &Path, now: i64) -> Option<Limits> {
        let token = token(&stored(profile)?, now)?;
        answer(&ask(&token)?)
    }
}

/// A login's token; it has no `Debug`, so it is never printed by mistake.
struct Token(String);

/// What Claude Code keeps of the profile's login, as it keeps it.
fn stored(profile: &Path) -> Option<Vec<u8>> {
    in_a_file(profile).or_else(|| keychain::login(profile))
}

fn in_a_file(profile: &Path) -> Option<Vec<u8>> {
    plain_file::bytes(&profile.join(CREDENTIALS)).ok()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Stored {
    claude_ai_oauth: Option<Oauth>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Oauth {
    access_token: Option<String>,
    /// Milliseconds of the Unix time.
    expires_at: Option<i64>,
}

/// The token while it holds for a while yet; none when expired, about to
/// be, of no known end or missing.
fn token(stored: &[u8], now: i64) -> Option<Token> {
    let oauth = serde_json::from_slice::<Stored>(stored)
        .ok()?
        .claude_ai_oauth?;
    let ends = oauth.expires_at? / 1000;
    let token = oauth
        .access_token
        .filter(|token| !token.trim().is_empty())?;
    (ends > now.saturating_add(SPARE)).then_some(Token(token))
}

fn ask(token: &Token) -> Option<String> {
    let agent: Agent = net::careful()
        .timeout_global(Some(WAIT))
        .max_redirects(0)
        .build()
        .into();
    let response = agent
        .get(ADDRESS)
        .header("Authorization", format!("Bearer {}", token.0))
        .header(BETA.0, BETA.1)
        .call()
        .ok()?;
    net::read(response).ok()
}

#[derive(Deserialize)]
struct Answer {
    five_hour: Option<Said>,
    seven_day: Option<Said>,
}

#[derive(Deserialize)]
struct Said {
    utilization: Option<f64>,
    resets_at: Option<String>,
}

/// Both windows, or none: half an answer is not the account's word on it.
fn answer(body: &str) -> Option<Limits> {
    let answer = serde_json::from_str::<Answer>(body).ok()?;
    Some(Limits {
        five_hours: window(answer.five_hour?)?,
        week: window(answer.seven_day?)?,
    })
}

fn window(said: Said) -> Option<Window> {
    let share = said.utilization.filter(|share| share.is_finite())?;
    // Reached is the raw share's word: 99.5% rounds up but is not full yet,
    // so it shows as 99% until the account itself says 100.
    let reached = share >= 100.0;
    let percent = if reached {
        100
    } else {
        share.round().clamp(0.0, 99.0) as u8
    };
    Some(Window {
        resets: said.resets_at.as_deref().and_then(moment),
        reached,
        reported: Some(percent),
        ..Window::default()
    })
}

/// `2026-12-18T16:10:00+00:00` in seconds of the Unix time; a moment in any
/// other zone is left unknown rather than misread.
fn moment(text: &str) -> Option<i64> {
    let universal = match text.strip_suffix("+00:00") {
        Some(bare) => format!("{bare}Z"),
        None => text.to_owned(),
    };
    let at = utc::parse(&universal)?;
    let since = at.duration_since(std::time::SystemTime::UNIX_EPOCH).ok()?;
    i64::try_from(since.as_secs()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_797_593_000;

    fn stored(token: &str, expires_in: i64) -> Vec<u8> {
        let expires = (NOW + expires_in) * 1000;
        format!(r#"{{"claudeAiOauth":{{"accessToken":"{token}","refreshToken":"r","expiresAt":{expires}}}}}"#)
            .into_bytes()
    }

    #[test]
    fn a_login_kept_in_a_file_is_read_from_a_file_alone() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(in_a_file(dir.path()), None);
        let file = dir.path().join(CREDENTIALS);
        std::fs::write(&file, "{}").unwrap();
        assert_eq!(in_a_file(dir.path()), Some(b"{}".to_vec()));
        std::fs::remove_file(&file).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&file).status();
        assert!(made.unwrap().success());
        let (told, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || told.send(in_a_file(dir.path())));
        assert_eq!(asked.recv_timeout(Duration::from_secs(10)), Ok(None));
    }

    #[test]
    fn a_token_is_used_only_while_it_holds_for_a_while_yet() {
        let held = token(&stored("abc", 3600), NOW).map(|token| token.0);
        assert_eq!(held.as_deref(), Some("abc"));
        assert!(token(&stored("abc", SPARE + 1), NOW).is_some());
        assert!(
            token(&stored("abc", SPARE), NOW).is_none(),
            "about to expire"
        );
        assert!(token(&stored("abc", -10), NOW).is_none(), "expired");
        assert!(token(&stored(" ", 3600), NOW).is_none(), "blank");
        let no_end = br#"{"claudeAiOauth":{"accessToken":"abc"}}"#;
        assert!(token(no_end, NOW).is_none(), "no known end");
        assert!(token(br#"{"claudeAiOauth":null}"#, NOW).is_none());
        assert!(token(br#"{}"#, NOW).is_none());
        assert!(token(b"not json", NOW).is_none());
    }

    const BODY: &str = r#"{
        "five_hour": {"utilization": 34.5, "utilization_precise": 34.5,
            "resets_at": "2026-12-18T16:10:00+00:00", "locked_reason": null},
        "seven_day": {"utilization": 49.2, "resets_at": "2026-12-24T06:00:00.123Z"},
        "seven_day_opus": null, "extra_usage": {"is_enabled": true}
    }"#;

    #[test]
    fn the_answer_gives_each_windows_share_and_reset() {
        let limits = answer(BODY).unwrap();
        assert_eq!(
            limits.five_hours,
            Window {
                resets: Some(1_797_610_200),
                reported: Some(35),
                ..Window::default()
            }
        );
        assert_eq!(limits.week.reported, Some(49));
        assert_eq!(limits.week.resets, Some(1_798_092_000));
        assert!(limits.is_reported());
    }

    #[test]
    fn a_full_window_is_reached_and_odd_shares_are_held_in_bounds() {
        let said = |share: &str| {
            let body = format!(
                r#"{{"five_hour":{{"utilization":{share}}},"seven_day":{{"utilization":0}}}}"#
            );
            answer(&body).map(|limits| (limits.five_hours.reported, limits.five_hours.reached))
        };
        assert_eq!(said("100.0"), Some((Some(100), true)));
        assert_eq!(said("99.4"), Some((Some(99), false)));
        assert_eq!(said("99.5"), Some((Some(99), false)), "rounds up, not full");
        assert_eq!(
            said("99.99"),
            Some((Some(99), false)),
            "rounds up, not full"
        );
        assert_eq!(said("100"), Some((Some(100), true)));
        assert_eq!(said("100.3"), Some((Some(100), true)));
        assert_eq!(said("130"), Some((Some(100), true)));
        assert_eq!(said("-3"), Some((Some(0), false)));
        assert_eq!(said("null"), None, "no share is no answer");
    }

    #[test]
    fn half_an_answer_or_another_shape_is_none() {
        assert!(answer(r#"{"five_hour":{"utilization":5}}"#).is_none());
        assert!(answer(r#"{"five_hour":null,"seven_day":{"utilization":5}}"#).is_none());
        assert!(answer(r#"{"error":{"type":"authentication_error"}}"#).is_none());
        assert!(answer("<html>").is_none());
    }

    #[test]
    fn a_reset_is_read_in_universal_time_alone() {
        assert_eq!(moment("2026-12-18T16:10:00+00:00"), Some(1_797_610_200));
        assert_eq!(moment("2026-12-18T16:10:00Z"), Some(1_797_610_200));
        assert_eq!(moment("2026-12-18T18:10:00+02:00"), None);
        assert_eq!(moment("soon"), None);
        let body = r#"{"five_hour":{"utilization":5,"resets_at":"tomorrow"},
            "seven_day":{"utilization":5}}"#;
        let limits = answer(body).unwrap();
        assert_eq!((limits.five_hours.resets, limits.week.resets), (None, None));
    }
}
