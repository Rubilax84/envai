//! `envai recall`: a search of this account's sessions, `--show`, and the
//! settings around it. `--commit`, `--session` and which transcripts a call
//! may read have files of their own; `--tune` is `recall_tune`'s.

mod commit;
mod handoff;
mod memory;
pub(super) use memory::{MemoryArgs, run as memory};
mod scope;
mod session;
mod session_folder;
mod stats;

use std::io::Read;

use anyhow::{Context, Result, bail};

use super::RecallArgs;
use super::app::{App, refuse_unmanaged};
use crate::core::claude;
use crate::core::fsutil::rewrite;
use crate::core::profile::Profile;
use crate::core::recall::{
    self, Cache, Narrow, Reranker, SearchOptions, SearchOutcome, Since, TranscriptRef,
};
use crate::core::text::printable_text;
pub(super) use handoff::{HandoffArgs, run as handoff};
pub(super) use scope::in_scope;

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

    if args.stats {
        return stats::run(app, &args);
    }

    commit::refuse_with_others(&args)?;
    if let Err(error) = recall::stale::forget_older_masks(&app.paths) {
        eprintln!("envai: caches an older mask made are still there: {error:#}");
    }
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let claude_config_dir = claude_config_dir.as_deref();

    if !args.show.is_empty() {
        let homes = scope::homes_in_scope(app, &registry, claude_config_dir);
        let transcripts = scope::transcripts_of(app, &homes, args.everywhere);
        let shown = recall::show(&transcripts, &args.show)?;
        return print_shown(app, &homes, &shown, args.everywhere);
    }

    let query = args.query.join(" ");
    if let Some(sha) = args.commit.as_deref() {
        return commit::run(app, &registry, claude_config_dir, sha, &args);
    }
    if let Some(id) = args.session.as_deref() {
        let homes = scope::homes_in_scope(app, &registry, claude_config_dir);
        return session::run(
            app,
            &homes,
            id,
            &query,
            args.output.limit,
            args.everywhere,
            args.output.compact,
        );
    }
    let narrow = narrow(&args)?;
    let homes = scope::homes_in_scope(app, &registry, claude_config_dir);
    let transcripts = scope::transcripts_of(app, &homes, args.everywhere);
    println!("{}", homes.searched(app.home()));
    search_mode(
        app,
        &transcripts,
        &query,
        args.output.limit,
        &narrow,
        args.output.compact,
    )
}

/// What a search is narrowed to: `--since`, `--agent`, `--per-session`.
fn narrow(args: &RecallArgs) -> Result<Narrow> {
    let now = std::time::SystemTime::now();
    Ok(Narrow {
        since: args
            .since
            .as_deref()
            .map(|raw| Since::parse(raw, now))
            .transpose()?,
        agent: args.agent.map(recall::Format::from),
        per_session: Some(args.per_session),
    })
}

/// The entries `--show` found under the line that says what it searched,
/// and on stderr a warning for each part of an address it did not find;
/// an error when it found nothing at all.
fn print_shown(
    app: &App,
    homes: &scope::Homes,
    shown: &recall::Shown,
    everywhere: bool,
) -> Result<()> {
    let only_here = match shown.unknown {
        true => scope::only_here(everywhere),
        false => "",
    };
    for warning in &shown.warnings {
        eprintln!("envai: {}", printable_text(warning));
    }
    if shown.entries.is_empty() {
        bail!("nothing to show; {}{only_here}", homes.searched(app.home()));
    }
    if !only_here.is_empty() {
        eprintln!("envai: not every address was found{only_here}");
    }
    println!("{}", homes.searched(app.home()));
    println!("{}", recall::render::shown(&shown.entries));
    Ok(())
}

fn search_mode(
    app: &App,
    transcripts: &[TranscriptRef],
    query: &str,
    limit: usize,
    narrow: &Narrow,
    compact: bool,
) -> Result<()> {
    let cache = Cache::new(app.paths.recall_cache_dir());
    let opts = SearchOptions {
        limit,
        ..Default::default()
    };
    let reranker = build_reranker(app);
    type SearchFn = fn(
        &[TranscriptRef],
        &Cache,
        &str,
        SearchOptions,
        &Narrow,
        Option<&dyn Reranker>,
    ) -> Result<SearchOutcome>;
    type RenderFn = fn(&SearchOutcome) -> String;
    let (search_fn, render_fn): (SearchFn, RenderFn) = if compact {
        (recall::search_compact, recall::render::hits_compact)
    } else {
        (recall::search_narrowed, recall::render::hits)
    };
    let outcome = search_fn(
        transcripts,
        &cache,
        query,
        opts,
        narrow,
        reranker.as_deref(),
    )?;
    if let Some(why) = &outcome.by_words {
        eprintln!("recall: {}; using keyword order", printable_text(why));
    }
    println!("{}", render_fn(&outcome));
    Ok(())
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
    let profiles = [hook_profile(app)];
    let scope = |profile: &std::path::Path| in_scope(app, &registry, Some(profile), false);
    let cache_dir = app.paths.recall_cache_dir();
    let said = std::env::var_os(recall::earlier::VAR);
    let reach = recall::earlier::Reach::of(said.as_deref(), &app.paths);
    if let Some(reply) = recall::events::answer(&event, &profiles, &cache_dir, &scope, &reach) {
        println!("{reply}");
    }
}

/// The profile a hook runs under: the one `CLAUDE_CONFIG_DIR` names, else
/// the usual one. An event is answered only from this profile's transcripts,
/// so a session of one profile never names its way into another's.
fn hook_profile(app: &App) -> std::path::PathBuf {
    app.named_by_terminal()
        .unwrap_or_else(|| claude::usual_profile(app.home()))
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
