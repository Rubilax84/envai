//! What envai itself makes hold for an agent it starts, guarantee by
//! guarantee: the matrix a strict folder is measured by. Only what envai puts
//! in place counts; an agent's own sandbox, which envai neither sets nor
//! checks, is no guarantee of envai's.

use std::ffi::OsString;
use std::path::PathBuf;

use super::widened::Widened;
use super::{Loose, own};
use crate::core::config::NestConfig;
use crate::core::doors::Doors;
use crate::core::nest::Nest;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guarantee {
    /// What the agent loads as instructions is read before it starts.
    InstructionsScanned,
    /// Its reads and writes stay inside the folder and what it was given.
    FilesWalled,
    /// Its commands reach only the sites named.
    NetworkClosed,
    /// It cannot change what decides what starts outside the walls: envai's
    /// own list and trust, a profile, a repository's hooks.
    EnvaiOutOfReach,
}

impl Guarantee {
    pub const ALL: [Guarantee; 4] = [
        Guarantee::InstructionsScanned,
        Guarantee::FilesWalled,
        Guarantee::NetworkClosed,
        Guarantee::EnvaiOutOfReach,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Guarantee::InstructionsScanned => "instructions scanned",
            Guarantee::FilesWalled => "files walled",
            Guarantee::NetworkClosed => "network closed",
            Guarantee::EnvaiOutOfReach => "envai out of reach",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub guarantee: Guarantee,
    pub held: bool,
    pub why: String,
}

/// The walls envai puts around one start, where it puts any.
pub struct Walls<'a> {
    pub nest: &'a Nest,
    /// The folder's settings as the start reads them, its groups included.
    pub config: &'a NestConfig,
    widened: Widened,
}

impl<'a> Walls<'a> {
    /// Around a start with `args` that reads the settings files `project` of
    /// its project, where the settings ask for walls.
    pub fn around(
        nest: &'a Nest,
        config: &'a NestConfig,
        project: &[PathBuf],
        args: &[OsString],
    ) -> Option<Self> {
        config.confine.then(|| Self {
            nest,
            config,
            widened: Widened::of(nest, config, project, args),
        })
    }
}

/// Each guarantee for a start: `walls` where envai confines it, and the
/// doors no confined agent may have in a folder it changes.
pub fn rows(walls: Option<&Walls>, doors: &Doors) -> Vec<Row> {
    Guarantee::ALL
        .into_iter()
        .map(|guarantee| {
            let (held, why) = holds(guarantee, walls, doors);
            Row {
                guarantee,
                held,
                why,
            }
        })
        .collect()
}

/// Those that do not hold.
pub fn unheld(rows: &[Row]) -> Vec<&Row> {
    rows.iter().filter(|row| !row.held).collect()
}

/// The same in words, for a start all of them are asked of.
pub fn loose(walls: Option<&Walls>, doors: &Doors) -> Vec<Loose> {
    let rows = rows(walls, doors);
    let unheld = unheld(&rows).into_iter().map(|row| Loose {
        what: row.guarantee.name(),
        why: row.why.clone(),
    });
    unheld.collect()
}

const NO_WALLS: &str = "envai puts no walls around this start";
const ANY_SITE: &str = "allow-net is any";

fn holds(guarantee: Guarantee, walls: Option<&Walls>, doors: &Doors) -> (bool, String) {
    let unless = |open: Vec<String>, held: &str| match open.is_empty() {
        true => (true, held.to_owned()),
        false => (false, open.join("; ")),
    };
    match (guarantee, walls) {
        (Guarantee::InstructionsScanned, _) => unless(
            Vec::new(),
            "the scan reads them first and stops a start on a danger",
        ),
        (_, None) => (false, NO_WALLS.into()),
        (Guarantee::FilesWalled, Some(walls)) => unless(
            walls.widened.files.clone(),
            "confined to the folder and what allow-read, allow-edit and allow-recall give",
        ),
        (Guarantee::NetworkClosed, Some(walls)) => {
            let any = walls.config.allow_net.is_none();
            let mut open: Vec<String> = any.then(|| ANY_SITE.to_owned()).into_iter().collect();
            let widened = &walls.widened;
            open.extend(widened.sockets.iter().chain(&widened.network).cloned());
            unless(
                open,
                "only the sites allow-net names; fetch and search are off",
            )
        }
        (Guarantee::EnvaiOutOfReach, Some(walls)) => {
            let writable = own(walls.nest, walls.config).into_iter();
            let open = writable.filter_map(|dir| {
                let door = doors.in_reach(dir)?;
                Some(format!(
                    "from {} it could change {}",
                    dir.display(),
                    door.display()
                ))
            });
            unless(
                open.collect(),
                "no folder it may change holds a way out of the walls",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    fn nest(root: &str) -> Nest {
        Nest::at(Path::new(root))
    }

    fn doors() -> Doors {
        Doors::of(Path::new("/home/me/.config/envai"), std::iter::empty())
    }

    fn held(rows: &[Row], guarantee: Guarantee) -> (bool, &str) {
        let row = rows.iter().find(|row| row.guarantee == guarantee).unwrap();
        (row.held, &row.why)
    }

    fn confined(config: &NestConfig) -> Vec<Row> {
        let nest = nest("/home/me/work/app");
        rows(
            Some(&Walls {
                nest: &nest,
                config,
                widened: Widened::default(),
            }),
            &doors(),
        )
    }

    #[test]
    fn without_walls_only_the_scan_holds() {
        let rows = rows(None, &doors());
        let names: Vec<_> = unheld(&rows).iter().map(|row| row.guarantee).collect();
        assert_eq!(
            names,
            [
                Guarantee::FilesWalled,
                Guarantee::NetworkClosed,
                Guarantee::EnvaiOutOfReach
            ]
        );
        assert!(unheld(&rows).iter().all(|row| row.why == NO_WALLS));
        assert!(held(&rows, Guarantee::InstructionsScanned).0);
    }

    #[test]
    fn walls_with_named_sites_hold_everything() {
        let config = NestConfig {
            confine: true,
            allow_net: Some(vec!["example.com".into()]),
            ..NestConfig::default()
        };
        let rows = confined(&config);
        assert!(unheld(&rows).is_empty(), "{rows:?}");
        assert_eq!(rows.len(), Guarantee::ALL.len());
    }

    #[test]
    fn walls_open_to_any_site_leave_the_network() {
        let config = NestConfig {
            confine: true,
            ..NestConfig::default()
        };
        let rows = confined(&config);
        assert_eq!(
            held(&rows, Guarantee::NetworkClosed),
            (false, "allow-net is any")
        );
        assert!(held(&rows, Guarantee::FilesWalled).0);
    }

    #[test]
    fn no_sites_at_all_is_closed_too() {
        let config = NestConfig {
            confine: true,
            allow_net: Some(Vec::new()),
            ..NestConfig::default()
        };
        assert!(held(&confined(&config), Guarantee::NetworkClosed).0);
    }

    #[test]
    fn a_folder_it_may_change_above_envai_lets_it_reach_envai() {
        let config = NestConfig {
            confine: true,
            allow_edit: vec![PathBuf::from("/home/me/.config")],
            ..NestConfig::default()
        };
        assert!(!held(&confined(&config), Guarantee::EnvaiOutOfReach).0);
    }

    #[test]
    fn a_folder_it_may_change_inside_envai_lets_it_reach_envai() {
        let config = NestConfig {
            confine: true,
            allow_edit: vec![PathBuf::from("/home/me/.config/envai/scan/quarantine")],
            ..NestConfig::default()
        };
        assert!(!held(&confined(&config), Guarantee::EnvaiOutOfReach).0);
    }

    #[test]
    fn a_folder_beside_envai_keeps_it_out_of_reach() {
        let config = NestConfig {
            confine: true,
            allow_edit: vec![PathBuf::from("/home/me/.config/envai-notes")],
            ..NestConfig::default()
        };
        assert!(held(&confined(&config), Guarantee::EnvaiOutOfReach).0);
    }

    #[test]
    fn the_folder_itself_holding_envai_lets_it_reach_envai() {
        let nest = nest("/home/me/.config");
        let config = NestConfig {
            confine: true,
            ..NestConfig::default()
        };
        let rows = rows(
            Some(&Walls {
                nest: &nest,
                config: &config,
                widened: Widened::default(),
            }),
            &doors(),
        );
        assert!(!held(&rows, Guarantee::EnvaiOutOfReach).0);
    }

    #[test]
    fn what_widens_a_wall_is_said_of_that_wall_alone() {
        let nest = nest("/home/me/work/app");
        let config = NestConfig {
            confine: true,
            allow_net: Some(Vec::new()),
            ..NestConfig::default()
        };
        let of = |files: &[&str], network: &[&str], sockets: &[&str]| {
            let list = |of: &[&str]| of.iter().map(|s| s.to_string()).collect();
            let walls = Walls {
                nest: &nest,
                config: &config,
                widened: Widened {
                    files: list(files),
                    network: list(network),
                    sockets: list(sockets),
                },
            };
            rows(Some(&walls), &doors())
        };
        let files = of(&["a", "b"], &[], &[]);
        assert_eq!(held(&files, Guarantee::FilesWalled), (false, "a; b"));
        assert_eq!(unheld(&files).len(), 1);
        let network = of(&[], &["c"], &["d"]);
        assert_eq!(held(&network, Guarantee::NetworkClosed), (false, "d; c"));
        assert_eq!(unheld(&network).len(), 1);
    }

    #[test]
    fn only_a_confined_start_has_walls() {
        let nest = nest("/home/me/work/app");
        let mut config = NestConfig::default();
        assert!(Walls::around(&nest, &config, &[], &[]).is_none());
        config.confine = true;
        assert!(Walls::around(&nest, &config, &[], &[]).is_some());
    }
}
