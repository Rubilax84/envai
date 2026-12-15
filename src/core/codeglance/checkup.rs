//! What `envai doctor` asks about codeglance, for a Claude profile that has
//! it: Claude asks it before each read, the program is there and answers,
//! only one copy of it is, Claude starts its tools, and its search model is on this Mac. One
//! question each; a new check is a new function in the list.

use std::path::{Path, PathBuf};

use super::{hooks, version};
use crate::core::doctor::{Finding, Verdict, side_by_side};
use crate::core::fsutil::tilde;
use crate::core::os::THIS_COMPUTER;
use crate::core::programs::Getting;
use crate::core::removal::Removal;

/// What the checks look at, read by the caller.
pub struct Glanced<'a> {
    /// The profile as the person names it, for the command that sets it right.
    pub name: &'a str,
    /// The profile's `settings.json`; empty where there is none.
    pub settings: &'a str,
    /// Whether the profile's Claude lists codeglance's MCP server.
    pub listed: bool,
    /// The codeglance envai finds and writes into the profile.
    pub program: Option<&'a Path>,
    /// Every copy on this Mac, `program` first.
    pub copies: &'a [PathBuf],
    /// How this Mac installs it.
    pub getting: Getting,
    /// The search model, or where codeglance looked for one.
    pub model: Result<PathBuf, PathBuf>,
    pub home: &'a Path,
}

type Check = fn(&Glanced) -> Finding;
const CHECKS: [Check; 5] = [asked, answers, one_copy, started, model];

/// Whether envai set codeglance up for the profile, whole or in part.
pub fn is_on(glanced: &Glanced) -> bool {
    glanced.listed || hooks::has(glanced.settings)
}

/// Nothing where codeglance is off: there is nothing of it to check.
pub fn examine(glanced: &Glanced) -> Vec<Finding> {
    match is_on(glanced) {
        true => side_by_side(&CHECKS, glanced),
        false => Vec::new(),
    }
}

fn turn_on(glanced: &Glanced) -> String {
    format!("run envai codeglance on {}", glanced.name)
}

fn asked(g: &Glanced) -> Finding {
    const TITLE: &str = "Claude asks codeglance before it reads";
    if hooks::is_whole(g.settings) {
        return Finding::new(
            Verdict::Good,
            TITLE,
            "before reads, searches, edits and codeglance's own tools, and at session end",
        );
    }
    let detail = match hooks::has(g.settings) {
        true => format!(
            "out of date, {} need the current entries, so edits are not claimed on the \
             board and subagents are not told apart; {}",
            hooks::gaps(g.settings).join(", "),
            turn_on(g)
        ),
        false => format!("not set up; {}", turn_on(g)),
    };
    Finding::new(Verdict::Attention, TITLE, detail)
}

fn answers(g: &Glanced) -> Finding {
    const TITLE: &str = "codeglance runs";
    let install = g.getting.line();
    let Some(program) = g.program else {
        return Finding::new(
            Verdict::Broken,
            TITLE,
            format!("not found; install it: {install}"),
        );
    };
    let at = tilde(program, g.home);
    match version(program) {
        Some(version) => Finding::new(Verdict::Good, TITLE, format!("{version}, {at}")),
        None => Finding::new(
            Verdict::Broken,
            TITLE,
            format!("{at} does not say its version; install it again: {install}"),
        ),
    }
}

/// Two copies drift apart: an upgrade reaches one, and envai sets agents up
/// with the one it finds first.
fn one_copy(g: &Glanced) -> Finding {
    let title = &format!("one codeglance on {THIS_COMPUTER}");
    if g.copies.len() < 2 {
        return Finding::new(Verdict::Good, title, "no second copy");
    }
    let said: Vec<String> = g
        .copies
        .iter()
        .map(|copy| match version(copy) {
            Some(version) => format!("{} ({version})", tilde(copy, g.home)),
            None => tilde(copy, g.home),
        })
        .collect();
    let removals: Vec<String> = g
        .copies
        .iter()
        .map(|copy| Removal::of(copy, g.home).line())
        .collect();
    Finding::new(
        Verdict::Attention,
        title,
        format!(
            "{} copies: {}; envai sets your agents up with the first. Keep the one you upgrade and \
             remove {}: {}",
            g.copies.len(),
            said.join(", "),
            if g.copies.len() == 2 {
                "the other"
            } else {
                "the others"
            },
            removals.join(", or ")
        ),
    )
}

fn started(g: &Glanced) -> Finding {
    const TITLE: &str = "Claude starts codeglance's tools";
    match g.listed {
        true => Finding::new(Verdict::Good, TITLE, "its MCP server is listed"),
        false => Finding::new(
            Verdict::Broken,
            TITLE,
            format!("its MCP server is not listed; {}", turn_on(g)),
        ),
    }
}

/// Without a model codeglance still works; only searching by meaning is off.
fn model(g: &Glanced) -> Finding {
    const TITLE: &str = "codeglance can search code by what it does";
    match &g.model {
        Ok(found) => Finding::new(Verdict::Good, TITLE, tilde(found, g.home)),
        Err(looked) => Finding::new(
            Verdict::Attention,
            TITLE,
            format!(
                "no search model in {}, so agents find code by name only; download it \
                 once: codeglance model",
                tilde(looked, g.home)
            ),
        ),
    }
}
