//! Claude: the rule `mcp__<server>` in `permissions.allow` of `settings.json`
//! approves every tool of the server.

use anyhow::Result;

use super::{has_rules, with_rules, without_rules};
use crate::core::agent::ToolApproval;
use crate::core::claude::Claude;
use crate::core::hooks::SETTINGS;

fn rule(server: &str) -> String {
    format!("mcp__{server}")
}

impl ToolApproval for Claude {
    fn approval_file(&self) -> &'static str {
        SETTINGS
    }

    fn approved(&self, text: &str, server: &str, _: &[String]) -> Result<String> {
        with_rules(text, &[rule(server)], |_| false)
    }

    fn unapproved(&self, text: &str, server: &str) -> Result<String> {
        let ours = rule(server);
        without_rules(text, |kept| kept == ours)
    }

    fn is_approved(&self, text: &str, server: &str, _: &[String]) -> bool {
        has_rules(text, &[rule(server)])
    }
}
