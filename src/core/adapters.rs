//! Register optional capabilities once per built-in agent. The registry
//! stores stable AgentKind names, never Rust implementation names.
use super::agent::{Agent, AgentKind, AskPolicy, Instructions, Judging, Outside, SignsIn};
use super::antigravity::Antigravity;
use super::claude::Claude;
use super::codex::Codex;
use super::holding::Holding;
use super::recall::Format;
use super::usage::{self, Reader, Recaller};
use super::usage_memo::{Stamper, unstamped};

pub struct Adapter {
    pub agent: &'static dyn Agent,
    pub outside: Option<&'static dyn Outside>,
    pub login: Option<&'static dyn SignsIn>,
    pub policy: Option<&'static dyn AskPolicy>,
    /// What its own settings say holds its commands; none where envai holds
    /// them itself.
    pub holding: Option<&'static dyn Holding>,
    /// What it reads as instructions, which envai reads before it starts.
    pub instructions: &'static dyn Instructions,
    /// How its own command judges what others would read.
    pub judging: &'static dyn Judging,
    pub format: Format,
    pub usage: Reader,
    /// What `usage` told last, where it takes seconds and the last answer is
    /// worth showing meanwhile.
    pub usage_told: Option<Recaller>,
    /// What tells that `usage` would read the same as last time.
    pub usage_stamp: Stamper,
    /// The variable in which it gives the programs it starts its session's
    /// id, when it gives one.
    pub session_var: Option<&'static str>,
}

impl AgentKind {
    pub fn adapter(self) -> Adapter {
        match self {
            Self::Claude => Adapter {
                agent: &Claude,
                outside: None,
                login: None,
                policy: None,
                holding: None,
                instructions: &Claude,
                judging: &Claude,
                format: Format::Claude,
                usage: usage::claude,
                usage_told: Some(usage::claude_told),
                usage_stamp: unstamped,
                session_var: Some("CLAUDE_CODE_SESSION_ID"),
            },
            Self::Codex => Adapter {
                agent: &Codex,
                outside: Some(&Codex),
                login: Some(&Codex),
                policy: Some(&Codex),
                holding: Some(&Codex),
                instructions: &Codex,
                judging: &Codex,
                format: Format::Codex,
                usage: usage::codex,
                usage_told: None,
                usage_stamp: usage::codex_stamp,
                session_var: Some("CODEX_THREAD_ID"),
            },
            Self::Antigravity => Adapter {
                agent: &Antigravity,
                outside: Some(&Antigravity),
                login: None,
                policy: None,
                holding: Some(&Antigravity),
                instructions: &Antigravity,
                judging: &Antigravity,
                format: Format::Antigravity,
                usage: usage::antigravity,
                usage_told: None,
                usage_stamp: unstamped,
                session_var: None,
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
