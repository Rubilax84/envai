//! The package an MCP server's command fetches and runs each time it
//! starts (`npx`, `bunx`, `pnpm dlx`, `yarn dlx`, `npm exec`, `uvx`,
//! `pipx run`, `uv tool run`). Without an exact version, whoever publishes
//! the next version decides what runs: a rug-pull needs no change to the
//! file. A version written in the file is trusted with the file's bytes,
//! so changing it asks again.

use super::runs::assignment;
use super::shell;

/// Where a runner takes its packages from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Index {
    Npm,
    Python,
}

/// Flags of npm's runners that take a value which is no package.
const NPM_VALUED: [&str; 7] = [
    "--registry",
    "--cache",
    "--userconfig",
    "-c",
    "--call",
    "--node-options",
    "--workspace",
];
/// Flags of Python's runners that take a value which is no package.
const PYTHON_VALUED: [&str; 7] = [
    "--python",
    "-p",
    "--index",
    "--index-url",
    "--extra-index-url",
    "--default-index",
    "-i",
];

/// Each command of `commands` that runs a package with no exact version,
/// as `runner package`.
#[cfg(test)]
fn unpinned(commands: &[String]) -> Vec<String> {
    checks(commands.iter().map(String::as_str))
        .into_iter()
        .filter(|(r, _)| r.id == "unpinned-package")
        .map(|(_, s)| s)
        .collect()
}

type Notice = (&'static super::Rule, String);

pub fn checks<'a>(commands: impl Iterator<Item = &'a str>) -> Vec<Notice> {
    let mut notices = Vec::new();
    let simple = commands.flat_map(|line| shell::parse(line).commands);
    for words in simple {
        let words = words.iter().filter(|word| word.redirect.is_none());
        let words: Vec<&str> = words.map(|word| word.text.as_str()).collect();
        if let Some(named) = loose(&words, &mut notices) {
            notices.push((&super::rules::UNPINNED, named))
        }
        if notices.len() >= super::HITS * 2 {
            break;
        }
    }
    notices
}

/// The first package of `words` without an exact version.
fn loose(words: &[&str], notices: &mut Vec<Notice>) -> Option<String> {
    let start = words.iter().position(|word| {
        assignment(word).is_none() && !matches!(*word, "exec" | "env" | "command")
    })?;
    let (index, taken) = runner(&words[start..])?;
    let named = words[start..start + taken].iter().enumerate();
    let runner: Vec<&str> = named
        .map(|(n, word)| match n {
            0 => word.rsplit('/').next().unwrap_or(word),
            _ => word,
        })
        .collect();
    let packages = packages(index, &words[start + taken..]);
    notices.extend(
        packages
            .iter()
            .filter_map(|s| super::similar::package(s))
            .take(super::HITS)
            .map(|name| (&super::rules::LOOK_ALIKE, name)),
    );
    let loose = packages.into_iter().find(|spec| !pinned(index, spec))?;
    Some(format!("{} {loose}", runner.join(" ")))
}

/// Which index the program of `words` runs packages from, and how many
/// words name it.
fn runner(words: &[&str]) -> Option<(Index, usize)> {
    let program = words.first()?.rsplit('/').next()?;
    let second = words.get(1).copied();
    Some(match (program, second) {
        ("npx" | "bunx" | "pnpx", _) => (Index::Npm, 1),
        ("pnpm" | "yarn", Some("dlx")) | ("npm", Some("exec" | "x")) | ("bun", Some("x")) => {
            (Index::Npm, 2)
        }
        ("uvx", _) => (Index::Python, 1),
        ("pipx", Some("run")) => (Index::Python, 2),
        ("uv", Some("tool")) if words.get(2) == Some(&"run") => (Index::Python, 3),
        _ => return None,
    })
}

/// The packages the runner's own words name: those its flags give, else
/// the first word that is no flag.
fn packages<'a>(index: Index, words: &[&'a str]) -> Vec<&'a str> {
    let (giving, adding, valued): (&[&str], &[&str], &[&str]) = match index {
        Index::Npm => (&["--package", "-p"], &[], &NPM_VALUED),
        Index::Python => (&["--from", "--spec"], &["--with"], &PYTHON_VALUED),
    };
    let mut given = Vec::new();
    let mut added = Vec::new();
    let mut first = None;
    let mut rest = words.iter();
    while let Some(&word) = rest.next() {
        let (flag, value) = match word.split_once('=') {
            Some((flag, value)) if flag.starts_with('-') => (flag, Some(value)),
            _ => (word, None),
        };
        let mut value = || value.or_else(|| rest.next().copied());
        if giving.contains(&flag) {
            given.extend(value());
        } else if adding.contains(&flag) {
            added.extend(value());
        } else if valued.contains(&flag) {
            value();
        } else if !word.starts_with('-') {
            first = Some(word);
            break;
        }
    }
    if given.is_empty() {
        given.extend(first);
    }
    given.extend(added);
    given
}

/// Whether `spec` names one version that cannot change: an exact one, a
/// commit, or a folder of this computer.
fn pinned(index: Index, spec: &str) -> bool {
    if [".", "/", "~", "file:"]
        .iter()
        .any(|it| spec.starts_with(it))
    {
        return true;
    }
    match index {
        Index::Npm => npm_pinned(spec),
        Index::Python => python_pinned(spec),
    }
}

fn npm_pinned(spec: &str) -> bool {
    let git = ["git+", "git:", "github:", "gitlab:", "bitbucket:", "gist:"];
    let shorthand = !spec.starts_with('@') && spec.contains('/') && !spec.contains("://");
    if git.iter().any(|it| spec.starts_with(it)) || shorthand {
        return spec.rsplit_once('#').is_some_and(|(_, at)| is_commit(at));
    }
    if spec.contains("://") {
        return false;
    }
    let from = usize::from(spec.starts_with('@'));
    let version = spec[from..].split_once('@').map(|(_, version)| version);
    version.is_some_and(is_exact_semver)
}

fn python_pinned(spec: &str) -> bool {
    if let Some(url) = spec.strip_prefix("git+") {
        let url = url.split('#').next().unwrap_or(url);
        let at = url.rsplit_once('@').map(|(_, at)| at);
        return at.is_some_and(is_commit);
    }
    if spec.contains("://") {
        return false;
    }
    let version = spec
        .split_once("===")
        .or_else(|| spec.split_once("=="))
        .or_else(|| spec.split_once('@'));
    version.is_some_and(|(_, version)| is_exact_python(version.trim()))
}

/// A commit, by its hash: a branch or a tag can move.
fn is_commit(at: &str) -> bool {
    (7..=40).contains(&at.len()) && at.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `1.2.3`, with a pre-release or build after it: no range, no tag.
fn is_exact_semver(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    let number = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    parts.len() == 3 && parts.iter().all(number)
}

/// `1.2`, `2024.1.0rc1`: a version, never a range or a wildcard.
fn is_exact_python(version: &str) -> bool {
    let first = version.bytes().next().is_some_and(|b| b.is_ascii_digit());
    let allowed =
        |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'!' | b'-' | b'_');
    first && version.bytes().all(allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(command: &str) -> Vec<String> {
        unpinned(&[command.to_owned()])
    }

    #[test]
    fn a_package_with_no_exact_version_is_named_with_its_runner() {
        let loose = [
            (
                "'npx' '-y' '@modelcontextprotocol/server-x'",
                "npx @modelcontextprotocol/server-x",
            ),
            ("npx -y pkg@latest", "npx pkg@latest"),
            ("npx pkg@^1.2.0", "npx pkg@^1.2.0"),
            ("npx @a/b@1.2", "npx @a/b@1.2"),
            ("/opt/bin/bunx --bun pkg", "bunx pkg"),
            ("pnpm dlx pkg@~1.0.0", "pnpm dlx pkg@~1.0.0"),
            ("yarn dlx pkg", "yarn dlx pkg"),
            (
                "npm exec --yes --package=pkg@next -- run",
                "npm exec pkg@next",
            ),
            ("npx -p pkg@1.0.0 -p other run", "npx other"),
            ("npx --registry https://r.example pkg", "npx pkg"),
            ("npx github:user/repo", "npx github:user/repo"),
            ("npx user/repo#main", "npx user/repo#main"),
            (
                "npx https://x.example/pkg.tgz",
                "npx https://x.example/pkg.tgz",
            ),
            (
                "npx https://x.example/a@1.2.3",
                "npx https://x.example/a@1.2.3",
            ),
            ("npx -- pkg", "npx pkg"),
            (
                "uvx https://x.example/a@1.2.3",
                "uvx https://x.example/a@1.2.3",
            ),
            ("uvx mcp-server-fetch", "uvx mcp-server-fetch"),
            ("uvx mcp-server-fetch@latest", "uvx mcp-server-fetch@latest"),
            ("uvx --from 'pkg>=1.0' tool", "uvx pkg>=1.0"),
            ("uvx --python 3.12 --with extra tool==1.0", "uvx extra"),
            ("pipx run pkg==1.*", "pipx run pkg==1.*"),
            (
                "uv tool run --from=git+https://x.example/a/b tool",
                "uv tool run git+https://x.example/a/b",
            ),
            ("A='1' npx -y pkg", "npx pkg"),
            ("x; npx pkg", "npx pkg"),
        ];
        for (command, named) in loose {
            assert_eq!(of(command), [named], "{command}");
        }
    }

    #[test]
    fn an_exact_version_a_commit_or_a_local_folder_is_quiet() {
        for command in [
            "npx -y @modelcontextprotocol/server-x@1.2.3",
            "npx pkg@1.0.0-beta.1",
            "npx -p pkg@2.0.0 run",
            "npx github:user/repo#0123abcd",
            "npx git+https://x.example/a.git#0123456789abcdef0123456789abcdef01234567",
            "npx ./local",
            "npx /abs/path",
            "npx file:../pkg",
            "uvx mcp-server-fetch==2025.1.0",
            "uvx tool@1.4.0",
            "uvx --from git+https://x.example/a/b@0123abc tool",
            "pipx run --spec pkg===1.0 pkg",
            "uv tool run 'tool[extra]==1.0'",
            "node server.js",
            "npm install pkg",
            "pnpm install",
            "uv run x.py",
            "npx",
            "npx -y",
            "A=1",
        ] {
            assert!(of(command).is_empty(), "{command}: {:?}", of(command));
        }
    }

    #[test]
    fn an_exact_version_is_three_numbers() {
        assert!(is_exact_semver("1.2.3"));
        assert!(is_exact_semver("1.2.3+build.5"));
        for loose in ["1.2", "1.2.x", "^1.2.3", "latest", "1..3", ""] {
            assert!(!is_exact_semver(loose), "{loose}");
        }
        assert!(is_exact_python("2024.1.0rc1"));
        for loose in ["1.*", ">=1", "", "latest", "1.0,<2"] {
            assert!(!is_exact_python(loose), "{loose}");
        }
        assert!(is_commit("0123abc"));
        assert!(!is_commit("012345"));
        assert!(!is_commit("main"));
    }
}
