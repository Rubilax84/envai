//! codeglance, a separate program envai offers its agents: a map of the code,
//! so an agent reads the lines it needs instead of whole files, and a board
//! the agents working in one folder share. envai finds it, tells a profile's
//! agent to start it as an MCP server, and for Claude adds its hook too.

pub mod approval;
pub mod checkup;
pub mod codex_trust;
pub mod crates;
pub mod hooks;
mod installed;
pub mod instructions;
pub mod week;

pub use installed::{CARGO, copies, getting, install, program, upgrading};

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{Context, Result, bail};

use crate::core::bounded;
use crate::core::newest::{Known, version_said};
use crate::core::paths::Paths;
use crate::core::release::Version;
use crate::core::skill;
use crate::core::text::printable_lines;

/// The program, and the name its MCP server is listed under.
pub const NAME: &str = "codeglance";
/// What it is, said where it is offered.
pub const WHAT: &str = "codeglance gives your agents a map of the code, so they read the \
lines they need instead of whole files, and a board the agents working in one folder share: \
who is there, which files each is changing, and notes for each other.";
/// The name envai reads the board under.
pub const READER: &str = "envai";
/// A board that takes longer is not waited for: the panel and a handoff
/// go on without it.
const BOARD_WAIT: Duration = Duration::from_secs(5);
/// Far more than a day of notes.
const BOARD_BYTES: usize = 256 * 1024;
/// A program that takes longer to print its skill is not waited for.
const SKILL_WAIT: Duration = Duration::from_secs(5);
/// Where codeglance is told which search model to use instead of its own.
pub const MODEL_VAR: &str = "CODEGLANCE_MODEL";
/// Where it looks for its search model when told nothing, under the home.
const MODELS: &str = ".cache/codeglance/coreml";
/// What a search model is kept as.
const MODEL_KIND: &str = "mlpackage";

/// The version the program says it is, if it answers as codeglance does.
pub fn version(program: &Path) -> Option<Version> {
    version_said(program, NAME).ok().flatten()
}

/// What was found out about the newest codeglance, beside envai's own.
pub fn known(paths: &Paths) -> Known {
    Known::at(paths.cache_dir.join("codeglance-newest"))
}

/// Its search model, or where it looked for one: the one `named` (what
/// [`MODEL_VAR`] says), else one in its own folder under `home`.
pub fn model(named: Option<OsString>, home: &Path) -> Result<PathBuf, PathBuf> {
    if let Some(named) = named.filter(|named| !named.is_empty()) {
        let named = PathBuf::from(named);
        return if named.exists() {
            Ok(named)
        } else {
            Err(named)
        };
    }
    let dir = home.join(MODELS);
    let entries = fs::read_dir(&dir).into_iter().flatten().flatten();
    let found = entries
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|kind| kind == MODEL_KIND));
    found.ok_or(dir)
}

/// What starts its MCP server.
pub fn serve(program: &Path) -> Vec<String> {
    vec![program.to_string_lossy().into_owned(), "serve".into()]
}

/// The board of the repository at `dir`, as `program` shows it to envai.
pub fn board(program: &Path, dir: &Path) -> Result<String> {
    let mut asking = Command::new(program);
    asking.args(["board", "--as", READER]).current_dir(dir);
    let said = bounded::output(&mut asking, BOARD_WAIT, BOARD_BYTES)
        .context("cannot ask codeglance for the board")?;
    if !said.status.success() {
        bail!("{}", board_refusal(&String::from_utf8_lossy(&said.stderr)))
    }
    Ok(board_text(&String::from_utf8_lossy(&said.stdout)))
}

/// The skill the program gives agents (`codeglance skill`), if it gives
/// one: an older program has no such command, one that is slow or prints
/// what is no skill gives none. The text is only ever written to a file.
pub fn skill(program: &Path) -> Option<String> {
    let mut asking = Command::new(program);
    asking.arg("skill");
    let said = bounded::output(&mut asking, SKILL_WAIT, skill::MOST_BYTES + 1).ok()?;
    said.status
        .success()
        .then(|| skill::checked(NAME, &said.stdout))
        .flatten()
}

/// Why the program shows no board, for a panel: without the quotes it gives
/// a terminal, and a quoted path, the folder the panel's title already
/// names, said as "this folder".
pub fn board_refusal(said: &str) -> String {
    let why = said.trim().trim_start_matches("codeglance: ");
    let parts: Vec<&str> = why.split('`').collect();
    if parts.len().is_multiple_of(2) {
        return printable_lines(why);
    }
    let plain: String = parts
        .iter()
        .enumerate()
        .map(
            |(at, part)| match at % 2 == 1 && part.starts_with(['/', '~']) {
                true => "this folder",
                false => part,
            },
        )
        .collect();
    printable_lines(&plain)
}

/// The board as the program shows it, without the line naming the reader.
/// Other agents wrote it: no code in it reaches the terminal.
pub fn board_text(said: &str) -> String {
    let you = format!("You are {READER} on this board.");
    let lines: Vec<&str> = said.lines().filter(|line| *line != you).collect();
    printable_lines(&lines.join("\n"))
}
