//! Why `terminal-notifier` last refused a notice of the watch, kept until it
//! shows one again: macOS can forbid it notices, and then each goes through
//! Script Editor with no word of why.

use std::path::Path;

use crate::core::scan;

const REFUSED: &str = "watch-notifier.json";

/// What `terminal-notifier` said the last time it was asked, if it failed.
pub fn last(config_dir: &Path) -> Option<String> {
    scan::store::load(config_dir, REFUSED)
}

/// Kept in place of what was: `None` once it showed one, or is not there.
pub fn keep(config_dir: &Path, refused: Option<&str>) -> anyhow::Result<()> {
    scan::store::save(config_dir, REFUSED, &refused)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_kept_until_a_notice_goes_through() {
        let config = tempfile::tempdir().unwrap();
        assert_eq!(last(config.path()), None, "nothing yet");
        keep(config.path(), Some("not allowed")).unwrap();
        assert_eq!(last(config.path()).as_deref(), Some("not allowed"));
        keep(config.path(), None).unwrap();
        assert_eq!(last(config.path()), None, "shown again");
    }
}
