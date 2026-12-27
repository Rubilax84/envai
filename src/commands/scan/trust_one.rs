//! `envai scan --trust <file>`: one file, or one entry of a marketplace's
//! list, as it is now, shown and asked of a person at the terminal: an agent
//! that runs envai has no terminal to answer from.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use super::super::app::App;
use super::super::ask::a_person;
use super::all_read;
use super::judging::Starting;
use super::trust_folder::{is_same, reading, trust_folder};
use crate::core::scan::{self, Finding, Gave, Trusted, opinion};
use crate::ui::scan as said;

/// What a person is asked of: by the name it is trusted by, and as it is.
struct Named {
    file: PathBuf,
    sha256: String,
    found: Vec<Finding>,
}

impl Named {
    /// Takes what of `found` is of it, each once, as several agents may find
    /// the same; false where it was read as something else than it is now.
    fn takes(&mut self, found: Vec<Finding>) -> bool {
        for it in found.into_iter().filter(|it| it.file == self.file) {
            if it.sha256.as_ref() != Some(&self.sha256) {
                return false;
            }
            if !self.found.iter().any(|known| is_same(known, &it)) {
                self.found.push(it);
            }
        }
        true
    }
}

pub fn trust_files(app: &App, files: &[PathBuf]) -> Result<()> {
    a_person(said::NOT_A_PERSON)?;
    for file in files {
        let file = app.cwd.join(file);
        if file.is_dir() {
            trust_folder(app, &file)?;
            continue;
        }
        // What marketplaces give is taken before anything is shown.
        match scan::entry_named(&file) {
            None => {
                let named = of_file(app, &file)?;
                let gave = Gave::now([named.file.as_path()]);
                trust(app, named, gave)?;
            }
            Some(Ok((file, sha256))) => match of_entry(app, &file, sha256)? {
                Some(named) => trust(app, named, Gave::default())?,
                None => println!("{}", said::nothing_stops(&file, false, app.home())),
            },
            Some(Err(list)) => bail!(said::no_one_entry(&file, &list, app.home())),
        }
    }
    Ok(())
}

fn of_file(app: &App, file: &Path) -> Result<Named> {
    let real = file
        .canonicalize()
        .with_context(|| format!("cannot find {}", scan::escaped(&file.to_string_lossy())))?;
    if !real.is_file() {
        bail!("{} is not a file", scan::escaped(&real.to_string_lossy()))
    }
    let (mut found, sha256) = scan::scan_one(&real);
    let Some(sha256) = sha256 else {
        let why = found
            .first()
            .map_or("cannot be read", |found| found.excerpt.as_str());
        bail!("{} {why}", scan::escaped(&real.to_string_lossy()))
    };
    found.extend(opinion::cached(&real, &sha256, &app.paths.config_dir));
    Ok(Named {
        file: real,
        sha256,
        found,
    })
}

/// The entry told of as `file`, as the agents read it with the versions they
/// have of its plugin; none where no agent reads it.
fn of_entry(app: &App, file: &Path, sha256: String) -> Result<Option<Named>> {
    let mut named = Named {
        file: file.to_path_buf(),
        sha256,
        found: Vec::new(),
    };
    let mut is_read = false;
    for (agent, profile) in reading(app)? {
        let starting = Starting {
            agent,
            profile: &profile.home,
            cwd: &app.cwd,
            args: &[],
        };
        let report = all_read(app, &starting);
        is_read |= report.ties.entries.holds(file);
        if !named.takes(report.findings) {
            bail!(said::changed_meanwhile(file, app.home()))
        }
    }
    Ok(is_read.then_some(named))
}

/// Shows what was found, asks, and trusts it as it was shown.
fn trust(app: &App, named: Named, gave: Gave) -> Result<()> {
    let home = app.home();
    let Named {
        file,
        sha256,
        found,
    } = named;
    match found.is_empty() {
        true => println!("{}", said::nothing_in(&file, home)),
        false => {
            let found: Vec<&Finding> = found.iter().collect();
            println!("{}", said::of_file(&found, home).join("\n"));
        }
    }
    let trusted = cliclack::confirm(said::question(&file, home))
        .initial_value(false)
        .interact()?;
    if !trusted {
        println!("{}", said::untouched(&file, home));
        return Ok(());
    }
    // What is packed in an archive is told of by a name of its own.
    let packed = found.into_iter().filter(|it| it.file != file);
    let packed = packed.filter_map(|it| Some((it.file, it.sha256?)));
    let files: Vec<_> = packed.chain([(file.clone(), sha256)]).collect();
    Trusted::trust_for(&app.paths.config_dir, &files, || gave, || Ok(()))?;
    println!("{}", said::trusted(&file, home));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::scan::{STOPPED, UNREADABLE};

    #[test]
    fn what_several_agents_find_is_shown_once_and_only_as_it_is_now() {
        let of = |file: &str, sha256: &str, rule| Finding {
            file: file.into(),
            line: 0,
            rule,
            excerpt: String::new(),
            sha256: Some(sha256.into()),
        };
        let mut named = Named {
            file: "/m!p".into(),
            sha256: "aa".into(),
            found: Vec::new(),
        };
        let one = || of("/m!p", "aa", &STOPPED);
        assert!(named.takes(vec![one(), of("/m!q", "bb", &STOPPED)]));
        assert!(named.takes(vec![one(), of("/m!p", "aa", &UNREADABLE)]));
        let rules = named.found.iter().map(|it| it.rule.id);
        assert_eq!(rules.collect::<Vec<_>>(), [STOPPED.id, UNREADABLE.id]);
        assert!(!named.takes(vec![of("/m!p", "bb", &STOPPED)]), "changed");
    }
}
