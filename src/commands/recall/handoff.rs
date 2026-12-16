//! `envai handoff [<session>]`: the packet an agent reads to go on with a
//! session another left (`core::recall::packet`). The session is the one
//! named, or the newest of this folder among the transcripts `recall`
//! reads, under the same account boundary; nothing outside it is read.

use std::path::Path;

use anyhow::{Result, bail};
use clap::Args;

use super::scope::{self, Homes};
use super::session::missing;
use crate::commands::app::App;
use crate::commands::coordination_repo::Repo;
use crate::core::fsutil::tilde;
use crate::core::recall::handoff::SummaryHandoff;
use crate::core::recall::packet::{self, Packet, facts, stop};
use crate::core::recall::session::{self, Lookup, Session};
use crate::core::recall::{self, Format, ShownEntry, TranscriptRef};
use crate::core::{codeglance, git, utc};

#[derive(Args)]
pub struct HandoffArgs {
    /// The session to hand on (its id, or 6 or more characters of it); by
    /// default the newest of this folder
    pub session: Option<String>,
    /// At most this many bytes of packet; what is past it is cut and said so
    #[arg(long, value_name = "BYTES", default_value_t = packet::DEFAULT_BYTES)]
    pub max_bytes: usize,
}

pub fn run(app: &App, args: &HandoffArgs) -> Result<()> {
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let homes = scope::homes_in_scope(app, &registry, claude_config_dir.as_deref());
    let (session, picked) = match args.session.as_deref() {
        Some(id) => (named(&homes, id)?, "the session asked for"),
        None => (newest(app, &homes)?, "the newest session of this folder"),
    };
    let packet = gather(app, &homes, &session, picked)?;
    println!("{}", packet.render(args.max_bytes));
    Ok(())
}

fn named(homes: &Homes, id: &str) -> Result<Session> {
    match session::find(&homes.claude, &homes.codex, id)? {
        Lookup::Found(session) => Ok(session),
        Lookup::Ambiguous(sessions) => bail!("{}", recall::render::candidates(id, &sessions)),
        Lookup::Missing => bail!("{}", missing(id)),
    }
}

/// The session of the newest transcript recall reads in this folder, with
/// its subagents' transcripts.
fn newest(app: &App, homes: &Homes) -> Result<Session> {
    let transcripts = scope::transcripts_of(app, homes, false);
    let Some(latest) = transcripts.first() else {
        bail!("no session in this folder; {}", homes.searched(app.home()));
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

fn gather(app: &App, homes: &Homes, session: &Session, picked: &str) -> Result<Packet> {
    let entries = entries(session)?;
    let main = session
        .transcripts
        .iter()
        .find(|t| t.address.agent.is_none());
    let format = main.map_or(Format::Claude, |t| t.format);
    let heading = format!(
        "session {}{}\n\n{picked}, last written {} UTC. {}",
        session.id,
        format.tag(),
        utc::written(session.modified),
        homes.searched(app.home()),
    );
    let changed: Vec<_> = facts::changed(&entries)
        .iter()
        .map(|path| shown_path(path, &app.cwd, app.home()))
        .collect();
    let repo = Repo::locate(&app.cwd);
    let board = board(app).map(|text| {
        super::super::coordination::annotated(
            text,
            &repo,
            &changed,
            std::slice::from_ref(&session.id),
        )
    });
    Ok(Packet {
        heading,
        goal: facts::goal(&entries, packet::PROMPTS),
        stop: main.and_then(|t| stop::of(&t.path, t.format)),
        summary: summary(&app.paths.recall_cache_dir(), &session.id, format),
        changed,
        git: git::now(&app.cwd, std::env::vars_os()),
        commands: facts::commands(&entries, packet::COMMANDS),
        board,
    })
}

/// A file under this folder by its path from here, any other from `~`.
fn shown_path(path: &str, cwd: &Path, home: &Path) -> String {
    let path = Path::new(path);
    match path.strip_prefix(cwd) {
        Ok(inside) if path.is_absolute() && !inside.as_os_str().is_empty() => {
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

/// The board of this folder's repository, where codeglance is installed
/// and answers; nothing is said of one that is not.
fn board(app: &App) -> Option<String> {
    let program = super::super::codeglance::program(app)?;
    codeglance::board(&program, &app.cwd).ok()
}
