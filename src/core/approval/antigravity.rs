//! Antigravity: one rule `mcp(<server>/<tool>)` per tool in
//! `permissions.allow` of its `settings.json`; it has no rule for a whole
//! server, so the tools are named.

use anyhow::Result;

use super::{has_rules, with_rules, without_rules};
use crate::core::agent::ToolApproval;
use crate::core::antigravity::Antigravity;

const FILE: &str = "settings.json";

/// What every rule of the server starts with.
fn prefix(server: &str) -> String {
    format!("mcp({server}/")
}

fn rules(server: &str, tools: &[String]) -> Vec<String> {
    let prefix = prefix(server);
    tools
        .iter()
        .map(|tool| format!("{prefix}{tool})"))
        .collect()
}

impl ToolApproval for Antigravity {
    fn approval_file(&self) -> &'static str {
        FILE
    }

    fn needs_tool_names(&self) -> bool {
        true
    }

    fn approved(&self, text: &str, server: &str, tools: &[String]) -> Result<String> {
        let prefix = prefix(server);
        // A tool a newer codeglance dropped is no longer approved.
        with_rules(text, &rules(server, tools), |kept| {
            kept.starts_with(&prefix)
        })
    }

    fn unapproved(&self, text: &str, server: &str) -> Result<String> {
        let prefix = prefix(server);
        without_rules(text, |kept| kept.starts_with(&prefix))
    }

    fn is_approved(&self, text: &str, server: &str, tools: &[String]) -> bool {
        has_rules(text, &rules(server, tools))
    }
}
