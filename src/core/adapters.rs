//! Register optional capabilities once per built-in agent. The registry
//! stores stable AgentKind names, never Rust implementation names.
use super::agent::{Agent, AgentKind, AskPolicy, Outside, SignsIn};
use super::antigravity::Antigravity;
use super::claude::Claude;
use super::codex::Codex;
use super::recall::Format;
use super::usage::{self, Reader};
use super::usage_memo::{Stamper, unstamped};

pub struct Adapter {
    pub agent: &'static dyn Agent,
    pub outside: Option<&'static dyn Outside>,
    pub login: Option<&'static dyn SignsIn>,
    pub policy: Option<&'static dyn AskPolicy>,
    pub format: Format,
    pub usage: Reader,
    /// What tells that `usage` would read the same as last time.
    pub usage_stamp: Stamper,
}

impl AgentKind {
    pub fn adapter(self) -> Adapter {
        match self {
            Self::Claude => Adapter {
                agent: &Claude,
                outside: None,
                login: None,
                policy: None,
                format: Format::Claude,
                usage: usage::claude,
                usage_stamp: unstamped,
            },
            Self::Codex => Adapter {
                agent: &Codex,
                outside: Some(&Codex),
                login: Some(&Codex),
                policy: Some(&Codex),
                format: Format::Codex,
                usage: usage::codex,
                usage_stamp: usage::codex_stamp,
            },
            Self::Antigravity => Adapter {
                agent: &Antigravity,
                outside: Some(&Antigravity),
                login: None,
                policy: None,
                format: Format::Antigravity,
                usage: usage::antigravity,
                usage_stamp: unstamped,
            },
        }
    }
}

#[test]
fn registered_commands_round_trip_and_managed_agents_are_not_external() {
    for kind in AgentKind::ALL {
        let adapter = kind.adapter();
        assert_eq!(adapter.agent.command().parse::<AgentKind>().unwrap(), kind);
        assert_eq!(adapter.agent.is_managed(), adapter.outside.is_none());
    }
}
