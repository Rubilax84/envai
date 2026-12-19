//! The plugins a Claude profile loads in a folder, as far as the MCP
//! servers they bring: which are on, and where each keeps its servers.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

/// Settings that turn plugins on and off; a later one wins.
const PROJECT_SETTINGS: [&str; 2] = [".claude/settings.json", ".claude/settings.local.json"];
/// Where a plugin names its servers.
const SERVERS: [&str; 2] = [".mcp.json", ".claude-plugin/plugin.json"];

/// The files that may hold servers of the plugins that are on in `cwd`.
pub fn server_files(profile: &Path, cwd: &Path) -> Vec<PathBuf> {
    let installed = json(&profile.join("plugins/installed_plugins.json"));
    let on = enabled(profile, cwd).into_iter().filter(|(_, on)| *on);
    let copies = on.flat_map(|(id, _)| installed["plugins"][id].as_array().cloned());
    let here = copies.flatten().filter(|copy| {
        let of = copy["projectPath"].as_str();
        of.is_none_or(|project| cwd.starts_with(project))
    });
    let dirs = here.filter_map(|copy| copy["installPath"].as_str().map(PathBuf::from));
    dirs.flat_map(|dir| SERVERS.map(|name| dir.join(name)))
        .collect()
}

fn enabled(profile: &Path, cwd: &Path) -> BTreeMap<String, bool> {
    let own = [profile.join("settings.json")].into_iter();
    let files = own.chain(PROJECT_SETTINGS.iter().map(|name| cwd.join(name)));
    let mut all = BTreeMap::new();
    for file in files {
        let settings = json(&file);
        let plugins = settings["enabledPlugins"].as_object().into_iter().flatten();
        all.extend(plugins.filter_map(|(id, on)| Some((id.clone(), on.as_bool()?))));
    }
    all
}

/// Nothing where the file is not there or is no JSON. A pipe in a project
/// would be read without end, so only a file is.
fn json(file: &Path) -> Value {
    let text = file.is_file().then(|| fs::read(file).ok()).flatten();
    text.and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn write(file: &Path, value: &Value) {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, value.to_string()).unwrap();
    }

    #[test]
    fn only_plugins_that_are_on_here_bring_servers() {
        let dir = tempfile::tempdir().unwrap();
        let (profile, cwd) = (dir.path().join("p"), dir.path().join("w/app"));
        assert!(server_files(&profile, &cwd).is_empty(), "no plugins at all");
        let on = json!({"enabledPlugins": {"on@m": true, "off@m": false, "gone@m": true, "here@m": true}});
        write(&profile.join("settings.json"), &on);
        let copy = |path: &str| json!([{"installPath": path}]);
        let elsewhere = json!([
            {"installPath": "/c/there", "projectPath": dir.path().join("w/other")},
            {"installPath": "/c/here", "projectPath": cwd},
        ]);
        let installed = json!({"plugins": {
            "on@m": copy("/c/on"), "off@m": copy("/c/off"), "here@m": elsewhere,
        }});
        write(&profile.join("plugins/installed_plugins.json"), &installed);
        let dirs = || {
            let files = server_files(&profile, &cwd);
            let bare = files.into_iter().filter(|file| file.ends_with(".mcp.json"));
            bare.map(|file| file.parent().unwrap().to_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(dirs(), ["/c/here", "/c/on"]);
        // The project's settings turn one on and one off.
        let project = json!({"enabledPlugins": {"on@m": false, "off@m": true}});
        write(&cwd.join(".claude/settings.json"), &project);
        assert_eq!(dirs(), ["/c/here", "/c/off"]);
        let local = json!({"enabledPlugins": {"off@m": false}});
        write(&cwd.join(".claude/settings.local.json"), &local);
        assert_eq!(dirs(), ["/c/here"]);
    }
}
