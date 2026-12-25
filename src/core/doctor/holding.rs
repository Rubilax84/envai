//! What holds an agent started here, as the doctor tells it: the guarantees
//! envai makes, and what runs outside the walls whatever they are. In short
//! lines, what holds apart from what does not, each reason said once.

use super::{Examined, Finding, Verdict};
use crate::core::confine::guarantees::{self, Walls};
use crate::core::confine::of_project;
use crate::core::confine::outside::{self, Status};
use crate::core::doors::Doors;
use crate::core::registry::RegistryStore;
use crate::core::scan::managed_files;

/// What envai makes hold for Claude here; for the agents it only starts,
/// nothing but the scan yet.
pub fn guarantees_hold(e: &Examined) -> Finding {
    const TITLE: &str = "What envai makes hold here";
    let config = e.record.config.in_folder(e.nest.root());
    let project = of_project(e.nest, e.nest.root());
    let walls = Walls::around(e.nest, &config, &project, &[]);
    let registry = RegistryStore::new(e.paths.registry_file()).load();
    let Ok(registry) = registry else {
        return Finding::new(Verdict::Broken, TITLE, "envai's list cannot be read");
    };
    let rows = guarantees::rows(walls.as_ref(), &Doors::known(&registry, e.paths));
    let is_held = guarantees::unheld(&rows).is_empty();
    let told = grouped(rows.iter().map(|row| Told {
        mark: match row.held {
            true => "held",
            false => "not held",
        },
        name: row.guarantee.name(),
        why: match row.held {
            // What holds needs no reason.
            true => "",
            false => &row.why,
        },
    }));
    let others = match config.strict.is_on() {
        true => "Codex and Antigravity are not started here: envai cannot wall them yet",
        false => "Codex and Antigravity get the scan alone",
    };
    let (verdict, first) = match (is_held, config.strict.is_on()) {
        (true, true) => (Verdict::Good, "strict, and Claude may start"),
        (true, false) => (Verdict::Good, "not strict, though all of it holds"),
        (false, false) => (Verdict::Good, "not strict: Claude starts all the same"),
        (false, true) => (Verdict::Broken, "strict, so Claude is not started"),
    };
    Finding::new(verdict, TITLE, format!("{first}\n{told}\n{others}"))
}

/// What Claude starts beside itself, and what of it nothing holds.
pub fn outside_the_walls(e: &Examined) -> Finding {
    const TITLE: &str = "What Claude starts beside itself";
    let config = e.record.config.in_folder(e.nest.root());
    let rows = outside::rows(&outside::Start {
        nest: e.nest,
        config: &config,
        project: &of_project(e.nest, e.nest.root()),
        args: &[],
        managed: &managed_files(),
    });
    let told = grouped(rows.iter().map(|row| Told {
        mark: match row.status {
            Status::Walled => "walled",
            Status::Off => "off",
            Status::Loose => "not held",
            Status::Unknown => "not known",
        },
        name: row.process.name(),
        why: &row.why,
    }));
    let is_held = rows.iter().all(|row| row.is_held());
    let (verdict, first) = match (is_held, config.strict.is_whole()) {
        (true, _) => (Verdict::Good, "nothing runs outside the walls"),
        (false, false) => (
            Verdict::Good,
            "what is not held can do all that you can; strict whole refuses it",
        ),
        (false, true) => (Verdict::Broken, "strict is whole, so Claude is not started"),
    };
    Finding::new(verdict, TITLE, format!("{first}\n{told}"))
}

struct Told<'a> {
    mark: &'static str,
    name: &'static str,
    why: &'a str,
}

/// What a line may take of a terminal 80 wide, whose margin is not counted.
const WIDTH: usize = 76;

/// A line for the names that share a mark and a reason, in the order they
/// come, the names in a column. A reason too long for it goes below.
fn grouped<'a>(told: impl Iterator<Item = Told<'a>>) -> String {
    let mut groups: Vec<(&str, Vec<&str>, &str)> = Vec::new();
    for Told { mark, name, why } in told {
        match groups.iter_mut().find(|it| it.0 == mark && it.2 == why) {
            Some(group) => group.1.push(name),
            None => groups.push((mark, vec![name], why)),
        }
    }
    let width = groups.iter().map(|it| it.0.len()).max().unwrap_or(0) + 2;
    let lines = groups.iter().map(|(mark, names, why)| {
        let names = names.join(", ");
        match why.is_empty() {
            true => format!("{mark:width$}{names}"),
            false if width + names.len() + why.len() + 2 <= WIDTH => {
                format!("{mark:width$}{names}: {why}")
            }
            false => format!("{mark:width$}{names}\n{:width$}{why}", ""),
        }
    });
    lines.collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_share_a_reason_share_a_line() {
        let told = [
            ("held", "a", ""),
            ("not held", "b", "no walls"),
            ("not held", "c", "no walls"),
            ("not held", "d", "other"),
        ];
        let told = told.map(|(mark, name, why)| Told { mark, name, why });
        assert_eq!(
            grouped(told.into_iter()),
            "held      a\nnot held  b, c: no walls\nnot held  d: other"
        );
    }

    #[test]
    fn a_reason_goes_below_only_where_it_does_not_fit() {
        let told = |why| {
            let mark = "off";
            grouped(
                [Told {
                    mark,
                    name: "a",
                    why,
                }]
                .into_iter(),
            )
        };
        let fits = "x".repeat(WIDTH - "off  a: ".len());
        assert_eq!(told(&fits), format!("off  a: {fits}"));
        let longer = format!("{fits}x");
        assert_eq!(told(&longer), format!("off  a\n     {longer}"));
    }
}
