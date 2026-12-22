//! What a skin has to colour, as plain data. No widget names a colour: it
//! asks `Paint` for a `Role` or for a profile's hue.

use super::colours::Rgb;

/// How many colours the profiles are told apart by.
pub(super) const HUES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Ground,
    /// The row under the selection.
    Selected,
    Text,
    Bright,
    /// Names of parts and what is secondary.
    Label,
    /// The frame of what stands over the screen, and what points at a row.
    Accent,
    /// A limit with much of it left.
    Low,
    Amber,
    Red,
    Green,
    /// The unfilled part of a gauge.
    Track,
    /// The ground of an entry that is not selected.
    Panel,
    /// The ground of a key or a heading.
    Cap,
    /// What is written on a cap.
    OnCap,
}

impl Role {
    /// In the order they are declared in.
    pub(super) const ALL: [Role; 14] = [
        Role::Ground,
        Role::Selected,
        Role::Text,
        Role::Bright,
        Role::Label,
        Role::Accent,
        Role::Low,
        Role::Amber,
        Role::Red,
        Role::Green,
        Role::Track,
        Role::Panel,
        Role::Cap,
        Role::OnCap,
    ];
}

/// What each role is painted in, the hues of the profiles, and the shade
/// behind a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Tones {
    pub ground: Rgb,
    pub selected: Rgb,
    pub text: Rgb,
    pub bright: Rgb,
    pub label: Rgb,
    pub accent: Rgb,
    pub low: Rgb,
    pub amber: Rgb,
    pub red: Rgb,
    pub green: Rgb,
    pub track: Rgb,
    pub panel: Rgb,
    pub cap: Rgb,
    pub on_cap: Rgb,
    /// By a profile's place in the list; the ninth has the first again.
    pub hues: [Rgb; HUES],
    /// What the screen behind a dialog sinks into: darker than the ground, so
    /// the dialog, drawn on the ground, stands lighter than all around it.
    pub shade: Rgb,
}

impl Tones {
    pub(super) fn of(&self, role: Role) -> Rgb {
        match role {
            Role::Ground => self.ground,
            Role::Selected => self.selected,
            Role::Text => self.text,
            Role::Bright => self.bright,
            Role::Label => self.label,
            Role::Accent => self.accent,
            Role::Low => self.low,
            Role::Amber => self.amber,
            Role::Red => self.red,
            Role::Green => self.green,
            Role::Track => self.track,
            Role::Panel => self.panel,
            Role::Cap => self.cap,
            Role::OnCap => self.on_cap,
        }
    }
}
