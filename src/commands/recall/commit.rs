//! `envai recall --commit <sha>`: the full hash when this folder's
//! repository knows the prefix, else the prefix as given; then where the
//! transcripts name it. A commit is often made in a session opened in
//! another folder, so when this folder's sessions name nothing, the
//! account's other folders are read too.

use std::path::Path;

use anyhow::{Result, bail};

use super::scope::in_scope;
use crate::commands::RecallArgs;
use crate::commands::app::App;
use crate::core::git;
use crate::core::recall::commit::{self, Wanted};
use crate::core::recall::render;
use crate::core::registry::Registry;

const WIDENED: &str = "nothing in this folder's sessions; searched all of this account's folders";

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
    let mut found = commit::find(&transcripts, &wanted, args.limit);
    if found.made.is_none() && !args.everywhere {
        let all = in_scope(app, registry, claude_config_dir, true);
        found = commit::find(&all, &wanted, args.limit);
        println!("{WIDENED}");
    }
    println!("{}", render::committed(wanted.hash(), &found));
    Ok(())
}
