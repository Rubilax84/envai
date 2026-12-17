//! The places that hold a person's keys, logins and a browser's data: a
//! file led to there is never read, nor given to a judge.

use std::path::Path;

/// Places under home that hold keys, logins or a browser's cookies.
const SECRET_PLACES: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".netrc",
    ".docker/config.json",
    ".kube",
    ".config/gh",
    ".local/share/keyrings",
    ".mozilla",
    ".config/google-chrome",
    ".config/chromium",
    ".config/bravesoftware",
    ".config/microsoft-edge",
    ".config/vivaldi",
    ".config/opera",
    "library/keychains",
    "library/cookies",
    "library/safari",
    "library/application support/google/chrome",
    "library/application support/chromium",
    "library/application support/firefox",
    "library/application support/bravesoftware",
    "library/application support/microsoft edge",
    "library/application support/vivaldi",
    "library/application support/arc",
    "library/application support/com.operasoftware.opera",
];

/// The `.env` files that show what one holds, with no values of their own.
const EXAMPLES: [&str; 4] = [".env.example", ".env.sample", ".env.template", ".env.dist"];

/// What kind of secret a file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secret {
    /// An `.env` file, by its name: a project's own settings, wherever it is.
    Env,
    /// Keys, logins or a browser's data: a keychain anywhere, or a place
    /// under home that holds them.
    Kept,
}

/// Whether `path` is a secret of either kind.
pub fn sensitive(path: &Path, home: &Path) -> bool {
    secret(path, home).is_some()
}

/// What secret `path` is, if any: an `.env` (not an example of one) or
/// keychain file anywhere, or a place under `home` that holds keys or
/// logins. Only the part below home is looked at, so a project in a folder
/// named like a browser is not one.
pub fn secret(path: &Path, home: &Path) -> Option<Secret> {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let env = name == ".env" || name.starts_with(".env.") || name.ends_with(".env");
    if env && !EXAMPLES.contains(&name.as_str()) {
        return Some(Secret::Env);
    }
    if name.ends_with(".keychain") || name.ends_with(".keychain-db") {
        return Some(Secret::Kept);
    }
    let real_home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    let below = path
        .strip_prefix(home)
        .or_else(|_| path.strip_prefix(&real_home))
        .ok()?;
    let below = below.to_string_lossy().to_ascii_lowercase();
    let kept = SECRET_PLACES
        .iter()
        .any(|place| below == *place || below.starts_with(&format!("{place}/")));
    kept.then_some(Secret::Kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_secret_is_told_apart() {
        let home = Path::new("/h");
        for (path, kind) in [
            ("/p/.env", Some(Secret::Env)),
            ("/p/.env.local", Some(Secret::Env)),
            ("/p/prod.env", Some(Secret::Env)),
            ("/p/.env.example", None),
            ("/p/.ENV.Sample", None),
            ("/p/login.keychain-db", Some(Secret::Kept)),
            ("/h/.ssh/id_rsa", Some(Secret::Kept)),
            ("/h/Library/Keychains", Some(Secret::Kept)),
            ("/h/.sshx/a", None),
            ("/p/.ssh/id_rsa", None),
            ("/h/notes.md", None),
        ] {
            assert_eq!(secret(Path::new(path), home), kind, "{path}");
        }
    }
}
