//! How a program is taken off this Mac: by whatever put it there, read from
//! where its file really lies. Homebrew keeps its formulae in its cellar and
//! its casks in its caskroom, npm
//! in a global `node_modules`, cargo in `~/.cargo/bin`; a program a script
//! put in place alone goes to the Trash, where it can be found again.

use std::ffi::OsString;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

use super::fsutil::to_trash;
use super::programs;

/// The folder Homebrew keeps what it installed in, under its prefix.
const CELLAR: &str = "Cellar";
/// Where Homebrew keeps the casks it installed, ready programs as they ship.
const CASKROOM: &str = "Caskroom";
const NODE_MODULES: &str = "node_modules";
/// An uninstall otherwise takes away libraries other formulae use.
const KEEP_LIBRARIES: Option<(&str, &str)> = Some(("HOMEBREW_NO_AUTOREMOVE", "1"));
/// Where cargo puts the programs it builds, under the home folder.
pub const CARGO_BIN: &str = ".cargo/bin";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removal {
    Homebrew { formula: String },
    HomebrewCask { cask: String },
    Npm { package: String },
    Cargo { name: String },
    Trash(PathBuf),
}

impl Removal {
    /// How `program` goes, `program` as it was found (a link, maybe).
    pub fn of(program: &Path, home: &Path) -> Self {
        let real = real(program);
        if let Some(formula) = cellar_formula(&real) {
            return Self::Homebrew { formula };
        }
        if let Some(cask) = after(&real, CASKROOM, 1) {
            return Self::HomebrewCask { cask };
        }
        if let Some(package) = npm_package(&real) {
            return Self::Npm { package };
        }
        let name = program
            .file_name()
            .map(|name| name.to_string_lossy().into_owned());
        match (program.parent() == Some(&home.join(CARGO_BIN)), name) {
            (true, Some(name)) => Self::Cargo { name },
            _ => Self::Trash(program.to_owned()),
        }
    }

    /// The command as a person would type it.
    pub fn line(&self) -> String {
        match self {
            Self::Homebrew { formula } => format!("brew uninstall {formula}"),
            Self::HomebrewCask { cask } => format!("brew uninstall --cask {cask}"),
            Self::Npm { package } => format!("npm uninstall -g {package}"),
            Self::Cargo { name } => format!("cargo uninstall {name}"),
            Self::Trash(program) => format!("move {} to the Trash", program.display()),
        }
    }

    /// Takes it away, the tool showing what it does at the terminal. A name
    /// read from a path that would read as an option is refused.
    pub fn run(&self, path: Option<OsString>, home: &Path) -> Result<()> {
        let (tool, args, env): (&str, Vec<&str>, Option<(&str, &str)>) = match self {
            Self::Trash(program) => {
                let name = program.file_name().unwrap_or_default().to_string_lossy();
                to_trash(program, &name, home)?;
                return Ok(());
            }
            Self::Homebrew { formula } => ("brew", vec!["uninstall", formula], KEEP_LIBRARIES),
            Self::HomebrewCask { cask } => {
                ("brew", vec!["uninstall", "--cask", cask], KEEP_LIBRARIES)
            }
            Self::Npm { package } => ("npm", vec!["uninstall", "-g", package], None),
            Self::Cargo { name } => ("cargo", vec!["uninstall", name], None),
        };
        if args.last().is_some_and(|name| name.starts_with('-')) {
            bail!("{} does not read as a program's name", args[args.len() - 1])
        }
        let found = programs::find(tool, path, &[home.join(CARGO_BIN)])
            .with_context(|| format!("{tool} is not here, so it cannot run: {}", self.line()))?;
        let mut command = Command::new(found);
        command.args(&args);
        if let Some((name, value)) = env {
            command.env(name, value);
        }
        let ran = command
            .status()
            .with_context(|| format!("cannot start {tool}"))?;
        if !ran.success() {
            bail!("{} did not finish", self.line())
        }
        Ok(())
    }
}

/// Whether Homebrew put `program` here: its file lies in Homebrew's cellar.
pub fn by_homebrew(program: &Path) -> bool {
    cellar_formula(&real(program)).is_some()
}

/// `program` under its real name: Homebrew's and npm's are links.
fn real(program: &Path) -> PathBuf {
    fs::canonicalize(program).unwrap_or_else(|_| program.to_owned())
}

/// The formula a program in Homebrew's cellar belongs to:
/// `<prefix>/Cellar/<formula>/<version>/...`.
fn cellar_formula(real: &Path) -> Option<String> {
    after(real, CELLAR, 1)
}

/// The package a program in a global `node_modules` belongs to, a scoped one
/// (`@scope/name`) whole.
fn npm_package(real: &Path) -> Option<String> {
    let first = after(real, NODE_MODULES, 1)?;
    match first.starts_with('@') {
        true => after(real, NODE_MODULES, 2),
        false => Some(first),
    }
}

/// The `count` names that follow the last `marker` in `path`, joined by `/`.
fn after(path: &Path, marker: &str, count: usize) -> Option<String> {
    let parts: Vec<String> = path
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    let at = parts.iter().rposition(|part| part == marker)?;
    let names = parts.get(at + 1..at + 1 + count)?;
    // The last name is the file itself, not what it belongs to.
    (at + count < parts.len() - 1).then(|| names.join("/"))
}
