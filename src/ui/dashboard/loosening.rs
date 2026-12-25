//! What a changed option lets an agent do that it could not do before: said
//! in one sentence, for a person to say yes to. One that only takes away is
//! not asked about. The watch asks for itself, in the quarantine.

use crate::core::config::NestConfig;
use crate::core::scan::only;

const CONFINE: &str =
    "Claude may then read and change files outside the folder and reach any site.";
const STRICT: &str = "An agent may then start here even where a guarantee does not hold.";
const WHOLE: &str = "Claude's hooks and MCP servers may then run, outside the walls.";
const SANDBOX: &str =
    "Unless confine is on, Claude's commands may then change any file and reach any site.";
const SITES: &str = "Claude may then reach any site, and send there what it reads.";
const JUDGE: &str = "The files of its folders may then go to a judge they were kept from.";
const SERVERS: &str = "Claude then takes every MCP server it finds, and they run outside confine.";

/// What `after` opens that was shut `before`, if anything.
pub(super) fn opens(before: &NestConfig, after: &NestConfig) -> Option<&'static str> {
    let lost = |was: bool, is: bool| was && !is;
    let opened = [
        (lost(before.confine, after.confine), CONFINE),
        (after.strict < before.strict, strict_lost(after)),
        (
            lost(before.sandbox_commands, after.sandbox_commands),
            SANDBOX,
        ),
        (
            lost(before.allow_net.is_some(), after.allow_net.is_some()),
            SITES,
        ),
        (
            lost(before.allow_mcp.is_some(), after.allow_mcp.is_some()),
            SERVERS,
        ),
        (only::opens(before.judge, after.judge), JUDGE),
    ];
    let first = opened.into_iter().find(|(opens, _)| *opens);
    first.map(|(_, means)| means)
}

fn strict_lost(after: &NestConfig) -> &'static str {
    match after.strict.is_on() {
        true => WHOLE,
        false => STRICT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scan::only::Only;
    use crate::core::strictness::Strictness;

    #[test]
    fn strict_is_asked_about_at_each_step_down() {
        let at = |strict| NestConfig {
            strict,
            ..NestConfig::default()
        };
        let opens = |before, after| opens(&at(before), &at(after));
        assert_eq!(opens(Strictness::Whole, Strictness::On), Some(WHOLE));
        assert_eq!(opens(Strictness::Whole, Strictness::Off), Some(STRICT));
        assert_eq!(opens(Strictness::On, Strictness::Whole), None);
    }

    /// One wall as a test builds it: up or down.
    type Wall = fn(bool) -> NestConfig;

    const WALLS: [(&str, Wall, &str); 6] = [
        (
            "confine",
            |up| NestConfig {
                confine: up,
                ..NestConfig::default()
            },
            CONFINE,
        ),
        (
            "strict",
            |up| NestConfig {
                strict: if up { Strictness::On } else { Strictness::Off },
                ..NestConfig::default()
            },
            STRICT,
        ),
        (
            "sandbox-commands",
            |up| NestConfig {
                sandbox_commands: up,
                ..NestConfig::default()
            },
            SANDBOX,
        ),
        (
            "allow-net",
            |up| NestConfig {
                allow_net: up.then(Vec::new),
                ..NestConfig::default()
            },
            SITES,
        ),
        (
            "allow-mcp",
            |up| NestConfig {
                allow_mcp: up.then(|| vec!["docs".into()]),
                ..NestConfig::default()
            },
            SERVERS,
        ),
        (
            "judge",
            |up| NestConfig {
                judge: up.then(|| Only::typed("local").unwrap()).flatten(),
                ..NestConfig::default()
            },
            JUDGE,
        ),
    ];

    #[test]
    fn a_wall_taken_down_is_said_and_one_put_up_or_left_is_not() {
        for (name, wall, means) in WALLS {
            assert_eq!(opens(&wall(true), &wall(false)), Some(means), "{name}");
            assert_eq!(opens(&wall(false), &wall(true)), None, "{name}");
            assert_eq!(opens(&wall(true), &wall(true)), None, "{name}");
            assert_eq!(opens(&wall(false), &wall(false)), None, "{name}");
        }
    }

    #[test]
    fn a_list_changed_for_another_opens_nothing_it_would_have_to_ask_about() {
        let naming = |names: &[&str]| NestConfig {
            allow_net: Some(names.iter().map(|name| name.to_string()).collect()),
            allow_mcp: Some(names.iter().map(|name| name.to_string()).collect()),
            ..NestConfig::default()
        };
        assert_eq!(opens(&naming(&[]), &naming(&["a.example"])), None);
        assert_eq!(opens(&naming(&["a.example"]), &naming(&[])), None);
    }
}
