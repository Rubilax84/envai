//! What an agent is given so that a server's tools run without asking the
//! person each time, one implementation of `ToolApproval` per agent. Claude
//! and Antigravity keep it as rules in `permissions.allow` of a JSON file,
//! Codex as a key of the server's table in `config.toml`.

mod antigravity;
mod claude;
mod codex;

use anyhow::{Result, bail};
use serde_json::{Map, Value};

use crate::core::jsonc;

const PERMISSIONS: &str = "permissions";
const ALLOW: &str = "allow";

/// The `permissions` object of the settings; none where there is none.
fn permissions_of(settings: &str) -> Result<Map<String, Value>> {
    let Some(text) = jsonc::text_of(settings, PERMISSIONS)? else {
        return Ok(Map::new());
    };
    match serde_json::from_str(&text) {
        Ok(Value::Object(permissions)) => Ok(permissions),
        _ => bail!("the permissions there are not an object envai can read"),
    }
}

/// The rules of `permissions.allow`; nothing where there are none.
fn rules_of(permissions: &Map<String, Value>) -> Result<Vec<Value>> {
    match permissions.get(ALLOW) {
        None => Ok(Vec::new()),
        Some(Value::Array(rules)) => Ok(rules.clone()),
        Some(_) => bail!("the allowed rules there are not a list"),
    }
}

/// The settings with `allow` as the list of `permissions.allow`: only that
/// list is written, what stands around it in the file stays as it was.
fn with_allow(settings: &str, allow: Vec<Value>) -> Result<String> {
    let allow = Value::Array(allow);
    if jsonc::text_of(settings, PERMISSIONS)?.is_none() {
        let permissions = Map::from_iter([(ALLOW.to_owned(), allow)]);
        return jsonc::with_value(settings, PERMISSIONS, &Value::Object(permissions));
    }
    jsonc::within(settings, PERMISSIONS, |inner| {
        jsonc::with_value(inner, ALLOW, &allow)
    })
}

/// The settings with each of `rules` allowed, after what was there; those
/// already there are not written twice, and nothing else moves. A rule
/// `stale` calls ours and `rules` no longer holds is taken out.
fn with_rules(settings: &str, rules: &[String], stale: impl Fn(&str) -> bool) -> Result<String> {
    let allow = rules_of(&permissions_of(settings)?)?;
    let mut changed: Vec<Value> = allow
        .iter()
        .filter(|kept| {
            let kept = kept.as_str();
            !kept.is_some_and(|rule| stale(rule) && !rules.iter().any(|ours| ours == rule))
        })
        .cloned()
        .collect();
    for rule in rules {
        if !changed.iter().any(|kept| kept.as_str() == Some(rule)) {
            changed.push(Value::from(rule.as_str()));
        }
    }
    if changed == allow {
        return Ok(settings.to_owned());
    }
    with_allow(settings, changed)
}

/// The settings without the rules `ours` names; a list or an object that
/// this leaves empty goes too, while one the person left empty stays.
fn without_rules(settings: &str, ours: impl Fn(&str) -> bool) -> Result<String> {
    let mut permissions = permissions_of(settings)?;
    let mut allow = rules_of(&permissions)?;
    let before = allow.len();
    allow.retain(|rule| !rule.as_str().is_some_and(&ours));
    if allow.len() == before {
        return Ok(settings.to_owned());
    }
    if !allow.is_empty() {
        return with_allow(settings, allow);
    }
    permissions.remove(ALLOW);
    match permissions.is_empty() {
        true => jsonc::without(settings, PERMISSIONS),
        false => jsonc::within(settings, PERMISSIONS, |inner| {
            jsonc::without(inner, ALLOW)
        }),
    }
}

/// Whether every one of `rules` is allowed in the settings.
fn has_rules(settings: &str, rules: &[String]) -> bool {
    let allow = permissions_of(settings).and_then(|permissions| rules_of(&permissions));
    allow.is_ok_and(|allow| {
        rules
            .iter()
            .all(|rule| allow.iter().any(|kept| kept.as_str() == Some(rule)))
    })
}
