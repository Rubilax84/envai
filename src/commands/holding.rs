//! Tells a person what holds the commands an agent runs, for `envai scan`.

use std::path::Path;

use super::app::App;
use crate::core::agent::AgentKind;
use crate::core::config::NestConfig;
use crate::ui::holding as said;

/// `config` is what envai starts the agent with, where it keeps one.
pub fn listing(app: &App, agent: AgentKind, profile: &Path, config: Option<&NestConfig>) -> String {
    let title = agent.agent().title();
    match agent.adapter().holding {
        Some(own) => said::by_itself(title, &own.held(profile, app.home(), &app.cwd)),
        None => said::by_envai(title, config),
    }
}
