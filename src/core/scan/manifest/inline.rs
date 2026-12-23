//! The parts a manifest holds itself, with no file of their own: the hooks
//! and the monitors whose commands run, the servers it starts, the pages of
//! its commands; and the addresses it has servers fetched from.

use serde_json::Value;

use super::super::servers::{self, Servers};
use super::super::{checks, follow};
use super::Part;

/// What one entry of a manifest holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Inline {
    /// The commands that run: of hooks, of monitors, and those a page of a
    /// command runs as it loads.
    pub commands: Vec<String>,
    pub servers: Servers,
    /// The addresses servers are fetched from, as they may be shown.
    pub remote: Vec<String>,
    /// The text of the pages, one after another.
    pub pages: String,
}

impl Inline {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Adds what `value`, which a key of the manifest gives as `part`,
    /// holds beside paths: an object, or each object of a list.
    pub fn add(&mut self, part: Part, value: &Value) {
        for held in objects(value) {
            match part {
                Part::Runs => follow::settings_commands(held, &mut self.commands),
                Part::Servers | Part::Languages => {
                    let servers = held.as_object().into_iter().flat_map(|all| all.values());
                    servers.for_each(|server| self.servers.add(server));
                }
                Part::Commands => self.add_pages(held),
                Part::Pages => {}
            }
        }
        if matches!(part, Part::Servers | Part::Languages) {
            let addresses = super::paths(part, value)
                .into_iter()
                .filter(|it| is_address(it));
            self.remote.extend(addresses.map(servers::masked_url));
        }
    }

    /// The commands of a manifest by name, those with their `content`.
    fn add_pages(&mut self, commands: &Value) {
        let commands = commands
            .as_object()
            .into_iter()
            .flat_map(|all| all.values());
        for page in commands.filter_map(|command| command.get("content")?.as_str()) {
            let on_load = checks::on_load(page);
            self.commands
                .extend(on_load.map(|command| command.as_str().to_owned()));
            self.pages.push_str(page);
            self.pages.push_str("\n\n");
        }
    }
}

/// Whether what is named as a path is an address (`https://...`).
fn is_address(named: &str) -> bool {
    named
        .trim_start()
        .split_once("://")
        .is_some_and(|(scheme, _)| {
            let mut letters = scheme.chars();
            letters
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic())
                && letters.all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        })
}

fn objects(value: &Value) -> Vec<&Value> {
    match value {
        Value::Object(_) => vec![value],
        Value::Array(all) => all.iter().filter(|each| each.is_object()).collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests;
