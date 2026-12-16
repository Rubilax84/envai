use super::app::App;
use crate::core::{agent::AgentKind, text::printable};
use crate::ui::limits;
use anyhow::Result;
use serde_json::json;
use std::time::SystemTime;

pub fn run(app: &App, agent: Option<AgentKind>, json: bool) -> Result<()> {
    let now = SystemTime::now();
    let mut rows = Vec::new();
    for p in app.profiles()?.list {
        if agent.is_some_and(|a| a != p.agent) {
            continue;
        }
        let adapter = p.agent.adapter();
        let usage = (adapter.usage)(&p.home, &app.paths.cache_dir, now);
        rows.push((adapter.agent.title(), printable(&p.name), usage));
    }
    if json {
        let data: Vec<_> = rows
            .iter()
            .map(|(agent, profile, usage)| {
                json!({
                    "agent": agent, "profile": profile, "usage": usage
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&data)?);
    } else if rows.is_empty() {
        println!("No matching profiles. Run envai init to set up this folder.");
    } else {
        let width = rows
            .iter()
            .map(|r| r.1.chars().count())
            .max()
            .unwrap_or(0)
            .max(7);
        println!(
            "{:14} {:width$}  Usage and resets (UTC)",
            "Agent", "Profile"
        );
        for (agent, profile, usage) in rows {
            println!(
                "{agent:14} {profile:width$}  {}",
                limits::describe(&usage, now)
            );
        }
    }
    Ok(())
}
