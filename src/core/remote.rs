//! What is published of each program envai installs, beside what this Mac
//! has: one line each, a line that cannot be told saying why.

use std::collections::BTreeMap;
use std::thread;

use anyhow::Result;

use super::newest::Newest;
use super::os::THIS_COMPUTER;
use super::program::{CLAUDE, Program, Tool};
use super::release::{Line, ReleaseSource, Version};

/// Where each program's newest is asked.
pub struct Published<'a> {
    pub claude: &'a dyn ReleaseSource,
    /// The npm registry, for a package.
    pub npm: &'a (dyn Fn(&'static str) -> Box<dyn Newest> + Sync),
    pub codeglance: &'a (dyn Newest + Sync),
}

/// What this Mac has.
pub struct Here<'a> {
    /// Every Claude on it, with the profiles that use each.
    pub claudes: &'a BTreeMap<Version, Vec<String>>,
    pub installed: &'a (dyn Fn(Tool) -> bool + Sync),
}

/// The lines for `programs`, the names aligned. Each tool's registry is
/// asked on a thread of its own while Claude's lines are asked here: the
/// wait is the slowest answer, not all of them added up.
pub fn listing(programs: &[Program], published: &Published, here: &Here) -> String {
    let tools = Tools {
        npm: published.npm,
        codeglance: published.codeglance,
        installed: here.installed,
    };
    let rows: Vec<(String, String)> = thread::scope(|scope| {
        let tools = &tools;
        let asked: Vec<_> = programs
            .iter()
            .map(|program| match program {
                Program::Tool(tool) => Err(scope.spawn(move || tools.rows(*tool))),
                Program::Claude(_) => Ok(program),
            })
            .collect();
        asked
            .into_iter()
            .flat_map(|asked| match asked {
                Ok(_) => claude_rows(published, here),
                Err(thread) => thread
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            })
            .collect()
    });
    let width = rows.iter().map(|(name, _)| name.len()).max().unwrap_or(0);
    let lines: Vec<String> = rows
        .iter()
        .map(|(name, said)| format!("{name:width$}  {said}").trim_end().to_owned())
        .collect();
    lines.join("\n")
}

fn claude_rows(published: &Published, here: &Here) -> Vec<(String, String)> {
    [Line::Stable, Line::Latest]
        .map(|line| {
            let said = published.claude.newest(line);
            (format!("{CLAUDE}@{}", line.path()), claude(said, here))
        })
        .into()
}

/// What a tool's line needs, and nothing of Claude's: it goes to a thread.
struct Tools<'a> {
    npm: &'a (dyn Fn(&'static str) -> Box<dyn Newest> + Sync),
    codeglance: &'a (dyn Newest + Sync),
    installed: &'a (dyn Fn(Tool) -> bool + Sync),
}

impl Tools<'_> {
    fn rows(&self, tool: Tool) -> Vec<(String, String)> {
        let said = self.newest(tool).map(|version| match version {
            Some(version) => version.to_string(),
            None => "its installer brings the newest; no versions are listed".into(),
        });
        let mark = match (self.installed)(tool) {
            true => "  installed",
            false => "",
        };
        vec![(tool.to_string(), told(said.map(|said| said + mark)))]
    }

    /// The newest the tool's installer brings, where it is published.
    fn newest(&self, tool: Tool) -> Result<Option<Version>> {
        match tool {
            Tool::Codeglance => self.codeglance.newest().map(Some),
            Tool::Agent(kind) => match kind.agent().getting().npm_package() {
                Some(package) => (self.npm)(package).newest().map(Some),
                None => Ok(None),
            },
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
