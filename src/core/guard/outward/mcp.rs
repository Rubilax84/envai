//! A call of an MCP server's tool: what its name says of it, and who gets
//! it. Nothing else it is given is read, for a field may hold anything.

use serde_json::Value;

use super::{Kind, Outward, is_name};

/// What a tool does, as far as its name says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Writes,
    /// Only reads, or works on this computer alone.
    Stays,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Called {
    pub verb: Verb,
    /// The server and the tool, as one name; none where it is no name.
    name: Option<String>,
    to: Vec<String>,
}

const START: &str = "mcp__";
const WRITES: [&str; 47] = [
    "add",
    "append",
    "apply",
    "approve",
    "archive",
    "assign",
    "cancel",
    "clear",
    "close",
    "comment",
    "copy",
    "create",
    "delete",
    "deploy",
    "edit",
    "forward",
    "insert",
    "invite",
    "label",
    "mark",
    "merge",
    "move",
    "patch",
    "post",
    "publish",
    "push",
    "put",
    "react",
    "remove",
    "rename",
    "reopen",
    "replace",
    "reply",
    "respond",
    "restore",
    "save",
    "send",
    "set",
    "share",
    "submit",
    "transfer",
    "trash",
    "unarchive",
    "unlabel",
    "update",
    "upload",
    "write",
];
const READS: [&str; 24] = [
    "browse",
    "check",
    "count",
    "describe",
    "download",
    "explain",
    "export",
    "fetch",
    "find",
    "get",
    "inspect",
    "list",
    "lookup",
    "preview",
    "query",
    "read",
    "retrieve",
    "screenshot",
    "search",
    "show",
    "snapshot",
    "status",
    "view",
    "wait",
];
/// Servers whose tools work on this computer alone, whatever they are called.
const HERE: [&str; 5] = [
    "blender",
    "codeglance",
    "scheduled-tasks",
    "terminal",
    "visualize",
];
/// The same by how their names start: the Claude app's own, and envai's rooms.
const HERE_START: [&str; 2] = ["ccd_", "envai-room"];
/// Browsers and desktops: a click may send something or nothing.
const HANDS: [&str; 5] = [
    "claude_browser",
    "claude-in-chrome",
    "playwright",
    "chrome-devtools",
    "computer-use",
];
/// Fields that name who gets it, by a word in the name of the tool.
const NAMING: [(&[&str], &[&str], Shape); 5] = [
    (
        &["send", "reply", "forward", "draft", "email", "mail"],
        &["to", "cc", "bcc"],
        Shape::Address,
    ),
    (&["event"], &["attendees", "attendeeEmails"], Shape::Address),
    (
        &["share", "invite"],
        &["emailAddress", "email"],
        Shape::Address,
    ),
    // A link anybody may open.
    (&["share"], &["permissionId"], Shape::Anyone),
    (
        &["message", "post", "reply", "send"],
        &["channel", "channel_id", "channelId"],
        Shape::Channel,
    ),
];
const CHANNEL_CHARS: usize = 80;

#[derive(Debug, Clone, Copy)]
enum Shape {
    Address,
    Channel,
    Anyone,
}

impl Called {
    /// None for a tool that is no MCP server's.
    pub fn of(tool: &str, input: &Value) -> Option<Self> {
        let (server, tool) = tool.strip_prefix(START)?.split_once("__")?;
        let words = words(tool);
        Some(Self {
            verb: verb(server, &words),
            name: Some(format!("{server}/{tool}")).filter(|name| is_name(name)),
            to: recipients(&words, input),
        })
    }

    pub fn outward(&self) -> Vec<Outward> {
        match (self.verb, &self.name) {
            (Verb::Writes, Some(name)) if !self.to.is_empty() => {
                let each = self.to.iter().take(super::MOST);
                each.map(|who| Outward::new(Kind::Mcp, Some(format!("{name} {who}"))))
                    .collect()
            }
            (Verb::Writes, name) => vec![Outward::new(Kind::Mcp, name.clone())],
            (Verb::Stays | Verb::Unknown, _) => Vec::new(),
        }
    }
}

/// By the first word of the tool's name that says it.
fn verb(server: &str, words: &[String]) -> Verb {
    let server = server.to_ascii_lowercase();
    if HERE.contains(&server.as_str()) || HERE_START.iter().any(|start| server.starts_with(start)) {
        return Verb::Stays;
    }
    if HANDS.iter().any(|hands| server.contains(hands)) {
        return Verb::Unknown;
    }
    let says = |word: &String| match word.as_str() {
        word if WRITES.contains(&word) => Some(Verb::Writes),
        word if READS.contains(&word) => Some(Verb::Stays),
        _ => None,
    };
    words.iter().find_map(says).unwrap_or(Verb::Unknown)
}

/// `sendMessage`, `send_message` and `send-message` alike.
fn words(tool: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut was_small = false;
    for c in tool.chars() {
        if !c.is_alphanumeric() || c.is_uppercase() && was_small {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut().filter(|_| c.is_alphanumeric()) {
            word.extend(c.to_lowercase());
        }
        was_small = c.is_lowercase() || c.is_numeric();
    }
    words
}

fn recipients(words: &[String], input: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for (tools, fields, shape) in NAMING {
        if !words.iter().any(|word| tools.contains(&word.as_str())) {
            continue;
        }
        for field in fields {
            found.extend(texts(&input[*field]).filter_map(|text| shape.of(text)));
        }
    }
    found.extend(repository(input));
    found
}

/// A field's text, or each of a list, which may be of people with an `email`.
fn texts(value: &Value) -> impl Iterator<Item = &str> {
    let many = value.as_array().into_iter().flatten();
    let one = std::iter::once(value).chain(many);
    one.filter_map(|each| each.as_str().or_else(|| each["email"].as_str()))
}

/// GitHub's servers take the two apart, others as one.
fn repository(input: &Value) -> Option<String> {
    let repo = input["repo"].as_str()?;
    let whole = match input["owner"].as_str() {
        Some(owner) => format!("{owner}/{repo}"),
        None => repo.to_owned(),
    };
    let (owner, repo) = whole.split_once('/')?;
    let fits = |part: &str| {
        !part.is_empty()
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (fits(owner) && fits(repo)).then_some(whole)
}

impl Shape {
    /// `text` where it is of this shape.
    fn of(self, text: &str) -> Option<String> {
        let fits = match self {
            Self::Address => text.split_once('@').is_some_and(|(who, host)| {
                !who.is_empty() && host.contains('.') && !host.contains('@') && is_name(text)
            }),
            Self::Channel => {
                let name = text.strip_prefix('#').unwrap_or(text);
                let plain = |c: char| c.is_alphanumeric() || "-_".contains(c);
                !name.is_empty() && name.chars().count() <= CHANNEL_CHARS && name.chars().all(plain)
            }
            Self::Anyone => text == "anyoneWithLink",
        };
        fits.then(|| text.to_owned())
    }
}
