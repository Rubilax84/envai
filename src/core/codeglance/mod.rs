//! codeglance, a separate program envai offers its agents: a map of the code,
//! so an agent reads the lines it needs instead of whole files, and a board
//! the agents working in one folder share. envai finds it, tells a profile's
//! agent to start it as an MCP server, and for Claude adds its hook too.

pub mod checkup;
pub mod crates;
pub mod hooks;
pub mod week;

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::core::newest::{Known, version_said};
use crate::core::paths::Paths;
use crate::core::programs::{self, Getting};
use crate::core::release::Version;
use crate::core::text::printable_lines;

/// The program, and the name its MCP server is listed under.
pub const NAME: &str = "codeglance";
/// What it is, said where it is offered.
pub const WHAT: &str = "codeglance gives your agents a map of the code, so they read the \
lines they need instead of whole files, and a board the agents working in one folder share: \
who is there, which files each is changing, and notes for each other.";
/// Its formula in envai's Homebrew tap: a ready binary for the Mac.
const FORMULA: &str = "rubilax84/tap/codeglance";
/// How it is installed where Homebrew is: the ready binary, in seconds.
const HOMEBREW: Getting = Getting {
    command: &["brew", "install", FORMULA],
    piped_to: None,
    installer_from: "https://brew.sh",
    lands_in: None,
};
/// How Homebrew brings the one it installed up to date.
const HOMEBREW_UPGRADE: Getting = Getting {
    command: &["brew", "upgrade", FORMULA],
    ..HOMEBREW
};
/// How it is installed elsewhere: from crates.io, built here.
pub const CARGO: Getting = Getting {
    command: &["cargo", "install", "--locked", NAME],
    piped_to: None,
    installer_from: "https://rustup.rs",
    lands_in: Some(".cargo/bin"),
};
/// The folder Homebrew keeps what it installed in, under its prefix.
const CELLAR: &str = "Cellar";
/// The name envai reads the board under.
pub const READER: &str = "envai";
/// Where codeglance is told which search model to use instead of its own.
pub const MODEL_VAR: &str = "CODEGLANCE_MODEL";
/// Where it looks for its search model when told nothing, under the home.
const MODELS: &str = ".cache/codeglance/coreml";
/// What a search model is kept as.
const MODEL_KIND: &str = "mlpackage";

/// The program on `path` (the `PATH` variable), or where cargo installs it.
pub fn program(path: Option<OsString>, home: &Path) -> Option<PathBuf> {
    programs::find(NAME, path, &CARGO.also(home))
}

/// How it is installed here: with Homebrew where `brew` is on `path`, which
/// needs no Rust; else built by cargo.
pub fn getting(path: Option<OsString>) -> Getting {
    match programs::find("brew", path, &[]) {
        Some(_) => HOMEBREW,
        None => CARGO,
    }
}

/// How the newest takes the place of `program`: the way that one was
/// installed; with none, the way [`getting`] installs it.
pub fn upgrading(program: Option<&Path>, path: Option<OsString>) -> Getting {
    program.map_or_else(|| getting(path), as_installed)
}

/// Homebrew's is a link into its cellar, and `brew install` leaves an
/// installed one as it is; anything else cargo builds again.
fn as_installed(program: &Path) -> Getting {
    let real = fs::canonicalize(program).unwrap_or_default();
    match real.components().any(|part| part.as_os_str() == CELLAR) {
        true => HOMEBREW_UPGRADE,
        false => CARGO,
    }
}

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

/// Installs it the way [`getting`] says, at the terminal.
pub fn install(path: Option<OsString>, home: &Path) -> Result<()> {
    getting(path.clone()).run(path, home)
}

/// The board of the repository at `dir`, as `program` shows it to envai.
pub fn board(program: &Path, dir: &Path) -> Result<String> {
    let said = Command::new(program)
        .args(["board", "--as", READER])
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .context("cannot ask codeglance for the board")?;
    if !said.status.success() {
        bail!("{}", board_refusal(&String::from_utf8_lossy(&said.stderr)))
    }
    Ok(board_text(&String::from_utf8_lossy(&said.stdout)))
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
