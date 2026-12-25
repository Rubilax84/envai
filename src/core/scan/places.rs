//! Where an agent finds what it reads as instructions: single files, and
//! folders it reads whole (skills, agents, commands, rules).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::core::git::{Listed, Short};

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
    folders(cwd, home)
        .flat_map(|dir| under(dir, files, trees))
        .collect()
}

/// The folder worked in and those above it: to the home, which is not among
/// them, or to the disk's root, where it is not below the home.
pub fn folders<'a>(cwd: &'a Path, home: &'a Path) -> impl Iterator<Item = &'a Path> {
    let inside = cwd.starts_with(home);
    cwd.ancestors().take_while(move |dir| match inside {
        true => *dir != home,
        false => dir.parent().is_some(),
    })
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

const MANAGED_SETTINGS: &str = "managed-settings.json";
const MANAGED_SETTINGS_DROPPED: &str = "managed-settings.d";
const MANAGED_SERVERS: &str = "managed-mcp.json";

/// Of what an administrator sets, what makes Claude start programs whatever a
/// profile says. None of it need be there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    /// They may hold hooks, and name servers too.
    pub settings: Vec<PathBuf>,
    /// Nothing but servers.
    pub servers: PathBuf,
}

impl Managed {
    fn under(dir: &Path) -> Self {
        let settings = [MANAGED_SETTINGS, MANAGED_SETTINGS_DROPPED];
        Self {
            settings: settings.map(|name| dir.join(name)).into(),
            servers: dir.join(MANAGED_SERVERS),
        }
    }
}

pub fn managed_files() -> Managed {
    Managed::under(managed_dir())
}

/// What an administrator sets for every Claude on the computer: its
/// CLAUDE.md, settings (with what is dropped beside them) and servers.
pub fn managed() -> Vec<Place> {
    let files = ["CLAUDE.md", MANAGED_SETTINGS, MANAGED_SERVERS];
    under(managed_dir(), &files, &[MANAGED_SETTINGS_DROPPED])
}

fn managed_dir() -> &'static Path {
    Path::new(match cfg!(target_os = "macos") {
        true => "/Library/Application Support/ClaudeCode",
        false => "/etc/claude-code",
    })
}

/// The instructions an agent reads from the project's folders below `cwd`
/// as it works in them, as git lists them (committed or not, never
/// ignored); none outside a repository. A file in a folder's own `.claude`
/// skills, commands, agents or rules stands for that whole folder, read as
/// the profile's is. Why not all of them were listed, where git stopped
/// short.
pub fn below(listed: impl FnOnce(&[&str]) -> Listed) -> (Vec<Place>, Option<Short>) {
    let listed = listed(&BELOW);
    let mut places = Vec::new();
    for path in listed.paths {
        let place = match nested(&path) {
            Some(folder) => Place::Tree(folder.to_path_buf()),
            None => Place::File(path),
        };
        if !places.contains(&place) {
            places.push(place);
        }
    }
    (places, listed.short)
}

/// The `.claude` folder of skills, commands, agents or rules `path` lies
/// in, the one nearest the root.
fn nested(path: &Path) -> Option<&Path> {
    let name = |dir: &Path| {
        dir.file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
    };
    let found = path.ancestors().skip(1).filter(|dir| {
        let kind = name(dir).is_some_and(|name| NESTED.contains(&name.as_str()));
        kind && dir
            .parent()
            .and_then(name)
            .is_some_and(|name| name == ".claude")
    });
    found.last()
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
pub const BELOW: [&str; 8] = [
    "CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
    "GEMINI.md",
    // At least one folder down: the project's own are read as it starts.
    "*/**/.claude/skills/**",
    "*/**/.claude/commands/**",
    "*/**/.claude/agents/**",
    "*/**/.claude/rules/**",
];
/// The folders of a `.claude` folder below the project an agent loads.
const NESTED: [&str; 4] = ["skills", "commands", "agents", "rules"];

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
        // What starts programs is among it, by what it holds.
        let Managed { settings, servers } = managed_files();
        assert_eq!(places[1], Place::File(settings[0].clone()));
        assert_eq!(places[2], Place::File(servers));
        assert_eq!(places[3], Place::Tree(settings[1].clone()));
        assert_eq!(settings.len(), 2);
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
        let (places, short) = below(|names| {
            asked = names.to_vec().iter().map(|name| name.to_string()).collect();
            Listed {
                paths: vec!["/p/a/CLAUDE.md".into()],
                short: Some(Short::Most(1)),
            }
        });
        assert_eq!(places, [Place::File("/p/a/CLAUDE.md".into())]);
        assert_eq!(asked, BELOW);
        assert_eq!(short, Some(Short::Most(1)), "why not all, passed on");
    }

    #[test]
    fn a_file_in_a_nested_claude_folder_stands_for_that_folder_once() {
        let (places, _) = below(|_| Listed {
            paths: [
                "/p/a/.claude/skills/x/SKILL.md",
                "/p/a/.claude/skills/x/run.sh",
                "/p/a/.claude/rules/r.md",
                "/p/b/.claude/commands/s/.claude/agents/z.md",
                "/p/c/skills/y.md",
                "/p/d/.claude/settings.json/skills/q",
            ]
            .map(PathBuf::from)
            .to_vec(),
            short: None,
        });
        assert_eq!(
            places,
            [
                Place::Tree("/p/a/.claude/skills".into()),
                Place::Tree("/p/a/.claude/rules".into()),
                Place::Tree("/p/b/.claude/commands".into()),
                Place::File("/p/c/skills/y.md".into()),
                Place::File("/p/d/.claude/settings.json/skills/q".into()),
            ]
        );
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
