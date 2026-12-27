//! The entries of marketplaces a scan read, by the names they are told of:
//! what each gives an agent, for a file a person trusted may be used anew
//! by one that changed since.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use super::Ties;
use crate::core::scan::Finding;
use crate::core::scan::rules::UNREADABLE;

/// What an entry gives, of all the versions it was read for.
#[derive(Debug, Default)]
struct Given {
    sha256: String,
    /// The parts it names in those, by their real paths.
    named: BTreeSet<PathBuf>,
    /// The folders of those it is given to by the profile they lie in.
    own: BTreeSet<PathBuf>,
}

#[derive(Debug, Default)]
pub struct Entries {
    given: BTreeMap<PathBuf, Given>,
    /// The lists of which it could not be told what they give.
    untold: BTreeSet<PathBuf>,
}

impl Entries {
    /// Notes that the entry told of as `file` gives what hashes to `sha256`,
    /// and the parts it has `named`; to the version in the folder `own`, where
    /// the profile that lies in gives it.
    pub fn note(
        &mut self,
        file: &Path,
        sha256: &str,
        named: impl Iterator<Item = PathBuf>,
        own: impl IntoIterator<Item = PathBuf>,
    ) {
        let given = self.given.entry(file.to_path_buf()).or_default();
        given.sha256 = sha256.to_owned();
        given.named.extend(named);
        given.own.extend(own);
    }

    /// Notes that a list is `told` of for what it gives could not be.
    pub fn note_untold(&mut self, told: &Finding) {
        self.untold.insert(told.file.clone());
    }

    pub fn append(&mut self, other: Self) {
        for (file, given) in other.given {
            let named = given.named.into_iter();
            self.note(&file, &given.sha256, named, given.own);
        }
        self.untold.extend(other.untold);
    }

    /// Whether `file` is the name of an entry, and no file on the disk.
    pub fn holds(&self, file: &Path) -> bool {
        self.given.contains_key(file)
    }

    /// Whether what was `found` is of an entry, or of a list for what it gives
    /// could not be told, and not of what an agent reads in the list's folder.
    pub fn are_of(&self, found: &Finding) -> bool {
        let is_untold = || found.rule == &UNREADABLE && self.untold.contains(&found.file);
        self.holds(&found.file) || is_untold()
    }
}

impl Ties {
    /// The SHA-256 of what each entry of the plugin `file` is in gives, used
    /// by it or not.
    pub fn given_to(&self, file: &Path) -> BTreeSet<String> {
        let is_in = |given: &&Given| file.ancestors().any(|above| given.own.contains(above));
        let given = self.entries.given.values().filter(is_in);
        given.map(|given| given.sha256.clone()).collect()
    }

    /// The entries that have the file at the real path `file` used, by
    /// themselves or by what they use, and the SHA-256 of what each gives.
    pub fn entries_using(&self, file: &Path) -> BTreeMap<&Path, &str> {
        let own = self.entries.given.iter();
        let own = own.filter(|(_, given)| !given.own.is_empty());
        let own: Vec<(&Path, &Given)> = own.map(|(at, given)| (at.as_path(), given)).collect();
        let mut using = BTreeMap::new();
        if own.is_empty() {
            return using;
        }
        let mut met = HashSet::from([file]);
        let mut next = vec![file];
        while let Some(at) = next.pop() {
            for (entry, given) in &own {
                if *entry == at || at.ancestors().any(|above| given.named.contains(above)) {
                    using.insert(*entry, given.sha256.as_str());
                }
            }
            let by = self.led.get(at).into_iter().flat_map(|led| &led.by);
            next.extend(by.map(PathBuf::as_path).filter(|by| met.insert(by)));
        }
        using
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::follow::Lead;
    use super::*;

    fn run(to: &str) -> Lead {
        Lead {
            path: to.into(),
            runs: true,
            imports: false,
            script: None,
            blocked: None,
        }
    }

    #[test]
    fn what_an_entry_uses_is_told_through_all_that_leads_there() {
        let mut ties = Ties::default();
        assert!(ties.entries_using(Path::new("/p/a.sh")).is_empty());
        for (from, to) in [
            ("/m!p", "/p/a.sh"),
            ("/p/a.sh", "/p/b.sh"),
            ("/p/b.sh", "/p/a.sh"),
        ] {
            ties.tie(Path::new(from), &run(to));
        }
        ties.tie(Path::new("/p/page/x.md"), &run("/p/c.sh"));
        ties.tie(Path::new("/other!p"), &run("/p/a.sh"));
        let named = || std::iter::once(PathBuf::from("/p/page"));
        ties.entries
            .note(Path::new("/m!p"), "aa", named(), Some("/p".into()));
        ties.entries
            .note(Path::new("/other!p"), "bb", std::iter::empty(), None);
        for (file, is_used) in [
            ("/p/a.sh", true),
            ("/p/b.sh", true),
            ("/p/c.sh", true),
            ("/p/page/y.md", true),
            ("/p/d.sh", false),
        ] {
            let using = ties.entries_using(Path::new(file));
            let expected = is_used.then_some((Path::new("/m!p"), "aa"));
            assert_eq!(using, expected.into_iter().collect(), "{file}");
        }
    }

    #[test]
    fn what_several_scans_noted_of_an_entry_is_kept_together() {
        let (mut one, mut two) = (Entries::default(), Entries::default());
        let at = |path: &str| std::iter::once(PathBuf::from(path));
        one.note(Path::new("/m!p"), "aa", at("/p/1"), Some("/p".into()));
        two.note(Path::new("/m!p"), "aa", at("/p/2"), None);
        one.append(two);
        let ties = Ties {
            entries: one,
            ..Ties::default()
        };
        for file in ["/p/1", "/p/2"] {
            assert_eq!(ties.entries_using(Path::new(file)).len(), 1, "{file}");
        }
        assert!(ties.entries.holds(Path::new("/m!p")));
        assert!(!ties.entries.holds(Path::new("/m")));
    }
}
