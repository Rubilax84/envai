//! How the dashboard looks: `envai skin [name]`, and the skin it starts in.
//! The skins are the ones built into envai; what is kept is a name alone.

use anyhow::{Context, Result};

use super::app::App;
use crate::core::fsutil::tilde;
use crate::core::skin_choice;
use crate::core::text::printable;
use crate::ui::dashboard::{SKINS, Skin};

pub fn run(app: &App, name: Option<&str>) -> Result<()> {
    let Some(name) = name else {
        let (worn, trouble) = worn(app);
        println!("{}", listed(SKINS, worn));
        if let Some(trouble) = trouble {
            eprintln!("{trouble}");
        }
        return Ok(());
    };
    println!("{}", keep(app, asked(SKINS, name)?)?);
    Ok(())
}

/// The skin chosen before, or the first where none was; and why it is the
/// first where the file says something else. The file stays as it is.
pub fn worn(app: &App) -> (&'static Skin, Option<String>) {
    let kept = skin_choice::kept(&app.paths);
    let file = tilde(&skin_choice::file(&app.paths), app.home());
    chosen(SKINS, kept, &file)
}

/// Kept for every dashboard from its next start.
pub fn keep(app: &App, skin: &Skin) -> Result<String> {
    skin_choice::keep(&app.paths, skin.name)?;
    Ok(format!("The dashboard's skin is {}", skin.name))
}

/// The name in the file is not repeated: it could be anything.
fn chosen(
    skins: &[&'static Skin],
    kept: Result<Option<String>>,
    file: &str,
) -> (&'static Skin, Option<String>) {
    let first = skins[0];
    let trouble = match kept {
        Ok(None) => return (first, None),
        Ok(Some(name)) => match Skin::named(skins, &name) {
            Some(skin) => return (skin, None),
            None => format!("this envai has no skin of the name in {file}"),
        },
        Err(error) => format!("{error:#}"),
    };
    (first, Some(format!("{trouble}; showing {}", first.name)))
}

fn asked(skins: &[&'static Skin], name: &str) -> Result<&'static Skin> {
    Skin::named(skins, name).with_context(|| {
        let names: Vec<_> = skins.iter().map(|skin| skin.name).collect();
        let (name, names) = (printable(name), names.join(", "));
        format!("there is no skin {name}; the skins are: {names}")
    })
}

fn listed(skins: &[&Skin], worn: &Skin) -> String {
    let widest = skins.iter().map(|skin| skin.name.len()).max().unwrap_or(0);
    let lines = skins.iter().map(|skin| {
        let mark = if *skin == worn { "●" } else { " " };
        format!("{mark} {:widest$}  {}", skin.name, skin.about)
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// Over two skins, however many there are to choose from.
#[cfg(test)]
mod tests {
    use anyhow::anyhow;

    use super::*;
    use crate::ui::dashboard::BOTH;

    fn of(kept: Result<Option<&str>>) -> (&'static Skin, Option<String>) {
        chosen(BOTH, kept.map(|name| name.map(str::to_owned)), "~/skin")
    }

    #[test]
    fn the_kept_one_is_worn_and_without_a_choice_the_first() {
        assert_eq!(of(Ok(None)), (BOTH[0], None));
        for skin in BOTH {
            assert_eq!(of(Ok(Some(skin.name))), (*skin, None));
        }
    }

    #[test]
    fn the_first_is_worn_where_the_choice_means_nothing_and_that_is_said() {
        let first = BOTH[0].name;
        let (skin, said) = of(Ok(Some("neon")));
        let expected = format!("this envai has no skin of the name in ~/skin; showing {first}");
        assert_eq!((skin, said), (BOTH[0], Some(expected)));
        let (skin, said) = of(Err(anyhow!("too long").context("cannot read it")));
        let expected = format!("cannot read it: too long; showing {first}");
        assert_eq!((skin, said), (BOTH[0], Some(expected)));
    }

    #[test]
    fn only_the_worn_one_is_marked() {
        for worn in BOTH {
            let listed = listed(BOTH, worn);
            assert_eq!(listed.lines().count(), BOTH.len());
            for (line, skin) in listed.lines().zip(BOTH) {
                assert_eq!(line.starts_with('●'), skin == worn, "{line}");
                assert!(line.contains(skin.name) && line.ends_with(skin.about));
            }
        }
    }

    #[test]
    fn an_unknown_name_is_told_with_those_there_are_and_only_as_it_can_be_shown() {
        assert_eq!(asked(BOTH, BOTH[1].name).unwrap(), BOTH[1]);
        let error = asked(BOTH, "a\u{1b}[31mb").unwrap_err().to_string();
        assert!(BOTH.iter().all(|skin| error.contains(skin.name)), "{error}");
        assert!(!error.contains('\u{1b}'), "{error:?}");
    }
}
