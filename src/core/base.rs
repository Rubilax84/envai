use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde_json::Value;

use super::nest::Nest;
use super::plain_file;
use super::text::printable;

/// The parts of a base a profile can take. Everything else in the folder,
/// a login included, is left alone: a whole `~/.claude` can be a base.
const KINDS: [&str; 5] = ["skills", "agents", "commands", "rules", "output-styles"];
const RULES: &str = "rules";
const REQUIREMENTS: &str = "CLAUDE.md";
pub const SETTINGS: &str = "settings.json";
/// The base's CLAUDE.md arrives as a rule, so the profile's own CLAUDE.md
/// stays free and `/memory` cannot edit the base by accident.
const REQUIREMENTS_LINK: &str = "envai-base.md";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BaseContents {
    pub skills: usize,
    pub agents: usize,
    pub commands: usize,
    pub rules: usize,
    pub requirements: bool,
    pub settings: bool,
}

impl BaseContents {
    pub fn read(base: &Path) -> Self {
        Self {
            skills: entries(&base.join("skills")).len(),
            agents: entries(&base.join("agents")).len(),
            commands: entries(&base.join("commands")).len(),
            rules: entries(&base.join(RULES)).len(),
            requirements: base.join(REQUIREMENTS).is_file(),
            settings: base.join(SETTINGS).is_file(),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn summary(&self) -> String {
        let count = |n: usize, one: &str| match n {
            0 => None,
            1 => Some(format!("1 {one}")),
            n => Some(format!("{n} {one}s")),
        };
        let parts: Vec<String> = [
            count(self.skills, "skill"),
            count(self.agents, "agent"),
            count(self.commands, "command"),
            count(self.rules, "rule"),
            self.requirements.then(|| REQUIREMENTS.into()),
            self.settings.then(|| SETTINGS.into()),
        ]
        .into_iter()
        .flatten()
        .collect();
        if parts.is_empty() {
            "nothing to share".into()
        } else {
            parts.join(", ")
        }
    }
}

/// How much of the base goes in by links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Memory {
    Link,
    /// Claude reads this base's CLAUDE.md and rules by itself, as a parent
    /// folder's: linking them would say everything twice.
    AlreadyRead,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Synced {
    /// Names the folder's own profile already has. They win over the base.
    pub shadowed: Vec<String>,
}

/// Makes the profile's links match the base. Run on every launch, so a skill
/// added to the base is there the next time Claude starts.
pub fn sync(nest: &Nest, base: &Path, memory: Memory) -> Result<Synced> {
    check(base)?;
    let wanted = wanted_links(nest, base, memory);
    remove_links(nest, base, |link, target| {
        !wanted.iter().any(|(l, t)| l == link && t == target)
    })?;
    let mut synced = Synced::default();
    for (link, target) in wanted {
        if !place(&link, &target)? {
            let name = link.strip_prefix(nest.profile()).unwrap_or(&link);
            synced.shadowed.push(printable(&name.display().to_string()));
        }
    }
    Ok(synced)
}

/// Takes every link into `base` out of the profile.
pub fn unlink(nest: &Nest, base: &Path) -> Result<()> {
    remove_links(nest, base, |_, _| true)
}

pub fn settings(base: &Path) -> Result<Value> {
    let file = base.join(SETTINGS);
    match plain_file::bytes(&file) {
        Ok(bytes) => {
            let value: Value = serde_json::from_slice(&bytes)
                .with_context(|| format!("{} is not valid JSON", file.display()))?;
            if !value.is_object() {
                bail!("{} is not a JSON object", file.display())
            }
            Ok(value)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(Value::Object(Default::default()))
        }
        Err(error) => Err(error).with_context(|| format!("cannot read {}", file.display())),
    }
}

/// A launch without its requirements would look like a launch with them, so
/// a missing base stops it.
pub fn check(base: &Path) -> Result<()> {
    if base.is_dir() {
        return Ok(());
    }
    bail!(
        "the base {} is gone. Point to another with envai config base <folder>, \
         or drop it with envai config base none",
        base.display()
    )
}

fn wanted_links(nest: &Nest, base: &Path, memory: Memory) -> Vec<(PathBuf, PathBuf)> {
    let profile = nest.profile();
    let mut wanted = Vec::new();
    for kind in KINDS {
        if kind == RULES && memory == Memory::AlreadyRead {
            continue;
        }
        for name in entries(&base.join(kind)) {
            wanted.push((profile.join(kind).join(&name), base.join(kind).join(&name)));
        }
    }
    let requirements = base.join(REQUIREMENTS);
    if memory == Memory::Link && requirements.is_file() {
        wanted.push((profile.join(RULES).join(REQUIREMENTS_LINK), requirements));
    }
    wanted
}

fn place(link: &Path, target: &Path) -> Result<bool> {
    match fs::read_link(link) {
        Ok(current) if current == target => return Ok(true),
        _ if fs::symlink_metadata(link).is_ok() => return Ok(false),
        _ => {}
    }
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    match symlink(target, link) {
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => {
            Err(error).with_context(|| format!("cannot link {}", link.display()))
        }
        _ => Ok(true),
    }
}

fn remove_links(nest: &Nest, base: &Path, gone: impl Fn(&Path, &Path) -> bool) -> Result<()> {
    for kind in KINDS {
        let Ok(dir) = fs::read_dir(nest.profile().join(kind)) else {
            continue;
        };
        for entry in dir.flatten() {
            let link = entry.path();
            let Ok(target) = fs::read_link(&link) else {
                continue;
            };
            if target.starts_with(base) && gone(&link, &target) {
                fs::remove_file(&link)
                    .with_context(|| format!("cannot unlink {}", link.display()))?;
            }
        }
    }
    Ok(())
}

fn entries(dir: &Path) -> Vec<String> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();
    names
}
