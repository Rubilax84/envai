//! What envai says of the MCP servers an agent starts with: what they
//! could do for a text that turns the agent.

use std::collections::BTreeSet;
use std::path::Path;

use crate::core::fsutil::tilde;
use crate::core::scan::escaped;
use crate::core::scan::exposure::{Exposed, Kind};

use super::theme::dim;

/// How many names are written out.
const NAMED: usize = 5;
/// How to leave servers out, where envai can.
const LEAVE_OUT: &str = "To start with only those you name: envai config allow-mcp <names>";

fn does(kind: Kind) -> &'static str {
    match kind {
        Kind::Browser => "drive a browser",
        Kind::Tracker => "act in an issue tracker",
        Kind::Commands => "run commands",
    }
}

fn names(names: &BTreeSet<String>) -> String {
    let some: Vec<String> = names.iter().take(NAMED).map(|name| escaped(name)).collect();
    let some = some.join(", ");
    match names.len().saturating_sub(NAMED) {
        0 => some,
        more => format!("{some} and {more} more"),
    }
}

fn kinds(exposed: &Exposed) -> Vec<String> {
    let told = exposed.by_kind.iter();
    told.map(|(kind, of)| format!("{} ({})", does(*kind), names(of)))
        .collect()
}

/// One line before a start; none where no server is known to reach out.
/// `can_choose` where envai can start the agent with only some.
pub fn at_start(exposed: &Exposed, title: &str, can_choose: bool) -> Option<String> {
    let kinds = kinds(exposed);
    if kinds.is_empty() {
        return None;
    }
    let mut said = format!(
        "envai: {title} may start with MCP servers that can {}; a text it reads could turn it to use them.",
        kinds.join(", ")
    );
    if can_choose {
        said = format!("{said} {LEAVE_OUT}");
    }
    Some(said)
}

/// All that is known, for `envai scan`. `unlisted` names what the agent may
/// have besides and no file tells.
pub fn listing(exposed: &Exposed, title: &str, home: &Path, unlisted: Option<&str>) -> String {
    let mut lines = Vec::new();
    if exposed.is_empty() {
        lines.push(format!("No MCP servers in the files {title} reads here"));
    } else {
        lines.push(format!("MCP servers {title} may start with here can:"));
        lines.extend(kinds(exposed).into_iter().map(|kind| format!("  {kind}")));
        if !exposed.unknown.is_empty() {
            let unknown = names(&exposed.unknown);
            lines.push(format!("  do what their names do not tell ({unknown})"));
        }
    }
    let unread = exposed.unread.iter();
    lines.extend(unread.map(|file| {
        let file = escaped(&tilde(file, home));
        format!("  not read, so its servers are not told: {file}")
    }));
    lines.extend(unlisted.map(|what| dim(format!("  Not listed: {what}")).to_string()));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_start_tells_only_of_servers_known_to_reach_out() {
        let mut exposed = Exposed {
            unknown: set(&["docs"]),
            ..Default::default()
        };
        assert_eq!(at_start(&exposed, "Claude", true), None);
        let many = set(&["a", "b", "c", "d", "e", "f\u{1b}[2J", "g"]);
        exposed.by_kind.insert(Kind::Browser, many);
        exposed.by_kind.insert(Kind::Commands, set(&["x\u{1b}[2J"]));
        let said = at_start(&exposed, "Claude", true).unwrap();
        assert!(said.contains("drive a browser (a, b, c, d, e and 2 more), run commands (x"));
        assert!(
            !said.contains('\u{1b}') && said.ends_with(LEAVE_OUT),
            "{said}"
        );
        let said = at_start(&exposed, "Codex", false).unwrap();
        assert!(!said.contains("allow-mcp"), "{said}");
    }

    #[test]
    fn a_scan_tells_of_all_and_of_what_it_cannot_tell() {
        let home = Path::new("/h");
        let none = listing(&Exposed::default(), "Codex", home, None);
        assert_eq!(none, "No MCP servers in the files Codex reads here");
        let exposed = Exposed {
            by_kind: [(Kind::Tracker, set(&["jira"]))].into(),
            unknown: set(&["docs"]),
            unread: ["/h/w/.mcp.json".into()].into(),
        };
        let said = listing(&exposed, "Claude", home, Some("connectors"));
        for part in [
            "act in an issue tracker (jira)",
            "do not tell (docs)",
            "not told: ~/w/.mcp.json",
            "Not listed: connectors",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }
    }
}
