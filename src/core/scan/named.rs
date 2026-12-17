//! The scripts a command names: a hook's, a status line's, a server's. A
//! word of it that is a path (with a `/`, or from `~`) to a file that is
//! there is one; a program (Mach-O, ELF) is the person's own tool, never
//! read. Variables are read only where they are the home folder or the
//! project; any other makes the word no path.

use std::path::{Path, PathBuf};

use super::read;

/// Where a command's paths start from: `~` is the home folder; a path that
/// does not start at `/` is looked for in each folder of `dirs` (the
/// project, then the profile), as the agent may run it from either.
#[derive(Debug, Clone, Default)]
pub struct Bases {
    pub home: PathBuf,
    pub project: Option<PathBuf>,
    pub dirs: Vec<PathBuf>,
}

/// What breaks a command into words, besides spaces.
const BREAKS: [char; 9] = [';', '|', '&', '(', ')', '<', '>', '`', '\n'];

/// The files `command` names that are there, as real paths, once each.
pub fn scripts(command: &str, bases: &Bases) -> Vec<PathBuf> {
    let words = command.split(|c: char| c.is_whitespace() || BREAKS.contains(&c));
    let mut found: Vec<PathBuf> = Vec::new();
    for word in words {
        // Quotes join what they hold to the rest of the word, as a shell does.
        let word = word.replace(['"', '\''], "");
        let word = word
            .split_once('=')
            .map_or(word.as_str(), |(_, value)| value);
        for path in paths(word, bases) {
            let Ok(real) = path.canonicalize() else {
                continue;
            };
            if real.is_file() && !read::is_program_file(&real) && !found.contains(&real) {
                found.push(real);
            }
        }
    }
    found
}

/// Where `word` may lead, if it is a path.
fn paths(word: &str, bases: &Bases) -> Vec<PathBuf> {
    let Some(word) = expanded(word, bases) else {
        return Vec::new();
    };
    if !word.contains('/') {
        return Vec::new();
    }
    let path = PathBuf::from(&word);
    match path.is_absolute() {
        true => vec![path],
        false => bases.dirs.iter().map(|dir| dir.join(&path)).collect(),
    }
}

/// `~`, `$HOME` and `$CLAUDE_PROJECT_DIR` put in; none where another
/// variable is left.
fn expanded(word: &str, bases: &Bases) -> Option<String> {
    let home = bases.home.to_string_lossy();
    let mut word = match word.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => word.to_owned(),
    };
    for name in ["${HOME}", "$HOME"] {
        word = word.replace(name, &home);
    }
    for name in ["${CLAUDE_PROJECT_DIR}", "$CLAUDE_PROJECT_DIR"] {
        if word.contains(name) {
            let project = bases.project.as_deref().map(Path::to_string_lossy)?;
            word = word.replace(name, &project);
        }
    }
    (!word.contains('$') && !word.is_empty()).then_some(word)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    struct Here {
        _dir: tempfile::TempDir,
        root: PathBuf,
        bases: Bases,
    }

    fn here() -> Here {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for sub in ["home/.claude/hooks", "project/scripts", "profile/hooks"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        let bases = Bases {
            home: root.join("home"),
            project: Some(root.join("project")),
            dirs: vec![root.join("project"), root.join("profile")],
        };
        Here {
            _dir: dir,
            root,
            bases,
        }
    }

    fn file(path: &Path, bytes: &[u8]) -> PathBuf {
        fs::write(path, bytes).unwrap();
        path.to_path_buf()
    }

    #[test]
    fn a_path_is_found_from_home_the_project_or_the_profile() {
        let Here { _dir, root, bases } = here();
        let home = file(&root.join("home/.claude/hooks/a.sh"), b"echo\n");
        let project = file(&root.join("project/scripts/b.py"), b"print()\n");
        let profile = file(&root.join("profile/hooks/c.sh"), b"echo\n");
        let absolute = file(&root.join("d.sh"), b"echo\n");
        let command = format!(
            "bash ~/.claude/hooks/a.sh && python3 \"$CLAUDE_PROJECT_DIR\"/scripts/b.py; hooks/c.sh|X={} ${{HOME}}/.claude/hooks/a.sh",
            absolute.display()
        );
        assert_eq!(
            scripts(&command, &bases),
            [home, project, profile, absolute]
        );
    }

    #[test]
    fn what_is_no_script_is_left_out() {
        let Here { _dir, root, bases } = here();
        file(&root.join("project/x"), b"\xCF\xFA\xED\xFE program");
        file(&root.join("project/scripts/elf"), b"\x7fELF program");
        let command = "./x; scripts/elf; scripts; /dev/null; $OTHER/a.sh; bash -c 'echo'; ./gone.sh; ~other/a";
        assert!(scripts(command, &bases).is_empty());
    }

    #[test]
    fn the_project_variable_without_a_project_is_no_path() {
        let Here {
            _dir,
            root,
            mut bases,
        } = here();
        file(&root.join("project/scripts/b.sh"), b"echo\n");
        bases.project = None;
        assert!(scripts("$CLAUDE_PROJECT_DIR/scripts/b.sh", &bases).is_empty());
        let home_alone = Bases {
            home: root.join("home"),
            ..Bases::default()
        };
        file(&root.join("home/h.sh"), b"echo\n");
        assert_eq!(scripts("~ ~/h.sh", &home_alone), [root.join("home/h.sh")]);
    }

    #[test]
    fn a_script_named_twice_or_through_a_link_is_taken_once() {
        let Here { _dir, root, bases } = here();
        let real = file(&root.join("project/scripts/b.sh"), b"echo\n");
        std::os::unix::fs::symlink(&real, root.join("project/link.sh")).unwrap();
        assert_eq!(
            scripts("./link.sh scripts/b.sh scripts/b.sh", &bases),
            [real]
        );
    }
}
