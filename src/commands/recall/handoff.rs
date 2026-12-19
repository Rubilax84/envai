//! `envai handoff [<session>]`: the packet an agent reads to go on with a
//! session another left (`core::recall::packet`). The session is the one
//! named, or the newest of this folder among the transcripts `recall`
//! reads, other than the one asking, under the same account boundary;
//! nothing outside it is read.
//! Its git state and board are those of the folder it ran in
//! (`session_folder`), not merely of the folder here.

use std::path::Path;

use anyhow::{Result, bail};
use clap::Args;

use super::scope::{self, Homes};
use super::session::named;
use super::session_folder::SessionFolder;
use crate::commands::app::App;
use crate::commands::coordination_repo::Repo;
use crate::core::fsutil::tilde;
use crate::core::recall::handoff::SummaryHandoff;
use crate::core::recall::packet::{self, Packet, facts, stop};
use crate::core::recall::session::Session;
use crate::core::recall::{Format, ShownEntry, TranscriptRef};
use crate::core::{codeglance, git, utc};

#[derive(Args)]
pub struct HandoffArgs {
    /// The session to hand on (its id, or 6 or more characters of it); by
    /// default the newest of this folder other than the one asking
    pub session: Option<String>,
    /// Look for the session named in every folder of this account, not only
    /// this one
    #[arg(long, requires = "session")]
    pub everywhere: bool,
    /// At most this many bytes of packet; what is past it is cut and said so
    #[arg(long, value_name = "BYTES", default_value_t = packet::DEFAULT_BYTES)]
    pub max_bytes: usize,
}

pub fn run(app: &App, args: &HandoffArgs) -> Result<()> {
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let homes = scope::homes_in_scope(app, &registry, claude_config_dir.as_deref());
    let (session, picked) = match args.session.as_deref() {
        Some(id) => (
            named(app, &homes, id, args.everywhere)?,
            "the session asked for",
        ),
        None => (
            newest(app, &homes)?,
            "the newest session of this folder other than the one asking",
        ),
    };
    let packet = gather(app, &homes, &session, picked)?;
    // The packet ends in its newline: with it, stdout is at most the cap.
    print!("{}", packet.render(args.max_bytes));
    Ok(())
}

/// The session of the newest transcript recall reads in this folder, with
/// its subagents' transcripts. The session asking is never its own answer;
/// a session it runs inside of (a Claude that started this Codex) still is.
fn newest(app: &App, homes: &Homes) -> Result<Session> {
    let transcripts = scope::transcripts_of(app, homes, false);
    let asking = app.this_session();
    let other = transcripts.iter().find(|t| !is_of(t, asking.as_deref()));
    let Some(latest) = other else {
        let but = match transcripts.is_empty() {
            true => "",
            false => " but the one asking",
        };
        bail!(
            "no session in this folder{but}; {}",
            homes.searched(app.home())
        );
    };
    let wanted = latest.address.session.clone();
    let own: Vec<TranscriptRef> = transcripts
        .iter()
        .filter(|t| t.address.session == wanted && t.format == latest.format)
        .cloned()
        .collect();
    // A subagent's transcript names its parent's session, as the main one does.
    let id = latest
        .format
        .ids(&latest.path)
        .map_or(wanted, |ids| ids.session);
    Ok(Session {
        id,
        project: String::new(),
        modified: latest.modified,
        transcripts: own,
    })
}

/// Whether `transcript` is of the session `id`, by its whole id: a
/// subagent's transcript is of its parent's session.
fn is_of(transcript: &TranscriptRef, id: Option<&str>) -> bool {
    id.is_some_and(|id| {
        let ids = transcript.format.ids(&transcript.path);
        ids.is_some_and(|ids| ids.session == id)
    })
}

fn gather(app: &App, homes: &Homes, session: &Session, picked: &str) -> Result<Packet> {
    let entries = entries(session)?;
    // One session may have been gone on with in another folder: the last one.
    let own = session.transcripts.iter();
    let main = own
        .filter(|t| t.address.agent.is_none())
        .max_by_key(|t| t.modified);
    let format = main.map_or(Format::Claude, |t| t.format);
    let folder = session_folder(app, main.or(session.transcripts.first()));
    let shown = folder.shown(&app.cwd);
    let mut heading = format!(
        "session {}{}\n\n{picked}, last written {} UTC. {}",
        session.id,
        format.tag(),
        utc::written(session.modified),
        homes.searched(app.home()),
    );
    if let Some(said) = folder.said(&app.cwd, app.home()) {
        heading = format!("{heading}\n\n{said}");
    }
    let changed: Vec<_> = facts::changed(&entries)
        .iter()
        .map(|path| shown_path(path, shown, app.home()))
        .collect();
    let board = shown.and_then(|dir| {
        let text = board(app, dir)?;
        Some(super::super::coordination::annotated(
            text,
            &Repo::locate(dir),
            &changed,
            std::slice::from_ref(&session.id),
        ))
    });
    Ok(Packet {
        heading,
        goal: facts::goal(&entries, packet::PROMPTS),
        stop: main.and_then(|t| stop::of(&t.path, t.format)),
        summary: summary(&app.paths.recall_cache_dir(), &session.id, format),
        changed,
        git: shown.and_then(|dir| git::now(dir, std::env::vars_os())),
        commands: facts::commands(&entries, packet::COMMANDS),
        board,
    })
}

/// Where the session ran, as `transcript` (its own, else a subagent's)
/// records it in its first lines, against this folder.
fn session_folder(app: &App, transcript: Option<&TranscriptRef>) -> SessionFolder {
    let ran_in = transcript.and_then(|t| t.format.cwd(&t.path));
    SessionFolder::of(ran_in, &app.cwd)
}

/// A file under the folder shown by its path from there, any other from `~`.
fn shown_path(path: &str, folder: Option<&Path>, home: &Path) -> String {
    let path = Path::new(path);
    match folder.map(|folder| path.strip_prefix(folder)) {
        Some(Ok(inside)) if path.is_absolute() && !inside.as_os_str().is_empty() => {
            inside.display().to_string()
        }
        _ => tilde(path, home),
    }
}

/// Every entry of the session as `--show` reads it, in the order written.
fn entries(session: &Session) -> Result<Vec<ShownEntry>> {
    let mut all = Vec::new();
    for transcript in &session.transcripts {
        all.extend(
            transcript
                .read_shown()?
                .into_iter()
                .map(|entry| ShownEntry {
                    address: transcript.address.clone(),
                    format: transcript.format,
                    entry,
                }),
        );
    }
    all.sort_by(|a, b| a.entry.time.cmp(&b.entry.time));
    Ok(all)
}

/// The summary a Claude compaction left for a prompt that never came. It is
/// read, not taken: the session's own next prompt still gets it.
fn summary(cache_dir: &Path, id: &str, format: Format) -> Option<String> {
    let waiting = (format == Format::Claude).then(|| SummaryHandoff::at(cache_dir, id))??;
    waiting.waiting()
}

/// The board of `folder`'s repository, where codeglance is installed and
/// answers; nothing is said of one that is not.
fn board(app: &App, folder: &Path) -> Option<String> {
    let program = super::super::codeglance::program(app)?;
    codeglance::board(&program, folder).ok()
}
