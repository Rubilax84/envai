//! The keys along the bottom: what works on the selected profile, then what
//! always does.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span, Text};

use super::view::straw;
use super::{Dashboard, Mode};
use crate::core::profile::Kind;

const PICKING: [(&str, &str); 5] = [
    ("space", "edit, read or neither"),
    ("→", "look inside"),
    ("←", "go up"),
    ("enter", "save"),
    ("esc", "cancel"),
];
const TALKING: [(&str, &str); 2] = [("enter", "go on with it"), ("esc", "cancel")];
const GROUPING: [(&str, &str); 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
const COMMON: [(&str, &str); 3] = [("n", "new profile"), ("o", "own login here"), ("q", "quit")];

impl Dashboard {
    /// A key and its word stay together when the line is too narrow.
    pub(super) fn keys(&self, width: u16) -> Text<'static> {
        let mut lines = vec![Line::default()];
        let keys = self
            .key_list()
            .into_iter()
            .map(|pair| (pair, self.colour()));
        let newer = self.newer.as_ref().map(|_| ("e", "upgrade envai"));
        let ides = format!("set up {}", self.ides.join(", "));
        let ides = (!self.ides.is_empty()).then_some(("i", ides.as_str()));
        let common = newer.into_iter().chain(ides).chain(COMMON);
        let common = common.map(|pair| (pair, straw()));
        let keys: Vec<_> = match self.mode {
            Mode::Pick(_) => PICKING.map(|pair| (pair, self.colour())).into(),
            Mode::Groups(_) => GROUPING.map(|pair| (pair, self.colour())).into(),
            Mode::Talk(_) => TALKING.map(|pair| (pair, self.colour())).into(),
            _ => keys.chain(common).collect(),
        };
        for ((key, what), colour) in keys {
            let pair = [
                format!(" {key}").fg(colour).bold(),
                format!(" {what}  ").dim(),
            ];
            let needed = pair.iter().map(Span::width).sum::<usize>();
            let line = lines.last().map_or(0, Line::width);
            if line > 0 && line + needed > width as usize {
                lines.push(Line::default());
            }
            if let Some(line) = lines.last_mut() {
                line.extend(pair);
            }
        }
        Text::from(lines)
    }

    fn key_list(&self) -> Vec<(&'static str, &'static str)> {
        let mut keys = Vec::new();
        let Some(profile) = self.current() else {
            return keys;
        };
        keys.extend([("enter", "open"), ("h", "history")]);
        if self.is_told_here() {
            keys.push(("u", "stop using here"));
        } else if self.can_be_used_here() {
            keys.push(("u", "use here"));
        }
        keys.push(("r", "rename"));
        if self.can_be_default() {
            keys.push(("s", "use everywhere else"));
        }
        if profile.kind != Kind::Usual {
            let login = match profile.identity.signed_in() {
                true => "sign out",
                false => "sign in",
            };
            keys.extend([
                ("l", login),
                ("b", "base"),
                ("c", "confine"),
                ("f", "folders"),
                ("g", "groups"),
                ("w", "sites"),
                ("m", "mcp"),
                ("v", "update"),
                ("d", "doctor"),
            ]);
        }
        if matches!(profile.kind, Kind::Made | Kind::Own) {
            keys.push(("x", "remove"));
        }
        keys
    }
}
