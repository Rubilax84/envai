//! The top-level help, its commands listed in sections. clap 4 gives
//! subcommands one heading only, so the list is written here from the
//! command definitions themselves and put into the help template: a new
//! command shows without a word here, under "Other commands" until it is
//! given a section.

use std::fmt::Write as _;

use clap::Command;

/// Each visible top-level command, by name, in the section it is listed in.
pub const SECTIONS: &[(&str, &[&str])] = &[
    (
        "Profiles",
        &[
            "list", "current", "use", "unuse", "add", "alias", "default", "init", "login",
            "logout", "status", "config", "group", "github", "remove",
        ],
    ),
    (
        "Agents and installation",
        &[
            "run",
            "update",
            "upgrade",
            "versions",
            "ls-remote",
            "install",
            "uninstall",
            "ide",
            "codeglance",
        ],
    ),
    (
        "Sessions and coordination",
        &["recall", "handoff", "memory", "conflicts", "room"],
    ),
    (
        "Usage and diagnostics",
        &["limits", "doctor", "skin", "help"],
    ),
    (
        "Protection",
        &[
            "scan", "guard", "review", "copy", "watch", "asker", "why", "approval",
        ],
    ),
];

const OTHER: &str = "Other commands";

/// `cmd` with its commands listed under `sections` in its help.
pub fn grouped(cmd: Command, sections: &[(&str, &[&str])]) -> Command {
    let list = sectioned_list(&cmd, sections);
    let header = *cmd.get_styles().get_header();
    cmd.help_template(format!(
        "{{before-help}}{{about-with-newline}}\n{{usage-heading}} {{usage}}\n\n\
         {list}\n\n{header}Options:{header:#}\n{{options}}{{after-help}}"
    ))
}

/// The commands `cmd` shows (its `help` included), each under the section
/// that names it, the rest under "Other commands"; a section with
/// nothing to show is left out.
fn sectioned_list(cmd: &Command, sections: &[(&str, &[&str])]) -> String {
    let mut built = cmd.clone();
    built.build();
    let shown: Vec<&Command> = built
        .get_subcommands()
        .filter(|c| !c.is_hide_set())
        .collect();
    let width = shown.iter().map(|c| c.get_name().len()).max().unwrap_or(0);
    let placed = |c: &&Command| {
        sections
            .iter()
            .any(|(_, names)| names.contains(&c.get_name()))
    };
    let mut groups: Vec<(&str, Vec<&Command>)> = sections
        .iter()
        .map(|(title, names)| {
            let members = names
                .iter()
                .filter_map(|name| shown.iter().find(|c| c.get_name() == *name).copied())
                .collect();
            (*title, members)
        })
        .collect();
    groups.push((
        OTHER,
        shown.iter().filter(|c| !placed(c)).copied().collect(),
    ));
    let header = cmd.get_styles().get_header();
    let mut out = Vec::new();
    for (title, members) in groups.into_iter().filter(|(_, m)| !m.is_empty()) {
        let mut block = format!("{header}{title}:{header:#}");
        for member in members {
            let _ = write!(
                block,
                "\n  {:width$}  {}",
                member.get_name(),
                line_of(member)
            );
        }
        out.push(block);
    }
    out.join("\n\n")
}

/// The command's one-line help and its visible aliases, as clap writes them.
fn line_of(cmd: &Command) -> String {
    let about = cmd.get_about().map(|a| a.to_string()).unwrap_or_default();
    let aliases: Vec<&str> = cmd.get_visible_aliases().collect();
    match aliases.len() {
        0 => about,
        1 => format!("{about} [alias: {}]", aliases[0]),
        _ => format!("{about} [aliases: {}]", aliases.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;
    use crate::commands::Cli;

    fn plain(cmd: Command) -> String {
        cmd.color(clap::ColorChoice::Never)
            .render_help()
            .to_string()
    }

    fn sample() -> Command {
        Command::new("t")
            .subcommand(Command::new("one").about("First"))
            .subcommand(Command::new("two").about("Second").visible_alias("2"))
            .subcommand(
                Command::new("three")
                    .about("Third")
                    .visible_aliases(["3", "iii"]),
            )
            .subcommand(Command::new("secret").about("Hidden").hide(true))
    }

    #[test]
    fn every_visible_command_is_in_exactly_one_section() {
        let mut cli = Cli::command();
        cli.build();
        let named: Vec<&str> = SECTIONS
            .iter()
            .flat_map(|(_, n)| n.iter().copied())
            .collect();
        for verb in cli.get_subcommands().filter(|c| !c.is_hide_set()) {
            let times = named.iter().filter(|n| **n == verb.get_name()).count();
            assert_eq!(times, 1, "{} is in {times} sections", verb.get_name());
        }
        for name in &named {
            let verb = cli.find_subcommand(name);
            assert!(
                verb.is_some_and(|v| !v.is_hide_set()),
                "{name} is in a section but not a visible command"
            );
        }
    }

    #[test]
    fn the_help_lists_the_sections_in_order_and_each_command_once() {
        let help = plain(grouped(Cli::command(), SECTIONS));
        let mut at = 0;
        for (title, names) in SECTIONS {
            let heading = format!("\n{title}:\n");
            let found = help[at..]
                .find(&heading)
                .unwrap_or_else(|| panic!("{title}"));
            at += found + heading.len();
            for name in *names {
                let line = format!("\n  {name} ");
                assert_eq!(help.matches(&line).count(), 1, "{name} in\n{help}");
            }
        }
        assert!(!help.contains("Commands:"), "{help}");
        assert!(!help.contains(OTHER), "{help}");
        assert!(help.contains("Options:\n  -h, --help"), "{help}");
        assert!(help.ends_with("Run it without a command for the dashboard.\n"));
        for hidden in ["shell", "complete", "which"] {
            assert!(!help.contains(&format!("\n  {hidden} ")), "{hidden}");
        }
    }

    #[test]
    fn a_command_no_section_names_is_listed_under_other_commands() {
        let help = plain(grouped(sample(), &[("Known", &["one", "help"])]));
        assert!(
            help.contains("\nKnown:\n  one    First\n  help   "),
            "{help}"
        );
        assert!(
            help.contains("\nOther commands:\n  two    Second [alias: 2]\n"),
            "{help}"
        );
    }

    #[test]
    fn hidden_and_unknown_names_and_empty_sections_are_left_out() {
        let sections: &[(&str, &[&str])] = &[
            ("Empty", &["secret", "gone"]),
            ("All", &["one", "two", "three", "help"]),
        ];
        let help = plain(grouped(sample(), sections));
        assert!(!help.contains("Empty:"), "{help}");
        assert!(!help.contains("secret"), "{help}");
        assert!(!help.contains(OTHER), "{help}");
        assert!(
            help.contains("\n  three  Third [aliases: 3, iii]\n"),
            "{help}"
        );
    }
}
