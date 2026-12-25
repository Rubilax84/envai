//! Who may be sent which of the files a run of the watch reads. No folder
//! starts anything here, so each file goes by the word of its own folder, of
//! the profile it is read in, and of every other profile that reads it too: a
//! run reads what several share in one of them only.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::PathBuf;

use super::sweep::Watched;
use crate::core::judge_rules::{JudgeRules, Reader, Word};
use crate::core::scan::allowed::Allowed;

pub struct Shares<'a> {
    /// None where no profile says anything.
    rules: Option<JudgeRules<'a>>,
    /// The files each profile with a word of its own reads.
    held: Vec<(BTreeSet<Word>, HashSet<PathBuf>)>,
}

impl<'a> Shares<'a> {
    /// `read_by` gives every file a profile reads; asked only of one that
    /// has a word of its own.
    pub fn of(
        rules: Option<JudgeRules<'a>>,
        watched: &[Watched],
        read_by: impl Fn(&Watched) -> Vec<PathBuf>,
    ) -> Self {
        let held = rules.iter().flat_map(|rules| {
            let each = watched
                .iter()
                .map(|each| (each, rules.words_for(reader(each))));
            let bound = each.filter(|(_, words)| !words.is_empty());
            bound.map(|(each, words)| (words, read_by(each).into_iter().collect()))
        });
        let held = held.collect();
        Self { rules, held }
    }

    /// The `files` that `each` reads, by who may be sent them.
    pub fn split(&self, each: &Watched, files: &[PathBuf]) -> Vec<(Allowed, Vec<PathBuf>)> {
        let Some(rules) = &self.rules else {
            return vec![(Allowed::Anybody, files.to_vec())];
        };
        let reader = reader(each);
        let own = rules.words_for(reader);
        let mut shares: BTreeMap<Allowed, Vec<PathBuf>> = BTreeMap::new();
        for file in files {
            let allowed = match rules.words_on(reader, std::slice::from_ref(file)) {
                Ok(mut words) => {
                    words.extend(own.iter().cloned());
                    let others = self.held.iter().filter(|(_, read)| read.contains(file));
                    words.extend(others.flat_map(|(words, _)| words.iter().cloned()));
                    rules.settled(&words, reader, None)
                }
                Err(why) => Allowed::Nobody(why),
            };
            shares.entry(allowed).or_default().push(file.clone());
        }
        shares.into_iter().collect()
    }
}

fn reader(each: &Watched) -> Reader<'_> {
    Reader {
        agent: each.agent,
        profile: &each.profile,
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::paths::Paths;
    use crate::core::registry::{Record, Registry};
    use crate::core::scan::only::Only;

    fn claude(profile: &Path) -> Watched {
        Watched {
            agent: AgentKind::Claude,
            profile: profile.into(),
        }
    }

    /// Two profiles in a home of their own, the second with `judge`.
    fn two(home: &Path, judge: &str) -> (Registry, [Watched; 2]) {
        let mut registry = Registry::default();
        let profiles = [("a", "unset"), ("b", judge)].map(|(name, judge)| {
            let profile = home.join(name);
            let mut record = Record::default();
            record.config.judge = Only::typed(judge).unwrap();
            registry.profiles.insert(profile.clone(), record);
            claude(&profile)
        });
        (registry, profiles)
    }

    #[test]
    fn a_file_two_profiles_read_goes_to_nobody_either_keeps_it_from() {
        let home = Path::new("/h");
        let paths = Paths::new(home, None);
        let [own, shared, others] = ["/h/a/own.md", "/s/shared.md", "/h/b/own.md"];
        let files = |files: &[&str]| files.iter().map(PathBuf::from).collect::<Vec<_>>();
        let nothing_named = |_| None;
        let split = |judge: &str, of: usize, read: &[&str]| {
            let (registry, watched) = two(home, judge);
            let rules = JudgeRules::of(&registry, &paths, &nothing_named);
            let shares = Shares::of(rules, &watched, |each| {
                assert_eq!(each.profile, home.join("b"), "read for its word alone");
                files(&[shared, others])
            });
            shares.split(&watched[of], &files(read))
        };
        let both = [own, shared];
        assert_eq!(
            split("local", 0, &both),
            [
                (Allowed::Anybody, files(&[own])),
                (Allowed::Local, files(&[shared]))
            ]
        );
        let shut = split("off", 0, &both);
        assert_eq!(shut[0], (Allowed::Anybody, files(&[own])));
        assert!(matches!(&shut[1], (Allowed::Nobody(_), kept) if *kept == files(&[shared])));
        // Read in the one that says so.
        let said = split("local", 1, &[shared, others]);
        assert_eq!(said, [(Allowed::Local, files(&[shared, others]))]);
        let all = split("unset", 0, &both);
        assert_eq!(all, [(Allowed::Anybody, files(&both))]);
        assert_eq!(split("unset", 0, &[]), [(Allowed::Anybody, vec![])]);
        assert_eq!(split("local", 0, &[]), []);
    }

    #[test]
    fn a_file_whose_folder_cannot_be_told_goes_to_nobody() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let paths = Paths::new(&home, None);
        let stray = paths.copies_dir.join("stray/a.md");
        std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
        let (registry, watched) = two(&home, "local");
        let nothing_named = |_| None;
        let rules = JudgeRules::of(&registry, &paths, &nothing_named);
        let shares = Shares::of(rules, &watched, |_| Vec::new());
        let said = shares.split(&watched[0], &[stray]);
        assert!(matches!(said[0].0, Allowed::Nobody(_)), "{said:?}");
        // Its own word holds for a file that came since it was read, too.
        let said = shares.split(&watched[1], &[home.join("b/new.md")]);
        assert_eq!(said[0].0, Allowed::Local);
    }
}
