//! A start that a danger stops, asked of the person who started it: through
//! the program they let ask in envai's place, and only where they are at a
//! terminal, so nothing an agent starts brings the question up.

use std::path::Path;

use super::super::app::App;
use super::super::ask::at_terminal;
use crate::core::asker::{Asker, Said, TO_ANSWER};
use crate::core::scan::{Finding, Gave, Trusted};
use crate::ui::scan as said;

/// Whether the person trusts every file with a danger in `found`, each as it
/// was read. They are trusted then; where no yes came, nothing is.
pub fn is_trusted(app: &App, title: &str, cwd: &Path, found: &[Finding]) -> bool {
    if !at_terminal() {
        return false;
    }
    let config_dir = &app.paths.config_dir;
    let Some(asker) = Asker::load(config_dir) else {
        return false;
    };
    let Some(files) = said::StoppedFile::all_of(found) else {
        return false;
    };
    // What marketplaces give is taken before anything is shown.
    let gave = Gave::now(files.iter().map(|it| it.file));
    eprintln!("envai: {}", said::asked_at_a_start(title, files.len()));
    let question = said::start_asked(title, cwd, &files);
    match asker.ask(&question, TO_ANSWER) {
        Ok(Said::Allow) => {}
        Ok(Said::Deny) => return false,
        Err(why) => {
            eprintln!("envai: no answer came: {why:#}");
            return false;
        }
    }
    let files: Vec<_> = files.iter().map(said::StoppedFile::as_read).collect();
    let trusted = Trusted::trust_for(config_dir, &files, || gave, || Ok(()));
    if let Err(why) = &trusted {
        eprintln!("envai: the files could not be trusted: {why:#}");
    }
    trusted.is_ok()
}
