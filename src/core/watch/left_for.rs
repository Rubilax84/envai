//! Why something dangerous stays in place, as a kind: a notice has no room
//! for the whole reason, and a reason can name a file or a folder, which no
//! notice repeats.

use super::only_readme::OnlyReadme;
use super::recheck::{CHANGED, WAITS};
use super::sweep::{JUDGED, REFERENCED};
use super::unit::{ABOVE_IS_LINK, OUTSIDE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftFor {
    /// It is a file the agent's setup rests on.
    Setup,
    /// A plugin whose README alone shows a dangerous command.
    OnlyReadme,
    /// Settings name something in it.
    Referenced,
    /// Its real path is outside the profile.
    Outside,
    /// A folder above it is a link.
    Linked,
    /// Only the judge finds it dangerous.
    Judged,
    /// It changed, and the judge is to look at it again.
    Waits,
    /// It changed, and could not be checked again.
    Changed,
    /// The system would not move it.
    Failed,
}

impl LeftFor {
    /// The kind of `why`, as a run says it; none said is the agent's setup.
    pub fn of(why: Option<&str>) -> Self {
        let Some(why) = why else {
            return Self::Setup;
        };
        // What the judge adds stands after the reason it is left for.
        let judged = why
            .strip_suffix(JUDGED)
            .map(|why| why.trim_end_matches("; "));
        match judged.unwrap_or(why) {
            "" => Self::Judged,
            OUTSIDE => Self::Outside,
            WAITS => Self::Waits,
            why if why == OnlyReadme.to_string() => Self::OnlyReadme,
            why if why.starts_with(REFERENCED) => Self::Referenced,
            why if why.starts_with(CHANGED) => Self::Changed,
            why if why.ends_with(ABOVE_IS_LINK) => Self::Linked,
            _ => Self::Failed,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::recheck::{NO_MANIFEST, NOT_TOLD_HOW, UNREAD};
    use super::super::unit::movable;
    use super::*;

    #[test]
    fn every_reason_a_run_gives_has_its_kind() {
        let readme = OnlyReadme.to_string();
        let named = format!("{REFERENCED}~/.claude/settings.json");
        let both = format!("{named}; {JUDGED}");
        for (why, kind) in [
            (None, LeftFor::Setup),
            (Some(readme.as_str()), LeftFor::OnlyReadme),
            (Some(&named), LeftFor::Referenced),
            (Some(&both), LeftFor::Referenced),
            (Some(OUTSIDE), LeftFor::Outside),
            (Some(JUDGED), LeftFor::Judged),
            (Some(WAITS), LeftFor::Waits),
            (Some(UNREAD), LeftFor::Changed),
            (Some(NO_MANIFEST), LeftFor::Changed),
            (Some(NOT_TOLD_HOW), LeftFor::Changed),
            (Some("cannot move /x: denied"), LeftFor::Failed),
        ] {
            assert_eq!(LeftFor::of(why), kind, "{why:?}");
        }
    }

    #[test]
    fn a_link_above_is_told_by_the_reason_given_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir_all(root.join("real/s")).unwrap();
        std::os::unix::fs::symlink(root.join("real"), root.join("skills")).unwrap();
        let why = movable(&root, &root.join("skills/s")).unwrap_err();
        assert_eq!(LeftFor::of(Some(&why)), LeftFor::Linked, "{why}");
        let why = movable(&root, Path::new("/elsewhere")).unwrap_err();
        assert_eq!(LeftFor::of(Some(&why)), LeftFor::Outside);
    }
}
