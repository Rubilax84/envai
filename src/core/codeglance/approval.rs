//! codeglance's tools approved in every agent that has it, so that none asks
//! the person before each call. How an agent is told is its own
//! (`ToolApproval`); this is what no agent differs in: which tools there are,
//! when to write and what to say.

use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, UNIX_EPOCH};

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::NAME;
use crate::core::bounded;
use crate::core::fsutil::{rewrite, write_atomic};
use crate::core::plain_file;
use crate::core::profile::Profile;

/// `codeglance agy-allow` lists the tools as rules for an agent that names them.
const LISTING: [&str; 4] = ["agy-allow", "--board", "--server", NAME];
/// A program that takes longer to list its tools is not waited for.
const LISTING_WAIT: Duration = Duration::from_secs(5);
/// A list of a few dozen short names.
const LISTING_BYTES: usize = 64 * 1024;
const MOST_TOOLS: usize = 256;

/// What is said once the tools no longer ask, and once they do again.
const APPROVED: &str = ", and its tools no longer ask";
const WITHDRAWN: &str = ", and its tools ask again";
const NO_LISTING: &str = ", but this codeglance cannot list its tools, so an agent that names \
them still asks: upgrade codeglance and run this again";

/// Where the last listing is kept, in envai's own cache folder.
const LISTED: &str = "codeglance-tools.json";

/// A listing and the program it came from.
#[derive(Serialize, Deserialize)]
struct Listed {
    program: String,
    tools: Vec<String>,
}

/// Which build of the program this is: where it stands, how big and when
/// last written. An upgrade changes at least one of them.
fn build_of(program: &Path) -> Option<String> {
    let found = fs::metadata(program).ok()?;
    let written = found.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(format!(
        "{}|{}|{}",
        program.display(),
        found.len(),
        written.as_nanos()
    ))
}

/// `tool_names`, asked of the program only when it is not the build that was
/// asked last: a start with the same codeglance runs nothing. A listing that
/// failed is not kept, so the next start asks again.
pub fn listed_tools(program: &Path, cache: &Path) -> Option<Vec<String>> {
    let build = build_of(program)?;
    let file = cache.join(LISTED);
    let kept = fs::read(&file)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Listed>(&bytes).ok());
    if let Some(kept) = kept.filter(|kept| kept.program == build) {
        let sound = !kept.tools.is_empty() && kept.tools.iter().all(|name| is_name(name));
        if sound && kept.tools.len() <= MOST_TOOLS {
            return Some(kept.tools);
        }
    }
    let tools = tool_names(program)?;
    let said = Listed {
        program: build,
        tools: tools.clone(),
    };
    // Only a saving: a cache that cannot be written is asked again.
    if let Ok(bytes) = serde_json::to_vec(&said)
        && fs::create_dir_all(cache).is_ok()
    {
        let _ = write_atomic(&file, &bytes);
    }
    Some(tools)
}

/// The names of the server's tools, as the program lists them; none where
/// it has no such command or says something else than a list of names. What
/// it prints is another program's, so a name with anything but letters,
/// digits, `_` and `-` makes the whole list not believed.
fn tool_names(program: &Path) -> Option<Vec<String>> {
    let mut asking = Command::new(program);
    asking.args(LISTING);
    let said = bounded::output(&mut asking, LISTING_WAIT, LISTING_BYTES + 1).ok()?;
    if !said.status.success() || said.stdout.len() > LISTING_BYTES {
        return None;
    }
    names_in(&said.stdout, NAME)
}

/// The tool names in `said`, a JSON list of `mcp(<server>/<tool>)` rules.
pub fn names_in(said: &[u8], server: &str) -> Option<Vec<String>> {
    let rules: Vec<String> = serde_json::from_slice(said).ok()?;
    let prefix = format!("mcp({server}/");
    let names: Option<Vec<String>> = rules
        .iter()
        .map(|rule| rule.strip_prefix(&prefix)?.strip_suffix(')'))
        .map(|name| name.filter(|name| is_name(name)).map(str::to_owned))
        .collect();
    names.filter(|names| !names.is_empty() && names.len() <= MOST_TOOLS)
}

fn is_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// The tools in the profile's file, approved (`program` lists them, where
/// the agent needs that) or taken out. Said as a clause of the sentence
/// about the profile; empty where nothing changed.
pub fn set(profile: &Profile, program: Option<&Path>, cache: &Path, on: bool) -> Result<String> {
    let agent = profile.agent.agent();
    let file = profile.home.join(agent.approval_file());
    let tools = match (on, agent.needs_tool_names()) {
        (true, true) => match program.and_then(|program| listed_tools(program, cache)) {
            Some(tools) => tools,
            None => return Ok(NO_LISTING.into()),
        },
        _ => Vec::new(),
    };
    let written = rewrite(&file, |before| match on {
        true => agent.approved(before, NAME, &tools),
        false => agent.unapproved(before, NAME),
    })?;
    Ok(match (written, on) {
        (false, _) => String::new(),
        (true, true) => APPROVED.into(),
        (true, false) => WITHDRAWN.into(),
    })
}

/// Whether the profile's file approves the tools: `tools` is asked for only
/// where the agent names them, and a program that lists none leaves it
/// unjudged, which counts as approved.
pub fn is_current<'a>(profile: &Profile, tools: impl FnOnce() -> Option<&'a [String]>) -> bool {
    let agent = profile.agent.agent();
    let text = plain_file::text(&profile.home.join(agent.approval_file())).unwrap_or_default();
    match agent.needs_tool_names() {
        true => tools().is_none_or(|tools| agent.is_approved(&text, NAME, tools)),
        false => agent.is_approved(&text, NAME, &[]),
    }
}
