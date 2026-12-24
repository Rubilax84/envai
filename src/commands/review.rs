//! `envai review`: what the agents of finished sessions ran that is worth a
//! look, read from the transcripts `envai recall` may read here.

use std::time::SystemTime;

use anyhow::{Result, bail};
use clap::Args;

use super::app::App;
use super::recall::{in_scope, session_transcripts};
use crate::core::guard::review::Review;
use crate::core::recall::Since;
use crate::core::text::printable_text;
use crate::ui;

#[derive(Args)]
pub struct ReviewArgs {
    /// One session, by its id or the first 6 or more characters of it;
    /// without it, every session of this folder
    session: Option<String>,
    /// Sessions of every folder of this account, not only this one
    #[arg(long)]
    everywhere: bool,
    /// Only calls made since then: a span back from now (30m, 3h, 2d, 1w)
    /// or a day (2026-12-08, from midnight UTC). The last week when no
    /// session is named
    #[arg(long, value_name = "WHEN")]
    since: Option<String>,
    /// Show what is only noted too
    #[arg(long)]
    all: bool,
}

const USUAL_SINCE: &str = "1w";

pub fn run(app: &App, args: &ReviewArgs) -> Result<()> {
    let usual = args.session.is_none().then_some(USUAL_SINCE);
    let since = args.since.as_deref().or(usual);
    let since = since
        .map(|raw| Since::parse(raw, SystemTime::now()))
        .transpose()?;
    let mut transcripts = match args.session.as_deref() {
        Some(id) => session_transcripts(app, id, args.everywhere)?,
        None => {
            let registry = app.store.load()?;
            let named = app.named_by_terminal();
            in_scope(app, &registry, named.as_deref(), args.everywhere)
        }
    };
    transcripts.retain(|each| since.as_ref().is_none_or(|since| since.may_hold(each)));
    if transcripts.is_empty() {
        bail!("no session to review here; --everywhere reads this account's other folders too");
    }
    // The oldest first: a call copied into a later session is told of where
    // it was made.
    transcripts.sort_by_key(|each| each.modified);
    let mut review = Review::default();
    for transcript in &transcripts {
        if let Err(error) = review.add(transcript, since.as_ref(), app.home()) {
            let (session, error) = (&transcript.address, error.to_string());
            eprintln!(
                "envai: {session} cannot be read: {}",
                printable_text(&error)
            );
        }
    }
    println!(
        "{}",
        ui::guard::review(&review, transcripts.len(), args.all)
    );
    Ok(())
}
