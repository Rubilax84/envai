use std::io::Read;

use anyhow::{Context, Result, bail};

use super::RecallArgs;
use super::app::{App, refuse_unmanaged};
use crate::core::agent::AgentKind;
use crate::core::claude;
use crate::core::fsutil::rewrite;
use crate::core::git;
use crate::core::profile::Profile;
use crate::core::recall::commit;
use crate::core::recall::session::{self, Lookup};
use crate::core::recall::{self, Cache, SearchOptions, TranscriptRef};
use crate::core::registry::Registry;

const WIDENED: &str = "nothing in this folder's sessions; searched all of this account's folders";

pub fn run(app: &App, args: RecallArgs) -> Result<()> {
    if args.event {
        run_event(app);
        return Ok(());
    }
    if args.get_model {
        return get_model(app);
    }
    if args.untune {
        return super::recall_tune::untune(app);
    }
    if args.tune {
        return super::recall_tune::tune(app, args.yes);
    }
    if let Some(state) = args.set.as_deref() {
        return set(app, state == "on", args.profile.as_deref());
    }

    refuse_commit_with_others(&args)?;
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let claude_config_dir = claude_config_dir.as_deref();

    if !args.show.is_empty() {
        let transcripts = in_scope(app, &registry, claude_config_dir, true);
        let shown = recall::show(&transcripts, &args.show)?;
        println!("{}", recall::render::shown(&shown));
        return Ok(());
    }

    let query = args.query.join(" ");
    if let Some(sha) = args.commit.as_deref() {
        return run_commit(app, &registry, claude_config_dir, sha, &args);
    }
    if let Some(id) = args.session.as_deref() {
        let homes = homes_in_scope(app, &registry, claude_config_dir);
        return run_session(app, &homes, id, &query, args.limit);
    }
    let transcripts = in_scope(app, &registry, claude_config_dir, args.everywhere);
    search(app, &transcripts, &query, args.limit)
}

fn refuse_commit_with_others(args: &RecallArgs) -> Result<()> {
    let others = !args.query.is_empty() || args.session.is_some() || !args.show.is_empty();
    if args.commit.is_some() && others {
        bail!("--commit stands alone: no words, no --session, no --show");
    }
    Ok(())
}

/// `--commit`: the full hash when this folder's repository knows the
/// prefix, else the prefix as given; then where the transcripts name it. A
/// commit is often made in a session opened in another folder, so when this
/// folder's sessions name nothing, the account's other folders are read too.
fn run_commit(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&std::path::Path>,
    sha: &str,
    args: &RecallArgs,
) -> Result<()> {
    let given = commit::checked(sha)?;
    let hash = git::commit_of(&app.cwd, &given, std::env::vars_os()).unwrap_or(given);
    let transcripts = in_scope(app, registry, claude_config_dir, args.everywhere);
    let mut found = commit::find(&transcripts, &hash, args.limit);
    if found.made.is_none() && !args.everywhere {
        let all = in_scope(app, registry, claude_config_dir, true);
        found = commit::find(&all, &hash, args.limit);
        println!("{WIDENED}");
    }
    println!("{}", recall::render::committed(&hash, &found));
    Ok(())
}

fn search(app: &App, transcripts: &[TranscriptRef], query: &str, limit: usize) -> Result<()> {
    let cache = Cache::new(app.paths.recall_cache_dir());
    let opts = SearchOptions {
        limit,
        ..Default::default()
    };
    let reranker = build_reranker(app);
    let outcome = recall::search(transcripts, &cache, query, opts, reranker.as_deref())?;
    println!("{}", recall::render::hits(&outcome));
    Ok(())
}

/// `--session`: the session's latest entries, or with words a search of
/// that session alone. Only its own files are read; one outside the scope
/// is not found, the same as one that never was.
fn run_session(app: &App, homes: &Homes, id: &str, query: &str, limit: usize) -> Result<()> {
    let session = match session::find(&homes.claude, &homes.codex, id)? {
        Lookup::Found(session) => session,
        Lookup::Ambiguous(sessions) => bail!("{}", recall::render::candidates(id, &sessions)),
        Lookup::Missing => bail!("no session {id} in this account's transcripts"),
    };
    if !query.trim().is_empty() {
        return search(app, &session.transcripts, query, limit);
    }
    let (entries, total) = session::last_entries(&session, limit)?;
    println!("{}", recall::render::listed(&session, &entries, total));
    Ok(())
}

/// The Claude profiles and Codex homes this call may read; each agent's
/// account boundary is its scope module's.
struct Homes {
    claude: Vec<std::path::PathBuf>,
    codex: Vec<std::path::PathBuf>,
}

fn homes_in_scope(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&std::path::Path>,
) -> Homes {
    let (paths, cwd) = (&app.paths, &app.cwd);
    let caller = recall::caller_profile_of(registry, paths, cwd, claude_config_dir);
    let codex_named = app.named_by(AgentKind::Codex);
    Homes {
        claude: recall::scoped_profiles(registry, paths, cwd, claude_config_dir),
        codex: recall::codex_homes_in_scope(registry, paths, cwd, &caller, codex_named.as_deref()),
    }
}

/// Claude transcripts and Codex rollouts this call may read, newest first.
pub(super) fn in_scope(
    app: &App,
    registry: &Registry,
    claude_config_dir: Option<&std::path::Path>,
    everywhere: bool,
) -> Vec<TranscriptRef> {
    let (paths, cwd) = (&app.paths, &app.cwd);
    let Homes {
        claude: profiles,
        codex: codex_homes,
    } = homes_in_scope(app, registry, claude_config_dir);
    let mut found = recall::transcripts_in_scope(&profiles, cwd, everywhere);
    let cache_dir = paths.recall_cache_dir();
    found.extend(recall::rollouts_in_scope(
        &codex_homes,
        cwd,
        everywhere,
        &cache_dir,
    ));
    found.sort_by_key(|t| (std::cmp::Reverse(t.modified), t.path.clone()));
    found
}

#[cfg(target_os = "macos")]
fn build_reranker(app: &App) -> Option<Box<dyn recall::Reranker>> {
    recall::semantic::Semantic::open(&app.paths.models_dir(), &app.paths)
        .map(|s| Box::new(s) as Box<dyn recall::Reranker>)
}

#[cfg(not(target_os = "macos"))]
fn build_reranker(_app: &App) -> Option<Box<dyn recall::Reranker>> {
    None
}

#[cfg(target_os = "macos")]
fn get_model(app: &App) -> Result<()> {
    let pkg = recall::model::Package::default_model();
    match recall::model::install(&pkg, &app.paths.models_dir())? {
        recall::model::Outcome::Present(path) => {
            println!("model already installed at {}", path.display());
        }
        recall::model::Outcome::Installed(path) => {
            println!("model installed at {}", path.display());
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn get_model(_app: &App) -> Result<()> {
    Err(recall::model::unsupported_platform())
}

fn run_event(app: &App) {
    let mut input = String::new();
    if std::io::stdin().read_to_string(&mut input).is_err() {
        return;
    }
    let Ok(event) = serde_json::from_str::<serde_json::Value>(&input) else {
        return;
    };
    let Ok(registry) = app.store.load() else {
        return;
    };
    let profiles = recall::claude_profile_homes(&registry, &app.paths);
    if let Some(reply) = recall::events::answer(&event, &profiles, &app.paths.recall_cache_dir()) {
        println!("{reply}");
    }
}

fn set(app: &App, on: bool, name: Option<&str>) -> Result<()> {
    let profile = resolve_profile(app, name)?;
    refuse_unmanaged(&profile)?;
    let settings = profile.home.join(recall::events::HOOKED.file);
    if on {
        let program = std::env::current_exe()
            .and_then(std::path::absolute)
            .context("cannot tell where this envai is")?;
        let program = program.to_string_lossy();
        rewrite(&settings, |before| {
            recall::events::HOOKED.with(before, &program)
        })?;
    } else {
        rewrite(&settings, |before| {
            match recall::events::HOOKED.has(before) {
                true => recall::events::HOOKED.without(before),
                false => Ok(before.to_owned()),
            }
        })?;
    }
    let state = if on { "on" } else { "off" };
    println!("recall after a compaction is {state} for {}", profile.name);
    Ok(())
}

fn resolve_profile(app: &App, name: Option<&str>) -> Result<Profile> {
    let profiles = app.profiles()?;
    if let Some(name) = name {
        return Ok(profiles.named(name)?.clone());
    }
    let home = match app.place()? {
        Some(place) => place.profile,
        None => app
            .named_by_terminal()
            .unwrap_or_else(|| claude::usual_profile(app.home())),
    };
    profiles
        .at(&home)
        .cloned()
        .context("nothing starts here: name the profile")
}
