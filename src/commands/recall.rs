use anyhow::Result;

use super::RecallArgs;
use super::app::App;
use crate::core::recall::{self, Cache, SearchOptions};

pub fn run(app: &App, args: RecallArgs) -> Result<()> {
    let registry = app.store.load()?;
    let claude_config_dir = app.named_by_terminal();
    let profiles = recall::scoped_profiles(
        &registry,
        &app.paths,
        &app.cwd,
        claude_config_dir.as_deref(),
    );

    if !args.show.is_empty() {
        let transcripts = recall::transcripts_in_scope(&profiles, &app.cwd, true);
        let shown = recall::show(&transcripts, &args.show)?;
        println!("{}", recall::render::shown(&shown));
        return Ok(());
    }

    let query = args.query.join(" ");
    let transcripts = recall::transcripts_in_scope(&profiles, &app.cwd, args.everywhere);
    let cache = Cache::new(app.paths.recall_cache_dir());
    let opts = SearchOptions {
        limit: args.limit,
        ..Default::default()
    };
    let outcome = recall::search(&transcripts, &cache, &query, opts)?;
    println!("{}", recall::render::hits(&outcome));
    Ok(())
}
