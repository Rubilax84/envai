//! When a login stops working, in the words the dashboard and the status
//! page both use.

use std::time::{Duration, SystemTime};

use super::ago;

/// A login that ends within a week is said to end soon: there is time left
/// to renew it before work stops.
pub const SOON: Duration = Duration::from_secs(7 * 24 * 60 * 60);

pub const RENEW: &str = "/login in Claude renews it";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    Later(String),
    Soon(String),
    Over,
}

impl Ending {
    pub fn of(ends: SystemTime, now: SystemTime) -> Self {
        match ends.duration_since(now) {
            Err(_) => Ending::Over,
            Ok(left) if left <= SOON => Ending::Soon(ago::since(now, ends)),
            Ok(_) => Ending::Later(ago::since(now, ends)),
        }
    }

    pub fn text(&self) -> String {
        match self {
            Ending::Later(left) | Ending::Soon(left) => format!("ends in {left}"),
            Ending::Over => "ended".into(),
        }
    }

    /// What asks to be done now.
    pub fn is_pressing(&self) -> bool {
        !matches!(self, Ending::Later(_))
    }
}
