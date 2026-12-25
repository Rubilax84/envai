use std::ffi::{OsStr, OsString};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::base;
use super::claude::{CONFIG_DIR_VAR, TEMP_DIR_VAR};
use super::config::NestConfig;
use super::confine;
use super::fsutil::{own_dir, private_dir, write_atomic};
use super::github::{COUNT_VAR, Login};
use super::install::{Installed, Integrity, Stamp, verify};
use super::isolation;
use super::nest::Nest;
use super::paths::Paths;
use super::recall::earlier;
use super::registry::Record;
use super::sandbox;
use super::servers;

/// Everything checked and ready to run.
pub struct Launch {
    pub command: Command,
    pub shadowed: Vec<String>,
    /// MCP servers that were named and are not there.
    pub missing: Vec<String>,
    /// What opens the sandbox of commands held alone, in words.
    pub opened: Vec<String>,
    /// Set when the binary was restored from a backup and its stamp has to
    /// be remembered anew.
    pub moved: Option<Stamp>,
}

/// How long a settings file no Claude was started with is kept.
pub const UNUSED: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const SETTINGS_ENDING: &str = "json";
/// Where Claude, and its sandbox, look for programs.
const PATH: &str = "PATH";
/// Commands that would replace the official Claude outside the folder.
const OWN_UPDATES: [&str; 3] = ["update", "upgrade", "install"];
/// With these, a word after them is a prompt, not a command.
const PRINT: [&str; 2] = ["-p", "--print"];

pub fn prepare(
    nest: &Nest,
    record: &Record,
    paths: &Paths,
    cwd: &Path,
    args: &[OsString],
    outer_env: impl IntoIterator<Item = (OsString, OsString)>,
) -> Result<Launch> {
    if !cwd.starts_with(nest.root()) {
        bail!(
            "this Claude works only in {}. You are in {}",
            nest.root().display(),
            cwd.display()
        )
    }
    if let Some(first) = own_update(args) {
        bail!(
            "claude {} would change the Claude outside this folder. Run envai update",
            first.display()
        )
    }
    let installed = installed(record)?;
    nest.refuse_if_tracked()?;
    let moved = match verify(nest, installed)? {
        Integrity::Untouched => None,
        Integrity::Moved(stamp) => Some(stamp),
    };
    let config = record.config.in_folder(cwd);
    let outer: Vec<(OsString, OsString)> = outer_env.into_iter().collect();
    if config.holds_commands() {
        sandbox::refuse_if_missing(paths.places.os, claudes_path(&outer, &config))?;
    }
    let shadowed = sync_base(nest, &config, paths)?;
    let all: Vec<OsString> = config
        .args
        .iter()
        .map(OsString::from)
        .chain(args.iter().cloned())
        .collect();
    let (rest, own_settings) = take_settings(&all)?;
    let taken = servers::take(nest, &config, paths, cwd, &rest)?;
    let settings = settings(nest, &config, paths, cwd, own_settings, taken.allowed)?;
    let settings = write_settings(nest, &settings)?;

    let mut command = Command::new(nest.binary());
    command.arg("--settings").arg(settings);
    if let Some(sources) = isolation::sources(cwd, paths) {
        command.arg("--setting-sources").arg(sources);
    }
    let opened = match config.sandbox_commands && !config.confine {
        true => confine::opened(nest, &config, cwd, args),
        false => Vec::new(),
    };
    forget_unused(&nest.settings_dir());
    command.args(taken.args);
    command.args(rest);
    command.current_dir(cwd);
    apply_env(&mut command, nest, &config, outer);
    command.env_remove(earlier::VAR);
    if config.confine {
        let copies = config
            .gives_earlier()
            .then(|| earlier::place(paths, nest.root(), &nest.profile()));
        command.env(earlier::VAR, copies.unwrap_or_default());
        let place = confine::passing(nest);
        own_dir(&place, fs::metadata(&paths.home)?.uid())?;
        command.env(TEMP_DIR_VAR, place);
    }
    Ok(Launch {
        command,
        shadowed,
        missing: taken.missing,
        opened,
        moved,
    })
}

fn installed(record: &Record) -> Result<&Installed> {
    record
        .installed
        .as_ref()
        .context("Claude was not installed into this folder to the end. Run envai update")
}

fn sync_base(nest: &Nest, config: &NestConfig, paths: &Paths) -> Result<Vec<String>> {
    let Some(base) = &config.base else {
        return Ok(Vec::new());
    };
    let memory = isolation::memory_of(base, nest, config, paths)?;
    Ok(base::sync(nest, base, memory)?.shadowed)
}

/// The base's settings, then the caller's own `--settings`, then the
/// isolation, which nothing overrides.
fn settings(
    nest: &Nest,
    config: &NestConfig,
    paths: &Paths,
    cwd: &Path,
    own: Option<OsString>,
    allowed: Option<Value>,
) -> Result<Value> {
    let mut settings = match &config.base {
        Some(base) => base::settings(base)?,
        None => Value::Object(Default::default()),
    };
    if let Some(own) = own {
        isolation::merge(&mut settings, read_own_settings(&own, cwd)?);
    }
    if config.confine {
        confine::tighten(&mut settings, config);
        confine::keep_notes(&mut settings, nest, config);
    } else if config.sandbox_commands {
        confine::tighten_sandbox(&mut settings, config);
    }
    isolation::merge(&mut settings, isolation::settings(nest, config, paths));
    if config.gives_earlier() {
        isolation::merge(&mut settings, earlier::hook(&this_envai()?)?);
    }
    // In place of what the base and the person's own settings list.
    if let Some(allowed) = allowed {
        settings[servers::allowed::KEY] = allowed;
    }
    Ok(settings)
}

fn write_settings(nest: &Nest, settings: &Value) -> Result<PathBuf> {
    let bytes = serde_json::to_vec_pretty(settings)?;
    private_dir(&nest.settings_dir())?;
    let file = nest
        .settings_dir()
        .join(format!("{}.json", short_hash(&bytes)));
    if fs::read(&file).is_ok_and(|current| current == bytes) {
        // Its time is when it was last used, so it is not forgotten.
        let _ = fs::File::options()
            .write(true)
            .open(&file)
            .and_then(|used| used.set_modified(SystemTime::now()));
        return Ok(file);
    }
    write_atomic(&file, &bytes)?;
    Ok(file)
}

fn this_envai() -> Result<String> {
    let program = std::env::current_exe().and_then(std::path::absolute);
    let program = program.context("cannot tell where this envai is")?;
    Ok(program.to_string_lossy().into_owned())
}

/// Each change of the settings writes a file of its own, and the servers of
/// each folder keep their tokens in another: what no Claude was started
/// with for `UNUSED` goes.
fn forget_unused(dir: &Path) {
    let Some(cutoff) = SystemTime::now().checked_sub(UNUSED) else {
        return;
    };
    let Ok(files) = fs::read_dir(dir) else {
        return;
    };
    for file in files.flatten() {
        let path = file.path();
        let settings = path
            .extension()
            .is_some_and(|ending| ending == SETTINGS_ENDING);
        let unused = file
            .metadata()
            .is_ok_and(|meta| meta.is_file() && meta.modified().is_ok_and(|at| at < cutoff));
        if settings && unused {
            let _ = fs::remove_file(path);
        }
    }
}

fn read_own_settings(own: &OsStr, cwd: &Path) -> Result<Value> {
    let text = own.to_string_lossy();
    let value: Value = if text.trim_start().starts_with('{') {
        serde_json::from_str(&text).context("--settings is not valid JSON")?
    } else {
        let file = cwd.join(own);
        let bytes = fs::read(&file).with_context(|| format!("cannot read {}", file.display()))?;
        serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not valid JSON", file.display()))?
    };
    if !value.is_object() {
        bail!("--settings is not a JSON object")
    }
    Ok(value)
}

/// Pulls `--settings` out of the arguments, the profile's and the caller's:
/// Claude takes the last one given, and it would replace the isolation.
fn take_settings(args: &[OsString]) -> Result<(Vec<OsString>, Option<OsString>)> {
    let mut rest = Vec::with_capacity(args.len());
    let mut found = None;
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        if arg == "--" {
            rest.push(arg.clone());
            rest.extend(iter.cloned());
            break;
        }
        if arg == "--settings" {
            found = Some(
                iter.next()
                    .context("--settings needs a file or JSON")?
                    .clone(),
            );
        } else if let Some(value) = arg.to_str().and_then(|arg| arg.strip_prefix("--settings=")) {
            found = Some(value.into());
        } else {
            rest.push(arg.clone());
        }
    }
    Ok((rest, found))
}

/// A key or a token in the shell outranks the folder's login, so nothing of
/// the outer Claude gets in unless the folder asks for it by name. A profile
/// with a GitHub login of its own takes no other from the shell.
fn apply_env(
    command: &mut Command,
    nest: &Nest,
    config: &NestConfig,
    outer: impl IntoIterator<Item = (OsString, OsString)>,
) {
    command.env_clear();
    let login = Login::of(nest);
    let outer: Vec<_> = outer
        .into_iter()
        .filter(|(name, _)| passes(name, &config.env_keep))
        .filter(|(name, _)| login.is_none() || !Login::hides(&name.to_string_lossy()))
        .collect();
    let shell_count = outer
        .iter()
        .find(|(name, _)| name == COUNT_VAR)
        .map(|(_, count)| count.to_string_lossy().into_owned());
    command.envs(outer.iter().map(|(name, value)| (name, value)));
    command.envs(&config.env);
    if let Some(login) = &login {
        command.envs(login.env(shell_count.as_deref()));
    }
    command.env(CONFIG_DIR_VAR, nest.profile());
    command.env("DISABLE_UPDATES", "1");
}

/// The `PATH` Claude gets: the folder's own where it names one, as
/// `apply_env` sets it after the terminal's.
fn claudes_path(outer: &[(OsString, OsString)], config: &NestConfig) -> Option<OsString> {
    let own = config.env.get(PATH).map(OsString::from);
    let terminals = outer.iter().find(|(name, _)| name == PATH);
    own.or_else(|| terminals.map(|(_, path)| path.clone()))
}

/// Where the IDE around the terminal listens: a number, the word that goes
/// with it is in a file.
const IDE_PORT: &str = "CLAUDE_CODE_SSE_PORT";

pub fn passes(name: &OsStr, keep: &[String]) -> bool {
    let name = name.to_string_lossy();
    let of_claude =
        name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE_") || name == "CLAUDECODE";
    !of_claude || name == IDE_PORT || keep.iter().any(|kept| *kept == name)
}

pub(super) fn short_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(&Sha256::digest(bytes)[..8])
}

/// The command typed after the options: `claude --verbose update` updates
/// as `claude update` does. An option's value is not told from a command,
/// so `claude --model opus update` goes through.
fn own_update(args: &[OsString]) -> Option<&OsString> {
    if args
        .iter()
        .any(|arg| PRINT.iter().any(|print| arg == print))
    {
        return None;
    }
    args.iter()
        .find(|arg| !arg.as_encoded_bytes().starts_with(b"-"))
        .filter(|arg| OWN_UPDATES.iter().any(|own| *arg == own))
}
