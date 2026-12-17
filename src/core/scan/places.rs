//! Where an agent finds what it reads as instructions: single files, and
//! folders it reads whole (skills, agents, commands, rules).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// A file the agent reads, or a folder it reads all of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Place {
    File(PathBuf),
    Tree(PathBuf),
}

/// `files` and `trees`, named relative to `dir`.
pub fn under(dir: &Path, files: &[&str], trees: &[&str]) -> Vec<Place> {
    let files = files.iter().map(|name| Place::File(dir.join(name)));
    let trees = trees.iter().map(|name| Place::Tree(dir.join(name)));
    files.chain(trees).collect()
}

/// `files` and `trees` in `cwd` and in each folder above it, as an agent
/// reads a project's instructions and its parents': up to the home folder,
/// which is left out (what lies there is the agent's own profile), or, for
/// a folder outside the home folder, up to the root, which is left out too.
pub fn in_folders(cwd: &Path, home: &Path, files: &[&str], trees: &[&str]) -> Vec<Place> {
    let inside = cwd.starts_with(home);
    let above = |dir: &&Path| match inside {
        true => *dir != home,
        false => dir.parent().is_some(),
    };
    let folders = cwd.ancestors().take_while(above);
    folders.flat_map(|dir| under(dir, files, trees)).collect()
}

/// `files` in the folders `in_folders` leaves out: the home folder and
/// those above it for a folder inside it, else the root. Claude reads its
/// CLAUDE.md in every folder above the one it starts in.
pub fn beyond(cwd: &Path, home: &Path, files: &[&str]) -> Vec<Place> {
    let folders: Vec<&Path> = match cwd.starts_with(home) {
        true => home.ancestors().collect(),
        false => cwd.ancestors().last().into_iter().collect(),
    };
    folders
        .into_iter()
        .flat_map(|dir| under(dir, files, &[]))
        .collect()
}

/// What an administrator sets for every Claude on the computer: its
/// CLAUDE.md, settings (with what is dropped beside them) and servers.
pub fn managed() -> Vec<Place> {
    let dir = Path::new(match cfg!(target_os = "macos") {
        true => "/Library/Application Support/ClaudeCode",
        false => "/etc/claude-code",
    });
    let files = ["CLAUDE.md", "managed-settings.json", "managed-mcp.json"];
    under(dir, &files, &["managed-settings.d"])
}

/// The instructions an agent reads from the project's folders below `cwd`
/// as it works in them, as git lists them (committed or not, never
/// ignored); none outside a repository.
pub fn below(listed: impl FnOnce(&[&str]) -> Vec<PathBuf>) -> Vec<Place> {
    listed(&BELOW).into_iter().map(Place::File).collect()
}

/// What the agent's command line names beside the folder it starts in:
/// folders it works in as projects too, and places it loads.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub projects: Vec<PathBuf>,
    pub places: Vec<Place>,
}

/// The values `args` gives a flag of `flags`: `--flag value`, `--flag=value`
/// and, for a flag of one letter, `-Fvalue`; with `many`, every word after
/// it up to the next flag. Relative to `cwd`. Nothing after `--`.
pub fn given(args: &[OsString], flags: &[&str], many: bool, cwd: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut taking = false;
    for arg in args {
        let Some(arg) = arg.to_str() else {
            taking = false;
            continue;
        };
        if arg == "--" {
            break;
        }
        if arg.starts_with('-') {
            taking = false;
            for flag in flags {
                let short = flag.len() == 2;
                match arg.strip_prefix(flag) {
                    Some("") => taking = true,
                    Some(rest) if rest.starts_with('=') => found.push(cwd.join(&rest[1..])),
                    Some(rest) if short => found.push(cwd.join(rest)),
                    _ => {}
                }
            }
            continue;
        }
        if taking {
            found.push(cwd.join(arg));
            taking = many;
        }
    }
    found
}

/// What an agent reads in a folder of the project when it works there.
pub const BELOW: [&str; 4] = ["CLAUDE.md", "CLAUDE.local.md", "AGENTS.md", "GEMINI.md"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beyond_the_folders_read_up_to_home_lie_home_and_above_or_the_root() {
        let places = beyond(Path::new("/u/me/work/app"), Path::new("/u/me"), &["A.md"]);
        assert_eq!(dirs(&places), ["/u/me", "/u", "/"]);
        let places = beyond(Path::new("/opt/p"), Path::new("/u/me"), &["A.md", "B.md"]);
        assert_eq!(
            places,
            [Place::File("/A.md".into()), Place::File("/B.md".into())]
        );
        let mut all = in_folders(Path::new("/u/me/w"), Path::new("/u/me"), &["A.md"], &[]);
        all.extend(beyond(Path::new("/u/me/w"), Path::new("/u/me"), &["A.md"]));
        assert_eq!(
            dirs(&all),
            ["/u/me/w", "/u/me", "/u", "/"],
            "every folder once"
        );
    }

    #[test]
    fn what_an_administrator_sets_is_read() {
        let places = managed();
        let names: Vec<_> = places
            .iter()
            .map(|place| match place {
                Place::File(path) | Place::Tree(path) => {
                    path.file_name().unwrap().to_str().unwrap()
                }
            })
            .collect();
        assert_eq!(
            names,
            [
                "CLAUDE.md",
                "managed-settings.json",
                "managed-mcp.json",
                "managed-settings.d"
            ]
        );
        assert!(matches!(&places[3], Place::Tree(_)));
    }

    fn words(line: &str) -> Vec<OsString> {
        line.split(' ').map(OsString::from).collect()
    }

    #[test]
    fn a_flag_gives_the_word_after_it_or_after_its_equals_sign() {
        let cwd = Path::new("/p");
        let args = words("-p hi --cd a --cd=/b -Cc -C d --cdx e -- --cd f");
        let found = given(&args, &["-C", "--cd"], false, cwd);
        let want: Vec<PathBuf> = ["/p/a", "/b", "/p/c", "/p/d"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(found, want);
    }

    #[test]
    fn a_flag_of_many_takes_every_word_up_to_the_next_flag() {
        let cwd = Path::new("/p");
        let args = words("--add-dir a /b --model x c --add-dir=d prompt");
        let found = given(&args, &["--add-dir"], true, cwd);
        let want: Vec<PathBuf> = ["/p/a", "/b", "/p/d"].iter().map(PathBuf::from).collect();
        assert_eq!(found, want);
        let once = given(
            &words("--settings s.json prompt"),
            &["--settings"],
            false,
            cwd,
        );
        assert_eq!(once, [PathBuf::from("/p/s.json")]);
        assert!(given(&words("--settings"), &["--settings"], false, cwd).is_empty());
    }

    #[test]
    fn the_files_below_are_those_listed_by_their_names() {
        let mut asked = Vec::new();
        let places = below(|names| {
            asked = names.to_vec().iter().map(|name| name.to_string()).collect();
            vec!["/p/a/CLAUDE.md".into()]
        });
        assert_eq!(places, [Place::File("/p/a/CLAUDE.md".into())]);
        assert_eq!(asked, BELOW);
    }

    fn dirs(places: &[Place]) -> Vec<String> {
        let dir = |place: &Place| match place {
            Place::File(path) | Place::Tree(path) => path.parent().unwrap().display().to_string(),
        };
        places.iter().map(dir).collect()
    }

    #[test]
    fn a_folder_in_the_home_folder_is_read_up_to_it_but_not_the_home_folder_itself() {
        let places = in_folders(
            Path::new("/u/me/work/app"),
            Path::new("/u/me"),
            &["A.md"],
            &[],
        );
        assert_eq!(dirs(&places), ["/u/me/work/app", "/u/me/work"]);
        assert_eq!(places[0], Place::File("/u/me/work/app/A.md".into()));
    }

    #[test]
    fn the_home_folder_itself_gives_nothing() {
        let places = in_folders(Path::new("/u/me"), Path::new("/u/me"), &["A.md"], &["t"]);
        assert!(places.is_empty(), "{places:?}");
    }

    #[test]
    fn a_folder_outside_the_home_folder_is_read_up_to_the_root_but_not_the_root() {
        let places = in_folders(Path::new("/opt/p/x"), Path::new("/u/me"), &[], &["t"]);
        assert_eq!(dirs(&places), ["/opt/p/x", "/opt/p", "/opt"]);
        assert_eq!(places[2], Place::Tree("/opt/t".into()));
    }

    #[test]
    fn a_home_folder_of_the_same_prefix_is_not_the_home_folder() {
        let places = in_folders(Path::new("/u/meow/a"), Path::new("/u/me"), &["A.md"], &[]);
        assert_eq!(dirs(&places), ["/u/meow/a", "/u/meow", "/u"]);
    }

    #[test]
    fn files_come_before_trees_in_each_folder() {
        let places = under(Path::new("/p"), &["A.md"], &["skills"]);
        assert_eq!(
            places,
            [
                Place::File("/p/A.md".into()),
                Place::Tree("/p/skills".into())
            ]
        );
    }
}
