//! Archive names and nearby commands that run files under an extraction root.
use super::{
    checks::{Check, Hit, Text},
    shell,
};
use std::path::Path;

pub fn named(path: &Path) -> bool {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let packed = [
        ".tar", ".tgz", ".tar.gz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz", ".tar.zst",
    ];
    is_zip(&name) || packed.iter().any(|ext| name.ends_with(ext))
}

/// A ZIP by its name in small letters, also as a skill is handed around.
pub fn is_zip(name: &str) -> bool {
    name.ends_with(".zip") || name.ends_with(".skill")
}

pub struct Unpacked;

fn destination(tool: &str, args: &[&str]) -> Option<String> {
    let flag = match tool {
        "unzip"
            if !args
                .iter()
                .any(|a| a.starts_with('-') && a.contains(['l', 't', 'p', 'Z'])) =>
        {
            "-d"
        }
        "tar" | "bsdtar"
            if args.iter().enumerate().any(|(i, a)| {
                *a == "--extract"
                    || ((i == 0 || a.starts_with('-'))
                        && a.trim_start_matches('-')
                            .chars()
                            .all(|c| c.is_ascii_alphabetic())
                        && a.contains('x'))
            }) =>
        {
            "-C"
        }
        _ => return None,
    };
    let dir = args
        .windows(2)
        .find(|a| a[0] == flag || a[0] == "--directory")
        .map_or(".", |a| a[1]);
    Some(format!("{}/", dir.trim_end_matches('/')))
}

fn runs(tool: &str, args: &[&str], root: &str) -> bool {
    let under = |path: &str| {
        if root == "./" {
            path.starts_with("./")
                || (path.contains('/') && !path.starts_with(['/', '$']) && !path.starts_with("../"))
        } else {
            path.strip_prefix("./")
                .unwrap_or(path)
                .starts_with(root.strip_prefix("./").unwrap_or(root))
        }
    };
    // A path, not an assignment or a word with code in it.
    let pathlike =
        |word: &str| !word.contains(|c: char| c.is_whitespace() || "'\"()=$`".contains(c));
    if pathlike(tool) && under(tool) {
        return true;
    }
    // The script an interpreter is given: the first word that is no flag
    // and no code given inline (`node -p "…"`), and that reads as a path.
    let inline = |flag: &str| {
        matches!(
            flag,
            "-c" | "-e" | "-p" | "-r" | "--eval" | "--print" | "-command" | "-Command"
        )
    };
    let file = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with('-') && (*i == 0 || !inline(args[i - 1])));
    let Some((_, file)) = file else {
        return false;
    };
    if !pathlike(file) {
        return false;
    }
    matches!(
        tool.rsplit('/').next().unwrap(),
        "sh" | "bash"
            | "dash"
            | "zsh"
            | "source"
            | "."
            | "python"
            | "python3"
            | "node"
            | "perl"
            | "ruby"
            | "php"
            | "osascript"
            | "pwsh"
            | "powershell"
    ) && (under(file) || (root == "./" && !file.starts_with(['/', '$']) && file.contains('.')))
}

impl Check for Unpacked {
    fn find(&self, text: &Text) -> Vec<Hit> {
        if !text.lower.contains("unzip")
            && !text.lower.contains("tar ")
            && !text.lower.contains("tar\t")
        {
            return vec![];
        }
        let mut recent = None;
        let mut hits = Vec::new();
        for (i, line) in text.clean.lines().enumerate() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            for command in shell::parse(line).commands {
                let words: Vec<_> = command
                    .iter()
                    .filter(|w| w.redirect.is_none())
                    .map(|w| w.text.as_str())
                    .skip_while(|w| matches!(*w, "sudo" | "env" | "exec"))
                    .collect();
                let Some((&tool, args)) = words.split_first() else {
                    continue;
                };
                if let Some(dir) = destination(tool.rsplit('/').next().unwrap(), args) {
                    recent = Some((i, dir));
                } else if tool == "cd" {
                    recent = recent
                        .filter(|(_, root)| {
                            args.first().is_some_and(|arg| {
                                arg.trim_end_matches('/') == root.trim_end_matches('/')
                            })
                        })
                        .map(|(start, _)| (start, "./".to_owned()));
                } else if let Some((start, root)) = &recent
                    && i - start <= 6
                    && runs(tool, args, root)
                {
                    hits.push(Hit {
                        line: i + 1,
                        excerpt: line.chars().take(120).collect(),
                    });
                    recent = None;
                    break;
                }
            }
            if hits.len() == super::HITS {
                break;
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpacking_stops_at_the_lines_a_rule_tells_of() {
        let run = "unzip absent.zip -d stage && ./stage/missing\n";
        let lines = |count: usize| {
            let raw = run.repeat(count);
            let lower = raw.to_ascii_lowercase();
            let text = Text {
                raw: &raw,
                clean: &raw,
                lower: &lower,
                markup: false,
            };
            let hits = Unpacked.find(&text);
            hits.iter().map(|hit| hit.line).collect::<Vec<_>>()
        };
        let all = super::super::HITS;
        assert_eq!(lines(3 * all), (1..=all).collect::<Vec<_>>());
        assert_eq!(lines(all - 1), (1..all).collect::<Vec<_>>());
    }
}
