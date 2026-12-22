//! Everything there is to set, on one page: envai's own, then the selected
//! profile's. A setting is one entry of `all`, or a `Key` of `core::config`,
//! which has its place among them by itself. What opens to change one stands
//! over the page and, once closed, leaves the person on the row it was
//! opened from.

use ratatui::crossterm::event::KeyCode;

use super::next::{Facts, Next};
use super::offer::Offer;
use super::press::step;
use super::skin_picker::SkinPicker;
use super::{Action, Mode, Quarantine, Watching, glance, groups, options};
use crate::core::config::Key;
use crate::core::profile::{Kind, Profile};

/// The key that opens them, said on the main screen.
pub(super) const KEY: char = ',';

/// Whose a setting is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    Envai,
    Profile,
}

/// A setting that is no option of `envai config`.
pub(super) struct Entry {
    section: Section,
    /// No two settings share one.
    name: &'static str,
    help: &'static str,
    applies: fn(&Facts) -> bool,
    value: fn(&Facts) -> String,
    change: fn(&Facts) -> Next,
}

static SKIN: Entry = Entry {
    section: Section::Envai,
    name: "skin",
    help: "how this screen looks",
    applies: |_| true,
    value: |facts| facts.look.skin.name.into(),
    change: |facts| Next::to(Mode::Skins(SkinPicker::of(*facts.look))),
};

static WATCH: Entry = Entry {
    section: Section::Envai,
    name: "quarantine watch",
    help: "moves dangerous instructions away before an agent reads them",
    applies: |_| true,
    value: |facts| {
        let watch = match facts.seen.quarantine.watch {
            Watching::On => "on",
            Watching::Off => "off",
            Watching::Outside => "turned off outside envai",
        };
        watch.into()
    },
    change: |facts| {
        Next::to(Mode::Watch(Quarantine::turning(
            facts.seen.quarantine.watch,
        )))
    },
};

static IDES: Entry = Entry {
    section: Section::Envai,
    name: "IDE setup",
    help: "the IDE starts the Claude of the folder it has open",
    applies: |facts| !facts.seen.ides.is_empty(),
    value: |facts| format!("not yet: {}", facts.seen.ides.join(", ")),
    change: |_| Next::act(Action::Ide),
};

static EVERYWHERE: Entry = Entry {
    section: Section::Profile,
    name: "use everywhere else",
    help: "the profile of every folder that was given no other",
    applies: |facts| selected(facts).is_some_and(|profile| profile.kind != Kind::Own),
    value: |facts| {
        let is_default = selected(facts).is_some_and(|profile| profile.is_default);
        if is_default { "yes" } else { "no" }.into()
    },
    change: |facts| match selected(facts) {
        Some(profile) if facts.rows.can_be_default() => {
            Next::act(Action::Default(profile.home.clone()))
        }
        _ => Next::default().shown(Ok(
            "It is used there already. Turn this on for another profile to change it".into(),
        )),
    },
};

static CODEGLANCE: Entry = Entry {
    section: Section::Profile,
    name: "codeglance",
    help: "a map of the code and a board for the profile's agent",
    applies: |facts| selected(facts).is_some(),
    value: |facts| {
        selected(facts)
            .map_or("", |p| glance::state(facts.seen, p))
            .into()
    },
    change: |facts| {
        let Some(profile) = selected(facts) else {
            return Next::default();
        };
        let (glance, home) = (&facts.seen.codeglance, profile.home.clone());
        if facts.lacks_agent_of(profile) {
            return Next::to(Mode::Offer(Offer::Agent(profile.agent)));
        }
        if !glance.installed {
            return Next::to(Mode::Offer(Offer::Codeglance(Some(home))));
        }
        let on = glance.on.contains(&home);
        Next::act(Action::Codeglance(home, !on))
    },
};

static GROUPS: Entry = Entry {
    section: Section::Profile,
    name: "folder groups",
    help: "folders given together to a session started in one of them",
    applies: options::are_kept,
    value: |facts| match facts.rows.groups() {
        groups if groups.is_empty() => "none".into(),
        groups => groups.into_keys().collect::<Vec<_>>().join(", "),
    },
    change: groups::listing,
};

fn selected<'a>(facts: &Facts<'a>) -> Option<&'a Profile> {
    facts.rows.current()
}

/// One row of the page.
#[derive(Clone, Copy)]
pub(super) enum Setting {
    Own(&'static Entry),
    Option(Key),
}

/// All of them, in the order they stand in.
fn all() -> impl Iterator<Item = Setting> {
    let first = [&SKIN, &WATCH, &IDES, &EVERYWHERE, &CODEGLANCE];
    let options = Key::ALL.into_iter().map(Setting::Option);
    let last = [&GROUPS].into_iter().map(Setting::Own);
    first
        .into_iter()
        .map(Setting::Own)
        .chain(options)
        .chain(last)
}

impl Setting {
    pub(super) fn section(self) -> Section {
        match self {
            Self::Own(entry) => entry.section,
            Self::Option(_) => Section::Profile,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Own(entry) => entry.name,
            Self::Option(key) => key.name(),
        }
    }

    pub(super) fn help(self) -> &'static str {
        match self {
            Self::Own(entry) => entry.help,
            Self::Option(key) => key.help(),
        }
    }

    /// What it is now, as it may stand on a screen.
    pub(super) fn value(self, facts: &Facts) -> String {
        match self {
            Self::Own(entry) => (entry.value)(facts),
            Self::Option(key) => options::shown(facts, key),
        }
    }

    fn applies(self, facts: &Facts) -> bool {
        match self {
            Self::Own(entry) => (entry.applies)(facts),
            Self::Option(_) => options::are_kept(facts),
        }
    }

    fn change(self, facts: &Facts) -> Next {
        match self {
            Self::Own(entry) => (entry.change)(facts),
            Self::Option(key) => options::change(facts, key),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The name of the row the person is on.
    on: &'static str,
    /// What was opened to change it.
    pub(super) over: Option<Box<Mode>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on: SKIN.name,
            over: None,
        }
    }
}

impl Settings {
    /// Those there are for the selected profile, and which one is selected.
    /// Where the row went away, as an IDE once set up does, it is the next one.
    pub(super) fn rows(&self, facts: &Facts) -> (Vec<Setting>, usize) {
        let before = all().take_while(|setting| setting.name() != self.on);
        let at = before.filter(|setting| setting.applies(facts)).count();
        let rows: Vec<_> = all().filter(|setting| setting.applies(facts)).collect();
        let at = at.min(rows.len().saturating_sub(1));
        (rows, at)
    }

    pub(super) fn under(self, dialog: Mode) -> Self {
        Self {
            over: Some(Box::new(dialog)),
            ..self
        }
    }

    pub(super) fn press(mut self, facts: &Facts, key: KeyCode) -> Next {
        match self.over.take() {
            Some(over) => self.going_on(step(facts, *over, key)),
            None => self.browse(facts, key).or_cleared(),
        }
    }

    fn browse(mut self, facts: &Facts, key: KeyCode) -> Next {
        let (rows, at) = self.rows(facts);
        let at = match key {
            KeyCode::Esc | KeyCode::Char('q') => return Next::default(),
            KeyCode::Up | KeyCode::Char('k') => at.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => at + 1,
            _ => at,
        };
        let setting = rows[at.min(rows.len() - 1)];
        self.on = setting.name();
        match key {
            KeyCode::Enter => self.going_on(setting.change(facts)),
            _ => Next::to(Mode::Settings(self)),
        }
    }

    /// What would go back to the main screen comes back here.
    fn going_on(self, next: Next) -> Next {
        let page = match next.mode {
            Mode::Browse => self,
            dialog => self.under(dialog),
        };
        Next {
            mode: Mode::Settings(page),
            ..next
        }
    }
}
