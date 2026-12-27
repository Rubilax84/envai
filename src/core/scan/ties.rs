//! What files say of each other's reading, over one scan or several: which
//! imports or runs which, and by what links they are found. A unit read alone is
//! read by less than that: what a file outside it says of a page in it is
//! given here.

mod entries;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use super::follow::Lead;
use super::names::{Link, Names};
use super::readme::Readmes;
use super::script::Script;
use entries::Entries;

/// The most ties told of one unit.
const MOST: usize = 200;

#[derive(Debug, Default)]
pub struct Ties {
    /// What leads to each file, by its real path.
    led: BTreeMap<PathBuf, Led>,
    pub(super) names: Names,
    /// What speaks of the READMEs with a danger in them.
    pub readmes: Readmes,
    /// What the marketplaces of the plugins read give of them.
    pub entries: Entries,
}

/// How a file is led to, and by which files.
#[derive(Debug, Default)]
struct Led {
    imported: bool,
    runs: bool,
    script: Option<Script>,
    by: BTreeSet<PathBuf>,
}

/// How a file is used: by which files and links, and in which ways; and what
/// of its plugin was given to an agent then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uses {
    pub by: BTreeSet<PathBuf>,
    pub ways: BTreeSet<&'static str>,
    /// The SHA-256 of what its marketplace gives of the plugin it is in.
    pub given: BTreeSet<String>,
}

/// What the files outside a unit say of those in it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Outside {
    /// The files that import or run one in it, or one of these.
    pub leading: Vec<PathBuf>,
    /// What they import in it.
    pub imported: Vec<PathBuf>,
    /// What they run in it.
    pub running: Vec<PathBuf>,
    /// Those of them whose lines a shell runs, and how.
    pub scripts: Vec<(PathBuf, Script)>,
    /// The links to it, into it, or to one of those files.
    pub links: Vec<Link>,
    /// There is more than is told.
    pub more: bool,
}

/// What is said of files before a scan reads them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    pub imported: Vec<PathBuf>,
    pub running: Vec<PathBuf>,
    pub scripts: Vec<(PathBuf, Script)>,
    pub links: Vec<Link>,
}

impl Ties {
    /// Keeps that the file at `from` leads to another, where that has it
    /// read in another way.
    pub fn tie(&mut self, from: &Path, lead: &Lead) {
        if !lead.imports && !lead.runs {
            return;
        }
        let led = self.led.entry(lead.path.clone()).or_default();
        led.imported |= lead.imports;
        led.runs |= lead.runs;
        led.script = led.script.max(lead.script);
        led.by.insert(from.to_path_buf());
    }

    pub fn append(&mut self, other: Self) {
        for (to, more) in other.led {
            let led = self.led.entry(to).or_default();
            led.imported |= more.imported;
            led.runs |= more.runs;
            led.script = led.script.max(more.script);
            led.by.extend(more.by);
        }
        self.names.add(other.names);
        self.readmes.append(other.readmes);
        self.entries.append(other.entries);
    }

    /// Each file led to, with each that leads to it.
    pub(super) fn each(&self) -> impl Iterator<Item = (&Path, &Path)> {
        let each = self.led.iter();
        each.flat_map(|(to, led)| led.by.iter().map(|by| (to.as_path(), by.as_path())))
    }

    /// What runs or imports the file at the real path `file`, or links to it.
    pub fn uses(&self, file: &Path) -> Uses {
        let mut uses = Uses {
            given: self.given_to(file),
            ..Uses::default()
        };
        if let Some(led) = self.led.get(file) {
            uses.by.extend(led.by.iter().cloned());
            let ways = [
                (led.runs, "run"),
                (led.imported, "imported"),
                (led.script.is_some(), "script"),
            ];
            uses.ways
                .extend(ways.iter().filter(|it| it.0).map(|it| it.1));
        }
        for to in file.ancestors() {
            let links = self.names.links_to(to).map(Path::to_path_buf);
            let had = uses.by.len();
            uses.by.extend(links);
            if uses.by.len() > had {
                uses.ways.insert("linked");
            }
        }
        uses
    }

    /// Whether a link that stands in `folder` leads to the file at the real
    /// path `file`, or to a folder it is in.
    pub fn is_linked_from(&self, folder: &Path, file: &Path) -> bool {
        let to = file.ancestors();
        to.into_iter()
            .any(|to| self.names.links_to(to).any(|it| it.starts_with(folder)))
    }

    /// What is said from outside of the files in the unit at the real path
    /// `unit`, and of those that say it.
    pub fn outside(&self, unit: &Path) -> Outside {
        let mut outside = Outside::default();
        let mut met = HashSet::new();
        let mut next = vec![unit.to_path_buf()];
        while let Some(at) = next.pop() {
            for (to, led) in self.led_in(&at) {
                let mut by = led.by.iter().filter(|by| !by.starts_with(unit)).peekable();
                if by.peek().is_some() && to.starts_with(unit) {
                    let to = || to.to_path_buf();
                    outside.imported.extend(led.imported.then(to));
                    outside.running.extend(led.runs.then(to));
                    outside
                        .scripts
                        .extend(led.script.map(|script| (to(), script)));
                }
                let new: Vec<&PathBuf> = by.filter(|by| met.insert((*by).clone())).collect();
                next.extend(new.iter().copied().cloned());
                outside.leading.extend(new.into_iter().cloned());
            }
            for (link, to) in self.names.leading_to(&at) {
                if !link.starts_with(unit) && met.insert(link.to_path_buf()) {
                    outside.links.push((link.to_path_buf(), to.to_path_buf()));
                    next.push(link.to_path_buf());
                }
            }
            if outside.leading.len() + outside.links.len() > MOST {
                outside.more = true;
                break;
            }
        }
        outside
    }

    /// What leads to the file at `at`, or to those below it.
    fn led_in<'a>(&'a self, at: &'a Path) -> impl Iterator<Item = (&'a Path, &'a Led)> {
        let from = self.led.range(at.to_path_buf()..);
        let within = from.take_while(move |(to, _)| to.starts_with(at));
        within.map(|(to, led)| (to.as_path(), led))
    }
}

impl Outside {
    /// All of it, taken as it was.
    pub fn as_it_was(&self) -> Said {
        Said {
            imported: self.imported.clone(),
            running: self.running.clone(),
            scripts: self.scripts.clone(),
            links: self.links.clone(),
        }
    }

    /// The links that still lead where they did, and whether that could be
    /// told of each: one gone, or led elsewhere, says nothing any more.
    pub fn links_now(&self) -> (Vec<Link>, bool) {
        let mut known = true;
        let still = self
            .links
            .iter()
            .filter(|(link, to)| match link.canonicalize() {
                Ok(real) => real == *to,
                Err(error) => {
                    known &= matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory);
                    false
                }
            });
        let still = still.cloned().collect();
        (still, known)
    }
}

#[cfg(test)]
mod tests;
