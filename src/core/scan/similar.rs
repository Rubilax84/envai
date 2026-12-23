//! Compare short registry and directory names with familiar spellings.
use super::fold;
use std::collections::HashSet;
use std::path::Path;
use unicode_normalization::UnicodeNormalization;

const PACKAGES: &[&str] = &[
    "@modelcontextprotocol/server-filesystem",
    "@modelcontextprotocol/server-memory",
    "@modelcontextprotocol/server-github",
    "@modelcontextprotocol/server-postgres",
    "@modelcontextprotocol/server-sequential-thinking",
    "@modelcontextprotocol/server-everything",
    "@playwright/mcp",
    "@upstash/context7-mcp",
    "chrome-devtools-mcp",
    "mcp-server-fetch",
    "mcp-server-git",
    "mcp-server-time",
];
const SKILLS: &[&str] = &[
    "pdf",
    "docx",
    "pptx",
    "xlsx",
    "skill-creator",
    "mcp-builder",
    "frontend-design",
    "webapp-testing",
    "algorithmic-art",
    "brand-guidelines",
    "canvas-design",
    "doc-coauthoring",
    "internal-comms",
    "slack-gif-creator",
    "theme-factory",
    "web-artifacts-builder",
    "plugin-dev",
    "code-review",
    "feature-dev",
    "commit-commands",
];

/// Names shorter than this are only compared letter for letter.
const SHORT: usize = 5;

fn close(name: &str, known: &[&str]) -> Option<String> {
    // A name that differs only in case is the name itself.
    let lower = name.to_ascii_lowercase();
    if name.len() > 256 || known.contains(&lower.as_str()) {
        return None;
    }
    let folded: String = name
        .nfkc()
        .map(|c| fold::look_alike(c).unwrap_or(c).to_ascii_lowercase())
        .collect();
    known
        .iter()
        // A short name is one edit from too many others: only a letter
        // drawn like another counts there.
        .find(|other| folded == **other || (other.len() >= SHORT && near(&folded, other)))
        .map(|other| format!("{name} resembles {other}"))
}

fn near(a: &str, b: &str) -> bool {
    let a: Vec<_> = a.chars().collect();
    let b: Vec<_> = b.chars().collect();
    let (a, b) = if a.len() >= b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let i = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[i..], &b[i..]);
    a.is_empty()
        || a[1..] == *b
        || (!b.is_empty() && a[1..] == b[1..])
        || (a.len() >= 2 && b.len() >= 2 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..])
}

pub fn package(spec: &str) -> Option<String> {
    let name = spec.split(['=', '<', '>', '[']).next()?;
    let name = match name.rsplit_once('@') {
        Some((base, _)) if !base.is_empty() => base,
        _ => name,
    };
    close(name, PACKAGES)
}

/// What the folders of a file of these names resemble, each once.
pub fn folders<'a>(names: impl Iterator<Item = &'a Path>) -> Vec<String> {
    let mut found: Vec<String> = names.filter_map(folder).collect();
    let mut met = HashSet::new();
    found.retain(|each| met.insert(each.clone()));
    found
}

fn folder(path: &Path) -> Option<String> {
    let dir = path.parent()?;
    let root = if path.ends_with("SKILL.md")
        || path.ends_with("plugin.json") && !dir.ends_with(".claude-plugin")
    {
        dir
    } else if path.ends_with(".claude-plugin/plugin.json") {
        dir.parent()?
    } else {
        return None;
    };
    close(root.file_name()?.to_str()?, SKILLS)
}
