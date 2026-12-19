//! Tells a person which MCP servers an agent starts with, by what they
//! could do for a text that turns it.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use super::app::App;
use crate::core::agent::AgentKind;
use crate::core::claude::{account_file, usual_profile};
use crate::core::scan::exposure::{Exposed, already_told, exposed};
use crate::ui::exposure as said;

/// What no file of Claude's tells.
const CONNECTORS: &str = "connectors of your claude.ai account and Claude in Chrome";

/// An agent about to start, or asked about.
pub struct Start<'a> {
    pub agent: AgentKind,
    pub profile: &'a Path,
    pub cwd: &'a Path,
    /// The servers it is given and no others, where the person named them.
    pub only: Option<&'a [String]>,
}

impl Start<'_> {
    fn exposed(&self, home: &Path) -> Exposed {
        let files: Vec<PathBuf> = match self.only {
            // Those named are taken from the profile's own file alone.
            Some(_) => vec![account_file(self.profile, home)],
            None => {
                let instructions = self.agent.instructions();
                instructions.server_files(self.profile, home, self.cwd)
            }
        };
        exposed(&files, self.cwd, self.only)
    }

    fn title(&self) -> &'static str {
        self.agent.agent().title()
    }
}

/// Before a start: one line to a person at the terminal, and again only
/// when what it says has changed.
pub fn tell(app: &App, start: &Start) {
    if !std::io::stderr().is_terminal() {
        return;
    }
    let is_claude = start.agent == AgentKind::Claude;
    // envai starts the usual Claude as it is, with all it has.
    let can_choose = is_claude && start.profile != usual_profile(app.home());
    let exposed = start.exposed(app.home());
    let Some(line) = said::at_start(&exposed, start.title(), can_choose) else {
        return;
    };
    let config_dir = &app.paths.config_dir;
    if !already_told(config_dir, start.title(), start.profile, start.cwd, &line) {
        eprintln!("{line}");
    }
}

/// For `envai scan`: all of them, and what cannot be told.
pub fn listing(app: &App, start: &Start) -> String {
    let is_open = start.agent == AgentKind::Claude && start.only.is_none();
    let unlisted = is_open.then_some(CONNECTORS);
    let exposed = start.exposed(app.home());
    said::listing(&exposed, start.title(), app.home(), unlisted)
}
