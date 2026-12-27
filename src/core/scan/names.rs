//! Every name a file is found by. Where it, or a folder above it, is a
//! link, the agent may read it by the link's name: a `SKILL.md` that is a
//! link to `notes.txt` is a skill all the same. Each link met is noted by
//! what it leads to, whoever met it (a walk, or a file that leads to it),
//! and a file is read by all of its names, in whatever order they are met.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use super::trust::plugin_of;

/// The folder of the manifest of a plugin of Codex's.
pub const CODEX_MARK: &str = ".codex-plugin";
/// What marks a plugin's own folder.
const PLUGIN_MARKS: [&str; 3] = [".claude-plugin", CODEX_MARK, "gemini-extension.json"];
/// The most names one file is read by.
const MOST: usize = 1_000;
/// The most names given out in one scan: a link to a folder gives one to
/// each file in it, so a few links could give more than there is time for.
const ALL: usize = 50_000;

/// The links met, by the real path of what each leads to.
#[derive(Debug, Default)]
pub struct Names {
    links: HashMap<PathBuf, Vec<PathBuf>>,
    /// What the links met since the last `take_new` lead to.
    new: HashSet<PathBuf>,
    /// How many names were given out.
    given: usize,
}

/// The other names of one file, beside its real path.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Named {
    pub names: Vec<PathBuf>,
    /// It has more, which are not known.
    pub more: bool,
}

/// A link by its name, and the real path of what it leads to.
pub type Link = (PathBuf, PathBuf);

/// The link by which `path` leads to the real path `real`, where the file
/// or a folder above it has another name than there: the last one on the
/// way, in the real path of the folder it stands in.
pub fn link_at(path: &Path, real: &Path) -> Option<Link> {
    link_by(path, real, |folder| folder.canonicalize().ok())
}

/// The same, where `folder` tells the real path of a folder.
pub fn link_by<P: AsRef<Path>>(
    path: &Path,
    real: &Path,
    folder: impl Fn(&Path) -> Option<P>,
) -> Option<Link> {
    let alike = path.components().rev().zip(real.components().rev());
    let alike = alike.take_while(|(a, b)| a == b).count();
    if alike + 1 >= path.components().count() {
        // The same names to the top: there is only more above them there.
        return None;
    }
    let each = path.ancestors().zip(real.ancestors()).take(alike + 1);
    each.into_iter().find_map(|(link, to)| {
        let folder = folder(link.parent()?)?;
        // Below the last link each name stands in its real folder.
        let name = folder.as_ref().join(link.file_name()?);
        (name != to).then(|| (name, to.to_path_buf()))
    })
}

/// The folder of the plugin or extension `file` is in: the nearest above
/// it that holds its manifest, or that of its version, which may have none
/// where its marketplace says all of it.
pub fn plugin_root(file: &Path) -> Option<PathBuf> {
    let version = plugin_of(file);
    let above = file.ancestors().skip(1);
    let mut found = above.filter(|dir| {
        version.as_deref() == Some(*dir) || PLUGIN_MARKS.iter().any(|mark| dir.join(mark).exists())
    });
    found.next().map(Path::to_path_buf)
}

impl Names {
    /// Notes that what is at the real path `real` is met as `link`.
    pub fn note(&mut self, link: PathBuf, real: &Path) {
        if link == real {
            return;
        }
        let links = match self.links.get_mut(real) {
            Some(links) => links,
            None => self.links.entry(real.to_path_buf()).or_default(),
        };
        // One more than is read says that there are more.
        if links.len() <= MOST && !links.contains(&link) {
            links.push(link);
            self.new.insert(real.to_path_buf());
        }
    }

    /// The links met that lead right to the real path `real`.
    pub fn links_to(&self, real: &Path) -> impl Iterator<Item = &Path> {
        let links = self.links.get(real).into_iter().flatten();
        links.map(PathBuf::as_path)
    }

    /// Adds what was noted elsewhere.
    pub fn add(&mut self, other: Self) {
        for (real, links) in other.links {
            links.into_iter().for_each(|link| self.note(link, &real));
        }
    }

    pub fn any_new(&self) -> bool {
        !self.new.is_empty()
    }

    /// What the links met since this was asked last lead to.
    pub fn take_new(&mut self) -> HashSet<PathBuf> {
        std::mem::take(&mut self.new)
    }

    /// The names of the file at the real path `real` beside that one, by
    /// each chain of links that leads to it, no link twice in one. It `had`
    /// so many already.
    pub fn of(&mut self, real: &Path, had: usize) -> Named {
        let left = had + ALL.saturating_sub(self.given);
        let named = self.first(real, MOST.min(left));
        self.given += named.names.len().saturating_sub(had);
        named
    }

    fn first(&self, real: &Path, most: usize) -> Named {
        let mut named = Named::default();
        if self.links.is_empty() {
            return named;
        }
        let mut next = VecDeque::from([(real.to_path_buf(), Vec::<&Path>::new())]);
        while let Some((path, by)) = next.pop_front() {
            for (link, name) in self.led_by(&path) {
                if by.contains(&link) {
                    continue;
                }
                if named.names.len() == most {
                    named.more = true;
                    return named;
                }
                named.names.push(name.clone());
                let by = by.iter().copied().chain([link]).collect();
                next.push_back((name, by));
            }
        }
        named
    }

    /// Each link that leads to `path` or a folder above it, and the name
    /// `path` has by it.
    fn led_by<'a, 'b>(
        &'a self,
        path: &'b Path,
    ) -> impl Iterator<Item = (&'a Path, PathBuf)> + use<'a, 'b> {
        path.ancestors().flat_map(move |above| {
            let links = self.links.get(above).into_iter().flatten();
            links.map(move |link| {
                let below = path.strip_prefix(above).unwrap_or(Path::new(""));
                let name = match below.as_os_str().is_empty() {
                    true => link.clone(),
                    false => link.join(below),
                };
                (link.as_path(), name)
            })
        })
    }

    /// The links that lead to `path`, into it, or to a folder above it, and
    /// what each leads to, in the order of their names.
    pub fn leading_to(&self, path: &Path) -> Vec<(&Path, &Path)> {
        let near = |to: &Path| to.starts_with(path) || path.starts_with(to);
        let led = self.links.iter().filter(|(to, _)| near(to));
        let each = led.flat_map(|(to, links)| links.iter().map(|it| (it.as_path(), to.as_path())));
        let mut each: Vec<_> = each.collect();
        each.sort_unstable();
        each
    }
}

/// A name of a file, one for each folder and plugin its paths start from.
#[derive(Debug, PartialEq, Eq)]
pub struct From<'a> {
    pub name: &'a Path,
    /// The plugin of another of its names, where this one is in none.
    pub plugin: Option<&'a Path>,
}

/// The folders the paths of a file start from, by its names.
#[derive(Debug, Default)]
pub struct Folders {
    /// Each name, and the plugin it is in.
    names: Vec<(PathBuf, Option<PathBuf>)>,
    /// It has more than are read.
    pub more: bool,
}

impl Folders {
    /// Of the `names` of a file, the first of each folder, no more than
    /// `most` folders: two names in one folder lead to the same.
    pub fn of<'a>(mut names: impl Iterator<Item = &'a Path>, most: usize) -> Self {
        let mut folders = Self::default();
        let first = names.next().map(Path::to_path_buf);
        let mut met: HashSet<&Path> = HashSet::new();
        let mut real = HashSet::new();
        for name in names {
            if !met.insert(name.parent().unwrap_or(name)) {
                continue;
            }
            if folders.names.is_empty() {
                let first = first.as_deref().unwrap_or(name);
                real.insert(from(first));
                folders
                    .names
                    .push((first.to_path_buf(), plugin_root(first)));
            }
            if !real.insert(from(name)) {
                continue;
            }
            if folders.names.len() == most {
                folders.more = true;
                break;
            }
            folders.names.push((name.to_path_buf(), plugin_root(name)));
        }
        if folders.names.is_empty() {
            folders.names.extend(first.map(|first| (first, None)));
        }
        folders
    }

    /// Of a file read by this name alone.
    pub fn alone(name: &Path) -> Self {
        Self::of(std::iter::once(name), 1)
    }

    pub fn iter(&self) -> impl Iterator<Item = From<'_>> {
        let known = self.names.iter().find_map(|(_, plugin)| plugin.as_deref());
        self.names.iter().map(move |(name, plugin)| From {
            name,
            plugin: known.filter(|_| plugin.is_none()),
        })
    }
}

/// What the paths of a file of this name start from.
fn from(name: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let real = |path: &Path| path.canonicalize().ok();
    let folder = name.parent().and_then(real);
    (folder, plugin_root(name).as_deref().and_then(real))
}

#[cfg(test)]
mod tests;
