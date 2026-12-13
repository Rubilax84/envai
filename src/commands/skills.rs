//! The skills a profile gets with codeglance: envai's own, and the one
//! codeglance prints. This is the words and the profiles; what lies in a
//! skills folder, and what may be written there, is `core::skill`'s. Nothing
//! here fails a switch: what was left undone is said after the rest.

use std::path::{Path, PathBuf};

use super::app::App;
use crate::core::codeglance::{self, NAME as CODEGLANCE};
use crate::core::fsutil::tilde;
use crate::core::profile::Profile;
use crate::core::skill::{self, Done, State, Why};

/// envai's own skill: this repository's file, so a release carries it.
pub const ENVAI: &str = include_str!("../../skills/envai/SKILL.md");
/// The name of envai's skill, as its front matter says.
const ENVAI_NAME: &str = "envai";

/// Said where codeglance has no skill to give.
const NO_SKILL: &str = ". codeglance gave no skill (an older one has none), so only envai's \
                       was installed";

/// The skills folder of the profile's agent.
pub fn root(app: &App, profile: &Profile) -> PathBuf {
    skill::root_of(profile.agent, &profile.home, app.home())
}

/// Both skills in the profile's folder, from `on`. What was left as it was,
/// and why, follows as clauses of the sentence the switch prints.
pub fn put(app: &App, profile: &Profile, program: &Path) -> String {
    let (root, home) = (root(app, profile), app.home());
    let mut said = clause(
        home,
        &root,
        ENVAI_NAME,
        skill::install(&root, ENVAI_NAME, ENVAI),
    );
    match codeglance::skill(program) {
        Some(text) => {
            said += &clause(
                home,
                &root,
                CODEGLANCE,
                skill::install(&root, CODEGLANCE, &text),
            )
        }
        None => said += NO_SKILL,
    }
    said
}

/// Both skills out of the profile's folder, as `off` leaves it.
pub fn take_out(app: &App, profile: &Profile) -> String {
    let (root, home) = (root(app, profile), app.home());
    [ENVAI_NAME, CODEGLANCE]
        .into_iter()
        .map(|name| clause(home, &root, name, skill::remove(&root, name)))
        .collect()
}

/// codeglance's skill, `text`, again in each of `roots`: the copies follow
/// the program just installed. Each thing left alone is said once.
pub fn renew(home: &Path, roots: impl Iterator<Item = PathBuf>, text: &str) -> String {
    let mut said: Vec<String> = Vec::new();
    for root in roots {
        let one = clause(
            home,
            &root,
            CODEGLANCE,
            skill::install(&root, CODEGLANCE, text),
        );
        if !one.is_empty() && !said.contains(&one) {
            said.push(one);
        }
    }
    said.concat()
}

/// What the list says of a profile's skills: only that one is older or
/// missing. `today` is what codeglance's program gives now; with none, only
/// envai's is judged. A skill that is somebody's is not spoken of.
pub fn listed(app: &App, profile: &Profile, today: Option<&str>) -> String {
    let root = root(app, profile);
    let states = [
        Some(skill::state(&root, ENVAI_NAME, ENVAI)),
        today.map(|text| skill::state(&root, CODEGLANCE, text)),
    ];
    match states.into_iter().flatten().any(wants_writing) {
        true => format!(
            "; skills older or missing: envai codeglance on {}",
            profile.name
        ),
        false => String::new(),
    }
}

fn wants_writing(state: State) -> bool {
    matches!(state, State::Older | State::Missing)
}

/// What a switch says of one skill: nothing where it went well.
fn clause(home: &Path, root: &Path, name: &str, done: Done) -> String {
    let file = tilde(&skill::file_of(root, name), home);
    match done {
        Done::Written | Done::Current | Done::Removed | Done::Absent => String::new(),
        Done::Kept(Why::Linked(link)) => {
            format!(
                ". {} is a link, so it was left as it is",
                tilde(&link, home)
            )
        }
        Done::Kept(Why::Edited) => format!(". {file} was changed by hand, so it was left as it is"),
        Done::Kept(Why::Theirs) => format!(". {file} is not envai's, so it was left as it is"),
        Done::Failed(why) => format!(". {file} was left as it is: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envais_own_skill_is_one_the_checks_take() {
        assert!(skill::checked(ENVAI_NAME, ENVAI.as_bytes()).is_some());
    }

    #[test]
    fn every_way_a_skill_is_left_alone_has_its_own_words() {
        let home = Path::new("/h");
        let root = Path::new("/h/skills");
        let said = |done| clause(home, root, "x", done);
        for done in [Done::Written, Done::Current, Done::Removed, Done::Absent] {
            assert_eq!(said(done), "");
        }
        assert_eq!(
            said(Done::Kept(Why::Linked("/h/skills".into()))),
            ". ~/skills is a link, so it was left as it is"
        );
        assert_eq!(
            said(Done::Kept(Why::Edited)),
            ". ~/skills/x/SKILL.md was changed by hand, so it was left as it is"
        );
        assert_eq!(
            said(Done::Kept(Why::Theirs)),
            ". ~/skills/x/SKILL.md is not envai's, so it was left as it is"
        );
        assert_eq!(
            said(Done::Failed("no room".into())),
            ". ~/skills/x/SKILL.md was left as it is: no room"
        );
    }

    #[test]
    fn a_skill_is_renewed_in_each_root_and_what_is_kept_is_said_once() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        let (old, mine, link) = (home.join("a"), home.join("b"), home.join("c"));
        skill::install(&old, CODEGLANCE, "---\nname: codeglance\n---\nold\n");
        std::fs::create_dir_all(mine.join(CODEGLANCE)).unwrap();
        std::fs::write(mine.join(CODEGLANCE).join("SKILL.md"), "mine").unwrap();
        std::fs::create_dir_all(home.join("real")).unwrap();
        std::os::unix::fs::symlink(home.join("real"), &link).unwrap();
        let text = "---\nname: codeglance\n---\nnew\n";
        let roots = [old.clone(), mine.clone(), mine.clone(), link.clone()];
        let said = renew(home, roots.into_iter(), text);
        assert_eq!(
            std::fs::read_to_string(old.join("codeglance/SKILL.md")).unwrap(),
            text
        );
        assert_eq!(
            said,
            ". ~/b/codeglance/SKILL.md is not envai's, so it was left as it is\
             . ~/c is a link, so it was left as it is"
        );
    }

    #[test]
    fn only_an_older_or_a_missing_skill_wants_writing() {
        assert!(wants_writing(State::Older) && wants_writing(State::Missing));
        assert!(!wants_writing(State::Current) && !wants_writing(State::Kept));
    }
}
