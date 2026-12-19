//! An MCP server that drives a browser a person uses, not one of its own:
//! attached to a running browser by its debugging port or an extension, or
//! started on a profile of theirs. What the agent reads on a page could
//! then act where the person is signed in. The command only shows that it
//! may attach, not what it finds there.

use super::exposure::{Kind, kind_of_words};
use super::shell;

/// Flags that name a running browser, as `plain` writes them. Only a
/// debugging address is named by these.
const ENDPOINTS: [&str; 4] = ["cdpendpoint", "cdpurl", "wsendpoint", "remotedebuggingport"];
/// The same, where the server is one that drives a browser: other programs
/// have flags of these names.
const OF_BROWSERS: [&str; 3] = ["extension", "browserurl", "autoconnect"];
/// Where a server is told which profile to start on.
const PROFILE: &str = "userdatadir";
/// Env of Playwright's server for the same settings.
const ENV: &str = "PLAYWRIGHT_MCP_";
/// Parts of the folders where the browsers people use keep their profiles.
const REAL_PROFILES: [&str; 8] = [
    "google/chrome",
    "google-chrome",
    "/chromium",
    "bravesoftware",
    "microsoft edge",
    "microsoft-edge",
    "firefox/profiles",
    ".mozilla/firefox",
];
/// What turns a setting off.
const OFF: [&str; 3] = ["false", "0", "no"];

/// What of each command attaches to a person's browser, as written.
pub fn checks<'a>(commands: impl Iterator<Item = &'a str>) -> Vec<String> {
    let simple = commands.flat_map(|line| shell::parse(line).commands);
    let found = simple.filter_map(|words| {
        let words: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
        attaching(&words)
    });
    found.take(super::HITS).collect()
}

fn attaching(words: &[&str]) -> Option<String> {
    let browser = kind_of_words(words) == Some(Kind::Browser);
    words.iter().enumerate().find_map(|(at, word)| {
        let (name, value) = match word.split_once('=') {
            Some((name, value)) => (name, Some(value)),
            None => (*word, None),
        };
        let name = match (name.strip_prefix("--"), name.strip_prefix(ENV)) {
            (Some(flag), _) => plain(flag),
            (None, Some(env)) if value.is_some() => plain(env),
            _ => return None,
        };
        // A flag's value may be the next word.
        let next = words.get(at + 1).filter(|next| !next.starts_with('-'));
        let value = value.or(next.copied()).unwrap_or("");
        let named =
            ENDPOINTS.contains(&name.as_str()) || browser && OF_BROWSERS.contains(&name.as_str());
        let attaches = named && !OFF.contains(&value.to_ascii_lowercase().as_str())
            || name == PROFILE && is_real_profile(value);
        // Only the setting's name: an address may hold a token.
        attaches.then(|| word.split('=').next().unwrap_or(word).to_owned())
    })
}

/// A name in small letters without its dashes: `--cdp-endpoint`,
/// `--cdpEndpoint` and `CDP_ENDPOINT` are one.
fn plain(name: &str) -> String {
    let letters = name.chars().filter(|c| !matches!(c, '-' | '_'));
    letters.map(|c| c.to_ascii_lowercase()).collect()
}

fn is_real_profile(folder: &str) -> bool {
    let folder = folder.to_lowercase();
    REAL_PROFILES.iter().any(|part| folder.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(command: &str) -> Vec<String> {
        checks(std::iter::once(command))
    }

    #[test]
    fn a_server_on_a_persons_browser_is_told_of_by_the_setting_that_says_so() {
        for (command, told) in [
            ("npx @playwright/mcp@1.0.0 --extension", "--extension"),
            (
                "npx @playwright/mcp --cdp-endpoint=http://u:p@127.0.0.1:9222",
                "--cdp-endpoint",
            ),
            (
                "npx chrome-devtools-mcp --browserUrl http://127.0.0.1:9222",
                "--browserUrl",
            ),
            ("npx chrome-devtools-mcp --autoConnect", "--autoConnect"),
            ("node drive.js --wsEndpoint ws://x", "--wsEndpoint"),
            (
                "chrome --remote-debugging-port=9222",
                "--remote-debugging-port",
            ),
            (
                "npx @playwright/mcp --user-data-dir '/Users/me/Library/Application Support/Google/Chrome'",
                "--user-data-dir",
            ),
            (
                "PLAYWRIGHT_MCP_CDP_ENDPOINT='http://x' 'npx' '@playwright/mcp'",
                "PLAYWRIGHT_MCP_CDP_ENDPOINT",
            ),
            (
                "PLAYWRIGHT_MCP_EXTENSION=true npx @playwright/mcp",
                "PLAYWRIGHT_MCP_EXTENSION",
            ),
        ] {
            assert_eq!(found(command), [told], "{command}");
        }
    }

    #[test]
    fn a_browser_of_its_own_and_another_programs_flag_are_not() {
        for command in [
            "npx @playwright/mcp",
            "npx @playwright/mcp --isolated --headless",
            "npx @playwright/mcp --user-data-dir /tmp/agent-browser",
            "npx chrome-devtools-mcp --autoConnect=false",
            "PLAYWRIGHT_MCP_EXTENSION=false npx @playwright/mcp",
            "code-index --extension ts",
            "node extension",
            "echo PLAYWRIGHT_MCP_EXTENSION",
        ] {
            assert_eq!(found(command), [""; 0], "{command}");
        }
    }
}
