//! What is published of each program envai installs, beside what this Mac
//! has: one line each, a line that cannot be told saying why.

use std::collections::BTreeMap;

use anyhow::Result;

use super::newest::Newest;
use super::os::THIS_COMPUTER;
use super::program::{CLAUDE, Program, Tool};
use super::release::{Line, ReleaseSource, Version};

/// Where each program's newest is asked.
pub struct Published<'a> {
    pub claude: &'a dyn ReleaseSource,
    /// The npm registry, for a package.
    pub npm: &'a dyn Fn(&'static str) -> Box<dyn Newest>,
    pub codeglance: &'a dyn Newest,
}

/// What this Mac has.
pub struct Here<'a> {
    /// Every Claude on it, with the profiles that use each.
    pub claudes: &'a BTreeMap<Version, Vec<String>>,
    pub installed: &'a dyn Fn(Tool) -> bool,
}

/// The lines for `programs`, the names aligned.
pub fn listing(programs: &[Program], published: &Published, here: &Here) -> String {
    let rows: Vec<(String, String)> = programs
        .iter()
        .flat_map(|program| rows(program, published, here))
        .collect();
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let lines: Vec<String> = rows
        .iter()
        .map(|(name, said)| format!("{name:width$}  {said}").trim_end().to_owned())
        .collect();
    lines.join("\n")
}

fn rows(program: &Program, published: &Published, here: &Here) -> Vec<(String, String)> {
    match program {
        Program::Claude(_) => [Line::Stable, Line::Latest]
            .map(|line| {
                let said = published.claude.newest(line);
                (format!("{CLAUDE}@{}", line.path()), claude(said, here))
            })
            .into(),
        Program::Tool(tool) => {
            let said = newest(*tool, published).map(|version| match version {
                Some(version) => version.to_string(),
                None => "its installer brings the newest; no versions are listed".into(),
            });
            let mark = match (here.installed)(*tool) {
                true => "  installed",
                false => "",
            };
            vec![(tool.to_string(), told(said.map(|said| said + mark)))]
        }
    }
}

/// A Claude version, and whether this Mac has it and who uses it.
fn claude(said: Result<Version>, here: &Here) -> String {
    told(said.map(|version| match here.claudes.get(&version) {
        None => version.to_string(),
        Some(users) if users.is_empty() => format!("{version}  on {THIS_COMPUTER}"),
        Some(users) => format!(
            "{version}  on {THIS_COMPUTER}, used by {}",
            users.join(", ")
        ),
    }))
}

/// The newest the tool's installer brings, where it is published.
fn newest(tool: Tool, published: &Published) -> Result<Option<Version>> {
    match tool {
        Tool::Codeglance => published.codeglance.newest().map(Some),
        Tool::Agent(kind) => match kind.agent().getting().npm_package() {
            Some(package) => (published.npm)(package).newest().map(Some),
            None => Ok(None),
        },
    }
}

fn told(said: Result<String>) -> String {
    said.unwrap_or_else(|error| format!("cannot tell: {error}"))
}

/// Every program, in the order envai lists them.
pub fn every() -> Result<Vec<Program>> {
    super::program::NAMES
        .iter()
        .map(|name| name.parse())
        .collect()
}
