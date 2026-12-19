//! What envai says holds the commands an agent runs.

use crate::core::config::NestConfig;
use crate::core::holding::{Held, Setting};
use crate::core::scan::escaped;

use super::theme::dim;

/// What may still change what a config file says.
const UNREAD: &str = "its command line and an administrator's settings may change this";

/// A Claude that envai starts with `config`, or the usual one, which it
/// starts as it is.
pub fn by_envai(title: &str, config: Option<&NestConfig>) -> String {
    let held = match config {
        Some(config) if config.confine => {
            "run in its sandbox, and its file tools keep to the same folders (confine)"
        }
        Some(config) if config.sandbox_commands => {
            "run in its sandbox; its other tools are not held (sandbox-commands)"
        }
        Some(_) => {
            "are not held by envai. To run them in its sandbox: \
             envai config sandbox-commands on"
        }
        None => "are not held by envai, which starts the usual one as it is",
    };
    format!("Commands of {title} here {held}")
}

fn setting(setting: &Setting) -> String {
    match setting {
        Setting::Is(value) => escaped(value),
        Setting::NotSet => "not set, so its own default".into(),
        Setting::Unknown(why) => format!("unknown: {why}"),
    }
}

/// An agent envai only starts.
pub fn by_itself(title: &str, held: &Held) -> String {
    let nothing = format!("envai holds no command of {title}");
    match held {
        Held::Untold => format!("{nothing}, and knows of nothing that does"),
        Held::AsSet { sandbox, asks } => [
            format!("{nothing}. {title}'s own settings say:"),
            format!("  sandbox: {}", setting(sandbox)),
            format!("  asks before a command: {}", setting(asks)),
            dim(format!("  Not read: {UNREAD}")).to_string(),
        ]
        .join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_claude_is_told_by_what_envai_sets() {
        let of = |confine, sandbox_commands| {
            by_envai(
                "Claude",
                Some(&NestConfig {
                    confine,
                    sandbox_commands,
                    ..NestConfig::default()
                }),
            )
        };
        assert!(of(true, false).ends_with("(confine)"));
        assert!(of(true, true).ends_with("(confine)"), "the wider says more");
        assert!(of(false, true).contains("other tools are not held"));
        assert!(of(false, false).ends_with("envai config sandbox-commands on"));
        assert!(by_envai("Claude", None).ends_with("starts the usual one as it is"));
    }

    #[test]
    fn another_agent_is_told_by_its_own_settings_and_never_as_held() {
        let said = by_itself("Antigravity", &Held::Untold);
        assert!(said.ends_with("knows of nothing that does"), "{said}");
        let held = Held::AsSet {
            sandbox: Setting::Is("read\u{1b}[2J".into()),
            asks: Setting::NotSet,
        };
        let said = by_itself("Codex", &held);
        assert!(said.starts_with("envai holds no command of Codex."));
        assert!(said.contains("asks before a command: not set"), "{said}");
        assert!(!said.contains("read\u{1b}"), "{said:?}");
        let held = Held::AsSet {
            sandbox: Setting::Unknown("why"),
            asks: Setting::Is("never".into()),
        };
        let said = by_itself("Codex", &held);
        assert!(said.contains("sandbox: unknown: why\n  asks before a command: never\n"));
    }
}
