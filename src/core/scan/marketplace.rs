//! What a marketplace says of a plugin it gives. Claude takes the parts of
//! a plugin (its commands, its hooks) from its entry there too: a scan reads
//! that of each installed version as another manifest of it, and a plugin
//! may stay in place for its README only where its entry has none.

mod file;
mod lists;

use std::path::{Path, PathBuf};

use crate::core::scan::readme;
pub use file::{Untold, Why};
pub use lists::{Entry, Lists, entry_in, hash_now};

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
    let mut lists = Lists::default();
    let mut plugins = plugins.filter(reads).peekable();
    plugins.peek().is_some()
        && plugins.all(|plugins| {
            let entry = lists.entry(&plugins, &market, &plugin);
            entry.is_ok_and(|entry| entry.is_some_and(|it| readme::gives_nothing(&it.value)))
        })
}

#[cfg(test)]
mod tests;
