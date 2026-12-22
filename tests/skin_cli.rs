//! `envai skin`, run as a person runs it, in a home and an envai folder of
//! its own.

mod support;

use std::fs;
use std::path::PathBuf;
use std::process::Output;

use envai::ui::dashboard::SKINS;
use support::cli::Cli;

struct Desk {
    cli: Cli,
    dir: PathBuf,
}

impl Desk {
    fn new() -> Self {
        let cli = Cli::new();
        let dir = cli.world.home.join("elsewhere");
        Self { cli, dir }
    }

    fn holding(text: &str) -> Self {
        let desk = Self::new();
        fs::create_dir_all(desk.dir.join("config")).unwrap();
        fs::write(desk.file(), text).unwrap();
        desk
    }

    fn file(&self) -> PathBuf {
        self.dir.join("config/skin")
    }

    fn kept(&self) -> Option<String> {
        fs::read_to_string(self.file()).ok()
    }

    fn skin(&self, args: &[&str]) -> Output {
        let mut command = self.cli.envai(&[&["skin"], args].concat());
        command.env("ENVAI_DIR", &self.dir).output().unwrap()
    }
}

fn text(bytes: &[u8]) -> &str {
    str::from_utf8(bytes).unwrap()
}

#[test]
fn alone_it_lists_every_skin_and_marks_the_first_where_none_was_chosen() {
    let desk = Desk::new();
    let output = desk.skin(&[]);
    assert!(output.status.success());
    let lines: Vec<_> = text(&output.stdout).lines().collect();
    assert_eq!(lines.len(), SKINS.len());
    for (n, (line, skin)) in lines.iter().zip(SKINS).enumerate() {
        assert_eq!(line.starts_with('●'), n == 0, "{line}");
        assert!(line.contains(skin.name) && line.ends_with(skin.about));
    }
    assert_eq!(text(&output.stderr), "");
    assert_eq!(desk.kept(), None, "to look is to choose nothing");
}

#[test]
fn a_chosen_one_is_kept_by_its_name_alone_and_marked() {
    for skin in SKINS {
        let desk = Desk::holding("neon");
        let output = desk.skin(&[skin.name]);
        assert!(output.status.success(), "{output:?}");
        assert!(text(&output.stdout).contains(skin.name));
        assert_eq!(desk.kept().as_deref(), Some(skin.name));
        let listed = desk.skin(&[]);
        let marked = format!("● {}", skin.name);
        assert!(text(&listed.stdout).contains(&marked), "{listed:?}");
        assert_eq!(text(&listed.stderr), "");
    }
}

#[test]
fn a_name_no_skin_has_is_an_error_that_names_them_and_changes_nothing() {
    for name in ["neon", "Classic", "", "a\u{1b}[31mb"] {
        let desk = Desk::holding(SKINS[0].name);
        let output = desk.skin(&[name]);
        assert!(!output.status.success());
        let said = text(&output.stderr);
        assert!(said.contains("there is no skin"), "{said}");
        assert!(SKINS.iter().all(|skin| said.contains(skin.name)), "{said}");
        assert!(!said.contains("\u{1b}[31mb"), "{said:?}");
        assert_eq!(desk.kept().as_deref(), Some(SKINS[0].name));
    }
}

/// What the file holds is never repeated: it could be anything.
#[test]
fn a_kept_name_this_envai_has_no_skin_for_is_told_of_and_left_as_it_is() {
    for kept in ["neon", "a\u{1b}[31mb"] {
        let desk = Desk::holding(kept);
        let output = desk.skin(&[]);
        assert!(output.status.success());
        assert!(text(&output.stdout).starts_with(&format!("● {}", SKINS[0].name)));
        let said = text(&output.stderr);
        assert!(
            said.contains("no skin of the name in ~/elsewhere/config/skin"),
            "{said}"
        );
        assert!(
            !said.contains("neon") && !said.contains('\u{1b}'),
            "{said:?}"
        );
        assert_eq!(said.lines().count(), 1);
        assert_eq!(desk.kept().as_deref(), Some(kept));
    }
}

#[test]
fn a_choice_that_cannot_be_read_or_kept_is_told_of() {
    let desk = Desk::new();
    fs::create_dir_all(desk.file().join("full")).unwrap();
    let listed = desk.skin(&[]);
    assert!(listed.status.success());
    let said = text(&listed.stderr);
    assert!(
        said.contains("cannot read") && said.contains("showing"),
        "{said}"
    );
    assert!(!desk.skin(&[SKINS[0].name]).status.success());
}
