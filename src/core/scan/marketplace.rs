//! What a marketplace says of a plugin it gives. Claude takes the parts of
//! a plugin (its commands, its hooks) from its entry there too, and the
//! scan does not read that entry: asked only of a plugin that may stay in
//! place for its README.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::plain_file;
use crate::core::scan::readme;

/// Where a profile keeps which marketplaces it knows, in its plugins.
const KNOWN: &str = "known_marketplaces.json";
/// The list of a marketplace's plugins, in its folder.
const LIST: &str = ".claude-plugin/marketplace.json";
/// The most of either that is read.
const LARGEST: u64 = 4 * 1024 * 1024;

/// Whether each of `profiles` that reads the plugin at the real path `root`
/// (`<marketplace>/<plugin>/<version>` in the folder of plugins) knows its
/// marketplace, and its entry there gives an agent nothing to read or run.
pub fn gives_nothing(profiles: &[PathBuf], root: &Path) -> bool {
    let mut above = root.ancestors().skip(1);
    let (Some(plugin), Some(market), Some(cache)) = (above.next(), above.next(), above.next())
    else {
        return false;
    };
    let name = |folder: &Path| Some(folder.file_name()?.to_str()?.to_owned());
    let (Some(plugin), Some(market)) = (name(plugin), name(market)) else {
        return false;
    };
    let plugins = profiles.iter().map(|profile| profile.join("plugins"));
    let reads = |plugins: &PathBuf| {
        let real = plugins.join("cache").canonicalize();
        real.is_ok_and(|real| real == cache)
    };
    let mut plugins = plugins.filter(reads).peekable();
    plugins.peek().is_some()
        && plugins.all(|plugins| {
            let entry = entry(&plugins, &market, &plugin);
            entry.is_some_and(|entry| readme::gives_nothing(&entry))
        })
}

/// The one entry of `plugin` in `market`, as `plugins` knows it; none where
/// there is no such one, or it cannot be told.
fn entry(plugins: &Path, market: &str, plugin: &str) -> Option<Value> {
    let known = read(&plugins.join(KNOWN))?;
    let at = PathBuf::from(known.get(market)?.get("installLocation")?.as_str()?);
    let mut list = read(&match at.is_dir() {
        true => at.join(LIST),
        false => at,
    })?;
    let entries = std::mem::take(list.get_mut("plugins")?.as_array_mut()?);
    let named = |entry: &Value| entry.get("name").and_then(Value::as_str) == Some(plugin);
    let mut entries = entries.into_iter().filter(named);
    let entry = entries.next()?;
    entries.next().is_none().then_some(entry)
}

fn read(path: &Path) -> Option<Value> {
    serde_json::from_slice(&plain_file::bytes_up_to(path, LARGEST).ok()?).ok()
}

#[cfg(test)]
mod tests;
