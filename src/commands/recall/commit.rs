//! `envai recall --commit <sha>`: the full hash when this folder's
//! repository knows the prefix, else the prefix as given; then where the
//! transcripts of this folder name it. A commit is often made in a session
//! opened in another folder: where these name no maker, the answer says how
//! to read the account's other folders, and reads none of them by itself.

use std::path::Path;

use anyhow::{Result, bail};

use super::scope::{in_scope, only_here};
use crate::commands::RecallArgs;
use crate::commands::app::App;
use crate::core::git;
use crate::core::recall::commit::{self, Wanted};
use crate::core::recall::render;
use crate::core::registry::Registry;

pub(super) fn refuse_with_others(args: &RecallArgs) -> Result<()> {
    let others = !args.query.is_empty() || args.session.is_some() || !args.show.is_empty();
    if args.commit.is_some() && others {
        bail!("--commit stands alone: no words, no --session, no --show");
    }
    Ok(())
}

pub(super) fn run(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&Path>,
    sha: &str,
    args: &RecallArgs,
) -> Result<()> {
    let given = commit::checked(sha)?;
    let wanted = match git::commit_of(&app.cwd, &given, std::env::vars_os()) {
        Some(full) => Wanted::resolved(&full),
        None => Wanted::given(&given),
    };
    let transcripts = in_scope(app, registry, claude_config_dir, args.everywhere);
    let found = commit::find(&transcripts, &wanted, args.output.limit);
    println!("{}", render::committed(wanted.hash(), &found));
    if found.made.is_none() && !args.everywhere {
        println!("no session that made it{}", only_here(false));
    }
    Ok(())
}
