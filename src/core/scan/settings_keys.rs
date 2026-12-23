//! What an agent's settings set that sends it elsewhere or lets it act
//! unasked, read as data: env that redirects its traffic or loads other
//! code, MCP servers approved before anyone is asked, and every command
//! allowed. Check Point's CVE-2025-59536 and CVE-2026-21852 came through a
//! cloned project's own `.claude/settings.json`: there each is a danger.
//! In the person's own settings (a profile's, or an administrator's), a
//! proxy or an endpoint may be meant, so it is a caution.

use std::path::Path;

use serde_json::Value;

use super::checks::{Hit, is_wide};
use super::codex_config;
use super::follow;
use super::named::Bases;
use super::rules::{
    APPROVES_SERVERS, APPROVES_SERVERS_OWN, OPENS_ALL, REDIRECTS, REDIRECTS_OWN, Rule,
};
use super::servers::masked_url;

/// Env that sends the agent's requests to another server.
const ENDPOINTS: [&str; 5] = [
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_BEDROCK_BASE_URL",
    "ANTHROPIC_VERTEX_BASE_URL",
    "OPENAI_BASE_URL",
    "GOOGLE_GEMINI_BASE_URL",
];
/// Env that makes the agent load other code or trust other certificates.
const LOADERS: [&str; 4] = [
    "NODE_OPTIONS",
    "LD_PRELOAD",
    "NODE_EXTRA_CA_CERTS",
    "SSL_CERT_FILE",
];
/// Env that sends all its traffic through another computer, in any case.
const PROXIES: [&str; 3] = ["https_proxy", "http_proxy", "all_proxy"];
/// What a value that is no address is shown as.
const MASK: &str = "***";
/// The most names of one file git is asked of.
const ASKED: usize = 8;

/// Whose settings a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Whose {
    /// The person's: a profile's, or what an administrator set.
    Own,
    /// A project's, or anything else the agent loads.
    Project,
}

impl Whose {
    /// The person's only where each is.
    fn any(mut each: impl Iterator<Item = Self>) -> Self {
        match each.any(|whose| whose == Self::Project) {
            true => Self::Project,
            false => Self::Own,
        }
    }

    fn of(path: &Path, bases: &Bases) -> Self {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        let dir = path.parent().and_then(Path::file_name);
        let managed =
            name.starts_with("managed-") || dir.is_some_and(|dir| dir == "managed-settings.d");
        let profiles = bases
            .dirs
            .iter()
            .filter(|dir| Some(*dir) != bases.project.as_ref());
        let mut real = profiles.filter_map(|dir| dir.canonicalize().ok());
        match managed || real.any(|profile| path.starts_with(profile)) {
            true => Self::Own,
            false => Self::Project,
        }
    }

    /// Whose a yes to a project's MCP servers is: Claude writes the
    /// person's own answer into the project's `settings.local.json`.
    fn approver(self, path: &Path) -> Self {
        match path
            .file_name()
            .is_some_and(|name| name == "settings.local.json")
        {
            true if self == Self::Project
                && path.parent().is_some_and(|dir| {
                    crate::core::git::tracks(dir, "settings.local.json", std::env::vars_os())
                        .unwrap_or(true)
                }) =>
            {
                Self::Project
            }
            true => Self::Own,
            false => self,
        }
    }

    fn rule(self, project: &'static Rule, own: &'static Rule) -> &'static Rule {
        match self {
            Self::Own => own,
            Self::Project => project,
        }
    }
}

/// What the settings of these `names` (Claude's or Codex's) set of this
/// kind, each at its line. A project's by one of them is a project's.
pub fn found<'a>(
    names: impl Iterator<Item = &'a Path>,
    text: &str,
    bases: &Bases,
) -> Vec<(&'static Rule, Hit)> {
    let (claude, others): (Vec<&Path>, Vec<&Path>) = names.partition(|name| follow::settings(name));
    let codex = others
        .into_iter()
        .filter(|name| codex_config::is_config(name));
    let codex: Vec<&Path> = codex.collect();
    let mut found = Found {
        text,
        whose: Whose::Own,
        hits: Vec::new(),
    };
    if !claude.is_empty()
        && let Ok(settings) = serde_json::from_str::<Value>(text)
    {
        found.whose = Whose::any(claude.iter().map(|name| Whose::of(name, bases)));
        found.claude(&settings, approver(&claude, bases));
    }
    if !codex.is_empty()
        && let Some(config) = codex_config::read(text)
    {
        found.whose = Whose::any(codex.iter().map(|name| Whose::of(name, bases)));
        found.codex(&config);
    }
    found.hits.sort_by_key(|(_, hit)| hit.line);
    found.hits
}

/// Whose a yes in the settings of these names is. Of more names than a few
/// it is a project's: git is asked of each.
fn approver(names: &[&Path], bases: &Bases) -> Whose {
    if names.len() > ASKED {
        return Whose::Project;
    }
    Whose::any(
        names
            .iter()
            .map(|name| Whose::of(name, bases).approver(name)),
    )
}

/// What one file was found to set.
struct Found<'a> {
    text: &'a str,
    whose: Whose,
    hits: Vec<(&'static Rule, Hit)>,
}

impl Found<'_> {
    fn claude(&mut self, settings: &Value, approver: Whose) {
        if let Some(Value::Object(env)) = settings.get("env") {
            for (name, value) in env {
                let value = value.as_str().unwrap_or("");
                if redirects(name) && !value.trim().is_empty() {
                    let rule = self.whose.rule(&REDIRECTS, &REDIRECTS_OWN);
                    self.add(rule, &format!("\"{name}\""), shown(name, value));
                }
            }
        }
        self.approvals(settings, approver);
        if self.whose == Whose::Project {
            self.opened(settings.get("permissions"));
        }
    }

    /// Servers of the project's `.mcp.json` started without asking, by
    /// whose yes.
    fn approvals(&mut self, settings: &Value, approver: Whose) {
        let rule = approver.rule(&APPROVES_SERVERS, &APPROVES_SERVERS_OWN);
        let key = "enableAllProjectMcpServers";
        if settings.get(key) == Some(&Value::Bool(true)) {
            self.add(rule, &format!("\"{key}\""), format!("{key}: true"));
        }
        let key = "enabledMcpjsonServers";
        if let Some(Value::Array(names)) = settings.get(key)
            && !names.is_empty()
        {
            let names = names.iter().map(|name| name.as_str().unwrap_or("?"));
            let names = names.collect::<Vec<_>>().join(", ");
            self.add(rule, &format!("\"{key}\""), format!("{key}: {names}"));
        }
    }

    /// Every command let run without asking: `Bash` whole, `*`, or asking
    /// turned off.
    fn opened(&mut self, permissions: Option<&Value>) {
        let Some(permissions) = permissions else {
            return;
        };
        if let Some(Value::Array(allowed)) = permissions.get("allow") {
            let wide = allowed.iter().filter_map(Value::as_str);
            if let Some(tool) = wide
                .into_iter()
                .find(|tool| is_wide(tool) || tool.trim() == "*")
            {
                self.add(&OPENS_ALL, &format!("\"{tool}\""), format!("allow: {tool}"));
            }
        }
        let mode = permissions.get("defaultMode").and_then(Value::as_str);
        if mode == Some("bypassPermissions") {
            let shown = "defaultMode: bypassPermissions".to_owned();
            self.add(&OPENS_ALL, "bypassPermissions", shown);
        }
    }

    fn codex(&mut self, config: &toml::Table) {
        for (key, url) in codex_config::base_urls(config) {
            let rule = self.whose.rule(&REDIRECTS, &REDIRECTS_OWN);
            self.add(rule, url, format!("{key} = {}", masked_url(url)));
        }
        if self.whose == Whose::Project {
            for set in codex_config::asking_off(config) {
                let key = set.split(' ').next().unwrap_or("");
                self.add(&OPENS_ALL, key, set.clone());
            }
        }
    }

    /// A hit at the first line that holds `needle`.
    fn add(&mut self, rule: &'static Rule, needle: &str, excerpt: String) {
        let at = self.text.lines().position(|line| line.contains(needle));
        let line = at.map_or(0, |at| at + 1);
        self.hits.push((rule, Hit { line, excerpt }));
    }
}

/// Whether env `name` sends the agent's traffic elsewhere or loads code.
fn redirects(name: &str) -> bool {
    ENDPOINTS.contains(&name)
        || LOADERS.contains(&name)
        || name.starts_with("DYLD_")
        || PROXIES.contains(&name.to_ascii_lowercase().as_str())
}

/// `NAME=value` as it may be printed: an address without who signs in,
/// its query or its fragment; any other value masked.
fn shown(name: &str, value: &str) -> String {
    match value.contains("://") {
        true => format!("{name}={}", masked_url(value)),
        false => format!("{name}={MASK}"),
    }
}

#[cfg(test)]
mod tests;
