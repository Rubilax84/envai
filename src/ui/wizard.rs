use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::core::base::BaseContents;
use crate::core::config::{NestConfig, existing_dir};
use crate::core::fsutil::tilde;
use crate::core::profile::Profile;
use crate::core::release::Channel;

use super::{listing, theme};

/// Asks for what the command line did not say.
pub fn ask(root: &Path, config: &mut NestConfig, asked: &Asked, home: &Path) -> Result<()> {
    cliclack::log::info(format!("Folder {}", theme::accent(tilde(root, home))))?;
    if !asked.base {
        config.base = base(config, home)?;
    }
    if !asked.channel {
        config.channel = channel(&config.channel)?;
    }
    if !asked.confine {
        config.confine = cliclack::confirm("Keep Claude's file access inside this folder?")
            .initial_value(config.confine)
            .interact()?;
    }
    Ok(())
}

/// Which profile a folder should use, with what tells them apart.
pub fn profile(profiles: &[Profile], root: &Path, home: &Path) -> Result<String> {
    let question = format!("Which profile in {}?", tilde(root, home));
    let mut select = cliclack::select(question);
    let names = listing::name_width(profiles);
    for (index, profile) in profiles.iter().enumerate() {
        select = select.item(
            profile.name.clone(),
            listing::choice(index, profile, names),
            "",
        );
    }
    Ok(select.interact()?)
}

/// Where to start a profile that knows several folders. None is a change of
/// mind.
pub fn place(choices: &[PathBuf], home: &Path) -> Result<Option<PathBuf>> {
    if let [only] = choices {
        return Ok(Some(only.clone()));
    }
    let mut select = cliclack::select("Start Claude in");
    for folder in choices {
        let hint = match folder == home {
            true => "Claude asks to trust the home folder every time",
            false => "",
        };
        select = select.item(folder.clone(), tilde(folder, home), hint);
    }
    match select.interact() {
        Ok(folder) => Ok(Some(folder)),
        Err(error) if error.kind() == ErrorKind::Interrupted => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// What the command line already answered.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asked {
    pub base: bool,
    pub channel: bool,
    pub confine: bool,
}

fn base(config: &NestConfig, home: &Path) -> Result<Option<PathBuf>> {
    let owned_home = home.to_path_buf();
    let current = config.base.as_ref().map(|path| tilde(path, home));
    let question = match &current {
        Some(current) => format!("Base folder (Enter keeps {current}, none drops it)"),
        None => "Base folder with skills and rules (Enter for none)".into(),
    };
    let raw: String = cliclack::input(question)
        .placeholder(current.as_deref().unwrap_or("~/claude-base"))
        .required(false)
        .validate(move |raw: &String| match answer(raw, None) {
            None => Ok(()),
            Some(path) => existing_dir(&path, &owned_home)
                .map(drop)
                .map_err(|error| error.to_string()),
        })
        .interact()?;
    let Some(raw) = answer(&raw, current.as_deref()) else {
        return Ok(None);
    };
    let base = existing_dir(&raw, home)?;
    let contents = BaseContents::read(&base);
    match contents.is_empty() {
        true => cliclack::log::warning(
            "The base is empty for now. What you add is picked up on the next start.",
        )?,
        false => cliclack::log::success(contents.summary())?,
    }
    Ok(Some(base))
}

/// Nothing typed keeps what there was; `none` drops it.
pub fn answer(raw: &str, current: Option<&str>) -> Option<String> {
    match raw.trim() {
        "" => current.map(str::to_owned),
        "none" => None,
        path => Some(path.to_owned()),
    }
}

fn channel(current: &Channel) -> Result<Channel> {
    if let Channel::Pinned(_) = current {
        return Ok(current.clone());
    }
    Ok(cliclack::select("Claude version")
        .item(
            Channel::Usual,
            "Usual",
            "the one your usual Claude is, recommended",
        )
        .item(Channel::Stable, "Stable", "about a week old")
        .item(Channel::Latest, "Latest", "the newest release")
        .initial_value(current.clone())
        .interact()?)
}
