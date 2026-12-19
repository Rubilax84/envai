//! Of a file that runs by itself, the part that says what runs: so a new
//! version of a dependency, which changes such files every day, is not told
//! as a command that changed. What cannot be read as its format counts whole.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;

use serde_json::{Map, Value};

use super::Role;

/// Of `package.json`, what describes the package and runs nothing.
const DESCRIBES: [&str; 9] = [
    "version",
    "description",
    "keywords",
    "author",
    "contributors",
    "license",
    "homepage",
    "bugs",
    "repository",
];
/// Of `package.json`, packages with their versions.
const PACKAGES: [&str; 4] = [
    "dependencies",
    "devDependencies",
    "optionalDependencies",
    "peerDependencies",
];
/// The same of `[project]` in `pyproject.toml`.
const OF_PROJECT: [&str; 7] = [
    "version",
    "description",
    "readme",
    "authors",
    "keywords",
    "classifiers",
    "license",
];

pub fn that_runs<'a>(file: &Path, role: Role, bytes: &'a [u8]) -> Cow<'a, [u8]> {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let part = match name.to_lowercase().as_str() {
        "package.json" => of_package(bytes),
        "pyproject.toml" => of_pyproject(bytes),
        _ if role == Role::Sources => Some(sources(bytes)),
        _ => None,
    };
    part.map_or(Cow::Borrowed(bytes), |part| Cow::Owned(part.into_bytes()))
}

fn of_package(bytes: &[u8]) -> Option<String> {
    let mut package: Map<String, Value> = serde_json::from_slice(bytes).ok()?;
    for key in DESCRIBES {
        package.remove(key);
    }
    for key in PACKAGES {
        if let Some(packages) = package.get_mut(key).and_then(Value::as_object_mut) {
            packages.retain(|_, version| !version.as_str().is_some_and(is_version));
        }
    }
    Some(Value::Object(package).to_string())
}

/// A version of the registry's package, not an address or another package.
fn is_version(text: &str) -> bool {
    !text.contains([':', '/'])
}

fn of_pyproject(bytes: &[u8]) -> Option<String> {
    let mut config: toml::Table = std::str::from_utf8(bytes).ok()?.parse().ok()?;
    if let Some(project) = config.get_mut("project").and_then(|it| it.as_table_mut()) {
        for key in OF_PROJECT {
            project.remove(key);
        }
        if let Some(packages) = project.get_mut("dependencies") {
            let packages = packages.as_array_mut()?;
            // `name @ https://...` is an address, `name>=1` a version.
            packages.retain(|it| it.as_str().is_none_or(|it| it.contains('@')));
        }
    }
    serde_json::to_string(&config).ok()
}

/// Where a lockfile's packages come from: of an address the site, of a git
/// repository or a file the whole of it, for the site is the same for all.
fn sources(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let ends = |c: char| c.is_whitespace() || "\"'`,<>(){}[]".contains(c);
    let words = text.split(ends).filter(|word| word.contains("://"));
    let found: BTreeSet<&str> = words.map(source).collect();
    found.into_iter().collect::<Vec<_>>().join("\n")
}

fn source(address: &str) -> &str {
    let (scheme, rest) = address.split_once("://").unwrap_or(("", address));
    let whole = scheme.starts_with("git") || scheme.ends_with("file") || rest.contains(".git");
    if whole {
        // The commit after `#` changes with every update.
        return address.split(['#', '?']).next().unwrap_or(address);
    }
    let site = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    &address[..address.len() - rest.len() + site]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str, text: &str) -> String {
        let role = super::super::role_of(Path::new(name)).unwrap();
        String::from_utf8(that_runs(Path::new(name), role, text.as_bytes()).into()).unwrap()
    }

    #[test]
    fn of_a_package_versions_run_nothing_and_scripts_and_addresses_do() {
        let of = |text: &str| part("package.json", text);
        let was = of(r#"{"version": "1.0.0", "scripts": {"test": "jest"},
            "dependencies": {"a": "^1.0.0"}}"#);
        let newer = of(r#"{"version": "1.1.0", "scripts": {"test": "jest"},
            "dependencies": {"a": "^2.0.0"}}"#);
        assert_eq!(was, newer);
        let script = of(r#"{"scripts": {"test": "other"}, "dependencies": {}}"#);
        assert_ne!(was, script);
        let address = of(r#"{"version": "1.0.0", "scripts": {"test": "jest"},
            "dependencies": {"a": "https://example.com/a.tgz"}}"#);
        assert_ne!(was, address);
        assert_eq!(of("{"), "{", "what is no JSON counts whole");
        assert!(of(r#"{"dependencies": ["a"]}"#).contains('a'));
    }

    #[test]
    fn of_a_python_project_versions_run_nothing_and_the_build_does() {
        let of = |text: &str| part("pyproject.toml", text);
        let was = of("[project]\nversion = \"1\"\ndependencies = [\"a>=1\"]\n");
        assert_eq!(
            was,
            of("[project]\nversion = \"2\"\ndependencies = [\"a>=2\"]\n")
        );
        assert_ne!(
            was,
            of("[project]\n[build-system]\nbackend-path = [\".\"]\n")
        );
        assert_ne!(
            was,
            of("[project]\ndependencies = [\"a @ https://example.com/a\"]\n")
        );
        assert_eq!(of("[project"), "[project");
        let odd = "[project]\ndependencies = \"a\"\n";
        assert_eq!(of(odd), odd, "a list that is none counts whole");
    }

    #[test]
    fn of_a_lockfile_only_where_packages_come_from() {
        let of = |text: &str| part("package-lock.json", text);
        let was = of(r#"{"resolved": "https://registry.example/a/-/a-1.0.0.tgz"}"#);
        assert_eq!(was, "https://registry.example");
        assert_eq!(
            was,
            of(r#"{"resolved": "https://registry.example/a/-/a-2.0.0.tgz"}"#)
        );
        assert_eq!(of("{}"), "");
        let git = |commit: &str| of(&format!("\"git+ssh://git@example.com/a/b#{commit}\""));
        assert_eq!(git("1"), "git+ssh://git@example.com/a/b");
        assert_eq!(git("1"), git("2"));
        assert_eq!(
            of("https://example.com/a/b.git"),
            "https://example.com/a/b.git"
        );
        assert_eq!(of("file:///tmp/a"), "file:///tmp/a");
        assert_eq!(of("https://example.com"), "https://example.com");
    }

    #[test]
    fn any_other_file_counts_whole() {
        assert_eq!(part("conftest.py", "import os\n"), "import os\n");
        assert_eq!(part(".github/workflows/ci.yml", "on: push"), "on: push");
    }
}
