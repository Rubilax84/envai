//! codeglance, a separate program envai offers its agents: a map of the code,
//! so an agent reads the lines it needs instead of whole files, and a board
//! the agents working in one folder share. envai finds it, tells a profile's
//! agent to start it as an MCP server, and for Claude adds its hook too.

pub mod hooks;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

use crate::core::programs::{self, Getting};
use crate::core::text::printable_lines;

/// The program, and the name its MCP server is listed under.
pub const NAME: &str = "codeglance";
/// What it is, said where it is offered.
pub const WHAT: &str = "codeglance gives your agents a map of the code, so they read the \
lines they need instead of whole files, and a board the agents working in one folder share: \
who is there, which files each is changing, and notes for each other.";
/// How it is installed: from crates.io, built here.
pub const GETTING: Getting = Getting {
    command: &["cargo", "install", "--locked", NAME],
    installer_from: "https://rustup.rs",
};
/// Where cargo puts what it installs when nothing else is said.
const CARGO_BIN: &str = ".cargo/bin";
/// The name envai reads the board under.
pub const READER: &str = "envai";

/// The program on `path` (the `PATH` variable), or where cargo installs it.
pub fn program(path: Option<OsString>, home: &Path) -> Option<PathBuf> {
    programs::find(NAME, path, &[home.join(CARGO_BIN)])
}

/// What starts its MCP server.
pub fn serve(program: &Path) -> Vec<String> {
    vec![program.to_string_lossy().into_owned(), "serve".into()]
}

/// Installs it with cargo, found where it installs too.
pub fn install(path: Option<OsString>, home: &Path) -> Result<()> {
    GETTING.run(path, &[home.join(CARGO_BIN)])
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
        let why = String::from_utf8_lossy(&said.stderr);
        bail!("{}", why.trim().trim_start_matches("codeglance: "))
    }
    Ok(board_text(&String::from_utf8_lossy(&said.stdout)))
}

/// The board as the program shows it, without the line naming the reader.
/// Other agents wrote it: no code in it reaches the terminal.
pub fn board_text(said: &str) -> String {
    let you = format!("You are {READER} on this board.");
    let lines: Vec<&str> = said.lines().filter(|line| *line != you).collect();
    printable_lines(&lines.join("\n"))
}
