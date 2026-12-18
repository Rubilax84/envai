//! How envai asks a site for something.

use std::time::Duration;

use anyhow::{Context, Result};
use ureq::{Agent, config::ConfigBuilder, typestate::AgentScope};

const SMALL_BODY: u64 = 1024 * 1024;
const NOT_FOUND: u16 = 404;

/// Over https alone, redirects included, and as nobody in particular.
pub fn careful() -> ConfigBuilder<AgentScope> {
    Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .user_agent("envai")
}

/// For a site that wants to know who asks: the program and where it is
/// made, nothing of the person.
pub fn introduced() -> ConfigBuilder<AgentScope> {
    careful().user_agent(introduction())
}

pub fn introduction() -> String {
    format!(
        "envai/{} ({})",
        env!("CARGO_PKG_VERSION"),
        env!("CARGO_PKG_REPOSITORY")
    )
}

pub fn text(agent: &Agent, address: &str) -> Result<String> {
    let response = agent.get(address).call();
    read(response.with_context(|| format!("cannot reach {address}"))?)
}

/// The same, `None` where the site says there is nothing at `address`.
pub fn text_if_there(agent: &Agent, address: &str) -> Result<Option<String>> {
    match agent.get(address).call() {
        Err(ureq::Error::StatusCode(NOT_FOUND)) => Ok(None),
        response => read(response.with_context(|| format!("cannot reach {address}"))?).map(Some),
    }
}

pub(crate) fn read(mut response: ureq::http::Response<ureq::Body>) -> Result<String> {
    let body = response.body_mut().with_config().limit(SMALL_BODY);
    Ok(body.read_to_string()?)
}
