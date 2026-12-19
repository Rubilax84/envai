//! Tells a person which files of a project that run by themselves changed
//! since an agent last started there.

use std::io::IsTerminal;
use std::path::Path;

use super::app::App;
use crate::core::git;
use crate::core::scan::autorun::{self, Now};
use crate::ui::autorun as said;

/// The most files told of in one project.
const MOST: usize = 1000;

/// The project `cwd` lies in, so that a start in a folder of it sees the
/// tests above too. A repository that holds the home folder is no project:
/// git would go through all of it.
fn project<'a>(cwd: &'a Path, home: &Path) -> &'a Path {
    let root = git::root_of(cwd);
    root.filter(|root| !home.starts_with(root)).unwrap_or(cwd)
}

fn now(app: &App, cwd: &Path) -> Now {
    let project = project(cwd, app.home());
    autorun::now(project, |names| {
        git::listed_by_name(project, names, MOST, std::env::vars_os())
    })
}

/// Before a start, and after an agent envai comes back from: what changed,
/// once, and whether anything was told. Kept only where a person could
/// read it.
pub fn tell(app: &App, cwd: &Path) -> bool {
    if !std::io::stderr().is_terminal() {
        return false;
    }
    let now = now(app, cwd);
    let config_dir = &app.paths.config_dir;
    let line = said::at_start(&now.since(config_dir));
    if let Some(line) = &line {
        eprintln!("{line}");
    }
    // Where it cannot be kept it is told again: no harm.
    let _ = now.keep(config_dir);
    line.is_some()
}

/// For `envai scan`: the same, all of it, and nothing kept.
pub fn listing(app: &App, cwd: &Path) -> String {
    let now = now(app, cwd);
    said::listing(&now.since(&app.paths.config_dir), now.short.as_ref())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_folder_of_a_project_is_seen_as_the_project_but_a_home_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let home = &dir.path().join("home");
        let app = home.join("app");
        let inside = app.join("src");
        fs::create_dir_all(&inside).unwrap();
        assert_eq!(project(&inside, home), inside, "in no repository");
        fs::create_dir(home.join(".git")).unwrap();
        assert_eq!(project(&inside, home), inside, "the home is one");
        fs::remove_dir(home.join(".git")).unwrap();
        fs::create_dir(dir.path().join(".git")).unwrap();
        assert_eq!(project(&inside, home), inside, "one above the home");
        fs::create_dir(app.join(".git")).unwrap();
        assert_eq!(project(&inside, home), app);
    }
}
