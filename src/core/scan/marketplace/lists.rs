//! The lists of plugins the marketplaces a profile knows give, each file of
//! them read once.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::file::{self, Json, Untold, Why};
use crate::core::scan::{readme, sha256};

/// Where a profile keeps which marketplaces it knows, in its plugins.
const KNOWN: &str = "known_marketplaces.json";
/// Where it keeps which version of each plugin is installed, and where.
const INSTALLED: &str = "installed_plugins.json";
/// The list of a marketplace's plugins, in its folder.
const LIST: &str = ".claude-plugin/marketplace.json";

/// What a marketplace says of one plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name it is told of and trusted by: the real path of the list and
    /// the plugin's name, a `!` between, as of what is packed in an archive.
    pub file: PathBuf,
    pub value: Value,
}

impl Entry {
    /// It alone, in one form however the list is laid out: what is read of
    /// it, and what a person trusts. The keys of an object are in order.
    pub fn text(&self) -> String {
        format!("{:#}", self.value)
    }

    /// The SHA-256 of what it gives an agent to read or run; none where it
    /// gives nothing.
    pub fn given_sha256(&self) -> Option<String> {
        let given = readme::given(&self.value).filter(|given| !given.is_empty())?;
        Some(sha256(Value::Object(given).to_string().as_bytes()))
    }
}

/// The files read so far, by their real paths: none where one is not there.
#[derive(Debug, Default)]
pub struct Lists {
    files: HashMap<PathBuf, Result<Option<Json>, Why>>,
    installed: HashMap<PathBuf, Vec<Installed>>,
}

/// A version of a plugin a profile has installed.
#[derive(Debug, Clone)]
struct Installed {
    market: String,
    plugin: String,
    root: PathBuf,
}

impl Lists {
    /// The one entry of `plugin` in `market`, as `plugins`, a profile's
    /// folder of them, knows it; none where there is no such one; or the
    /// file that keeps it from being told whether there is.
    pub fn entry(
        &mut self,
        plugins: &Path,
        market: &str,
        plugin: &str,
    ) -> Result<Option<Entry>, Untold> {
        let known = self.read(&plugins.join(KNOWN))?;
        let Some(at) = known.and_then(|(_, known)| located(&known.value, market)) else {
            return Ok(None);
        };
        let list = match at.is_dir() {
            true => at.join(LIST),
            false => at,
        };
        let Some((list, all)) = self.read(&list)? else {
            return Ok(None);
        };
        let value = match only(&all.value, plugin) {
            Only::None => return Ok(None),
            Only::One(value) => value.clone(),
            Only::More => {
                let why = all.twice();
                return Err(Untold { file: list, why });
            }
        };
        let file = named(&list, plugin);
        Ok(Some(Entry { file, value }))
    }

    /// The entries of the plugin whose version is in `root`, a folder
    /// `<marketplace>/<plugin>/<version>`: by the names it is installed by,
    /// else by those of its folders; none where another version is installed
    /// in place of it, as no agent loads what an update left. And each file
    /// that keeps one from being told.
    pub fn entries_of(&mut self, plugins: &Path, root: &Path) -> Vec<Result<Entry, Untold>> {
        let real = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
        let installed = self.installed(plugins);
        let by_name = installed.iter().filter(|it| it.root == real);
        let mut names: Vec<_> = by_name
            .map(|it| (it.market.clone(), it.plugin.clone()))
            .collect();
        if names.is_empty() {
            let all = root.parent().and_then(|all| all.canonicalize().ok());
            if installed
                .iter()
                .any(|it| it.root.parent() == all.as_deref())
            {
                return Vec::new();
            }
            let mut above = root.ancestors().skip(1).map(|it| it.file_name()?.to_str());
            if let (Some(Some(plugin)), Some(Some(market))) = (above.next(), above.next()) {
                names.push((market.to_owned(), plugin.to_owned()));
            }
        }
        names.sort();
        names.dedup();
        let names = names.into_iter();
        names
            .filter_map(|(market, plugin)| self.entry(plugins, &market, &plugin).transpose())
            .collect()
    }

    fn installed(&mut self, plugins: &Path) -> &[Installed] {
        if !self.installed.contains_key(plugins) {
            // Where it cannot be told, every version is taken for one.
            let all = self.read(&plugins.join(INSTALLED)).ok().flatten();
            let all = all.and_then(|(_, all)| all.value.get("plugins")?.as_object());
            let copies = all.into_iter().flatten().flat_map(|(id, copies)| {
                let copies = copies.as_array().into_iter().flatten();
                copies.filter_map(move |copy| installed(id, copy))
            });
            let copies = copies.collect();
            self.installed.insert(plugins.to_path_buf(), copies);
        }
        &self.installed[plugins]
    }

    /// The real path of the file at `path`, and what it says.
    fn read(&mut self, path: &Path) -> Result<Option<(PathBuf, &Json)>, Untold> {
        let Some(file) = file::real(path)? else {
            return Ok(None);
        };
        let read = self.files.entry(file.clone());
        match read.or_insert_with(|| file::read(&file)) {
            Ok(read) => Ok(read.as_ref().map(|read| (file, read))),
            Err(why) => {
                let why = why.clone();
                Err(Untold { file, why })
            }
        }
    }
}

/// One copy of the plugin `id`, `<plugin>@<marketplace>`; none where it is
/// not there.
fn installed(id: &str, copy: &Value) -> Option<Installed> {
    let (plugin, market) = id.rsplit_once('@')?;
    let root = Path::new(copy.get("installPath")?.as_str()?);
    Some(Installed {
        market: market.to_owned(),
        plugin: plugin.to_owned(),
        root: root.canonicalize().ok()?,
    })
}

/// Where `known`, the marketplaces a profile knows, has `market`.
fn located(known: &Value, market: &str) -> Option<PathBuf> {
    let at = known.get(market)?.get("installLocation")?;
    at.as_str().map(PathBuf::from)
}

/// The name an entry is told of by: of `plugin`, in the list at the real path
/// `list`.
fn named(list: &Path, plugin: &str) -> PathBuf {
    let mut file = OsString::from(list);
    file.push("!");
    file.push(plugin);
    file.into()
}

/// How many entries a list has of one plugin.
enum Only<'a> {
    None,
    One(&'a Value),
    More,
}

/// The one entry of `plugin` in `list`.
fn only<'a>(list: &'a Value, plugin: &str) -> Only<'a> {
    let named = |entry: &&Value| entry.get("name").and_then(Value::as_str) == Some(plugin);
    let all = list.get("plugins").and_then(Value::as_array);
    let mut entries = all.into_iter().flatten().filter(named);
    match (entries.next(), entries.next()) {
        (None, _) => Only::None,
        (Some(entry), None) => Only::One(entry),
        (Some(_), Some(_)) => Only::More,
    }
}

/// What the entry told of as `file`, in the file `list` on the disk, is
/// trusted by now, or none where it is not there; none at all where `file`
/// is no name of an entry.
pub fn hash_now(list: &Path, file: &Path) -> Option<Option<String>> {
    let plugin = file.to_str()?.strip_prefix(list.to_str()?)?;
    let plugin = plugin.strip_prefix('!')?;
    let all = file::read(list).ok().flatten()?.value;
    all.get("plugins")?.as_array()?;
    let Only::One(value) = only(&all, plugin) else {
        return Some(None);
    };
    let entry = Entry {
        file: file.to_path_buf(),
        value: value.clone(),
    };
    Some(Some(sha256(entry.text().as_bytes())))
}

/// The entry of `plugin` in the list at `list`: the name it is told of by,
/// and what it is trusted by now; none where there is no such single one.
pub fn entry_in(list: &Path, plugin: &str) -> Option<(PathBuf, String)> {
    let list = list.canonicalize().ok()?;
    let file = named(&list, plugin);
    let sha256 = hash_now(&list, &file)??;
    Some((file, sha256))
}

#[cfg(test)]
mod tests;
