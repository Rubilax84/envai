//! What everything on the screen is painted with: the tones as this terminal
//! can show them, found out once for a skin and a depth of colour and handed
//! to all that draws.

use ratatui::style::{Color, Style};

use super::colours::{Depth, Rgb, rgb_of};
use super::tones::{HUES, Role, Tones};

/// How much of a colour is left under a dialog; the rest is the shade.
const SHADED_KEEPS: u16 = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Paint {
    depth: Depth,
    /// By `Role::ALL`.
    roles: [Color; Role::ALL.len()],
    hues: [Color; HUES],
    shade: Rgb,
}

impl Paint {
    /// No colour at all, for a text that is only measured.
    pub(super) const PLAIN: Paint = Paint {
        depth: Depth::None,
        roles: [Color::Reset; Role::ALL.len()],
        hues: [Color::Reset; HUES],
        shade: (0, 0, 0),
    };

    pub(super) fn new(tones: &Tones, depth: Depth) -> Self {
        Self {
            depth,
            roles: Role::ALL.map(|role| depth.paint(tones.of(role))),
            hues: tones.hues.map(|hue| depth.paint(hue)),
            shade: tones.shade,
        }
    }

    pub(super) fn depth(&self) -> Depth {
        self.depth
    }

    pub fn role(&self, role: Role) -> Color {
        self.roles[role as usize]
    }

    /// A profile's own colour, by its place in the list.
    pub fn hue(&self, index: usize) -> Color {
        self.hues[index % self.hues.len()]
    }

    /// A colour pushed most of the way into the shade. `None` for one the
    /// terminal chooses (the first sixteen, or `NO_COLOR`): only the terminal
    /// can dim that.
    pub(super) fn shaded(&self, colour: Color) -> Option<Color> {
        let (r, g, b) = match colour {
            Color::Rgb(r, g, b) => (r, g, b),
            Color::Indexed(n) if n >= 16 => rgb_of(n),
            _ => return None,
        };
        let mix = |v: u8, shade: u8| {
            let kept = u16::from(v) * SHADED_KEEPS;
            ((kept + u16::from(shade) * (100 - SHADED_KEEPS)) / 100) as u8
        };
        let shade = self.shade;
        let sunk = (mix(r, shade.0), mix(g, shade.1), mix(b, shade.2));
        Some(self.depth.paint(sunk))
    }

    pub(super) fn accent(&self) -> Color {
        self.role(Role::Accent)
    }

    pub(super) fn straw(&self) -> Color {
        self.role(Role::Amber)
    }

    pub(super) fn moss(&self) -> Color {
        self.role(Role::Green)
    }

    pub(super) fn clay(&self) -> Color {
        self.role(Role::Red)
    }

    pub(super) fn label(&self) -> Color {
        self.role(Role::Label)
    }

    /// What every cell of the screen starts as.
    pub(super) fn ground(&self) -> Style {
        Style::new()
            .fg(self.role(Role::Text))
            .bg(self.role(Role::Ground))
    }
}

#[cfg(test)]
mod tests {
    use super::super::colours::{contrast, shown};
    use super::super::skin::SKINS;
    use super::*;

    const DEPTHS: [Depth; 2] = [Depth::True, Depth::Indexed];

    fn paint(depth: Depth) -> Paint {
        Paint::new(&SKINS[0].tones, depth)
    }

    #[test]
    fn a_role_has_its_own_tone_in_the_depth_of_the_terminal() {
        for depth in [Depth::None, Depth::Indexed, Depth::True] {
            for role in Role::ALL {
                let tone = SKINS[0].tones.of(role);
                assert_eq!(paint(depth).role(role), depth.paint(tone), "{role:?}");
            }
        }
    }

    #[test]
    fn profiles_wrap_around_the_hues() {
        let paint = paint(Depth::True);
        assert_eq!(paint.hue(1), Color::Rgb(0xf0, 0xa3, 0x5e));
        assert_eq!(paint.hue(8), paint.hue(0));
        assert_ne!(paint.hue(7), paint.hue(0));
    }

    #[test]
    fn plain_is_what_a_terminal_without_colours_gets() {
        let (plain, none) = (Paint::PLAIN, paint(Depth::None));
        assert_eq!((plain.depth, plain.roles), (none.depth, none.roles));
        assert_eq!(plain.hues, none.hues);
    }

    #[test]
    fn a_shaded_colour_keeps_its_depth_and_sinks_below_the_ground() {
        for depth in DEPTHS {
            let paint = paint(depth);
            let ground = shown(paint.role(Role::Ground));
            for role in [Role::Text, Role::Bright, Role::Label, Role::Amber] {
                let colour = paint.role(role);
                let faded = paint.shaded(colour).unwrap();
                assert_eq!(
                    matches!(faded, Color::Rgb(..)),
                    depth == Depth::True,
                    "{role:?}"
                );
                assert!(
                    contrast(shown(faded), ground) < contrast(shown(colour), ground),
                    "{role:?} in {depth:?}"
                );
            }
            // The ground itself goes darker, so the dialog is the lightest place.
            let sunk = shown(paint.shaded(paint.role(Role::Ground)).unwrap());
            assert!(
                contrast(sunk, (0, 0, 0)) < contrast(ground, (0, 0, 0)),
                "{depth:?}"
            );
        }
        let shaded = |rgb: Rgb| {
            let colour = Color::Rgb(rgb.0, rgb.1, rgb.2);
            paint(Depth::True).shaded(colour).unwrap()
        };
        assert_eq!(shaded((0xc5, 0xc8, 0xcc)), Color::Rgb(0x3b, 0x3d, 0x3f));
        assert_eq!(shaded((0x1a, 0x1d, 0x21)), Color::Rgb(0x10, 0x12, 0x15));
    }

    #[test]
    fn a_colour_the_terminal_chooses_is_not_shaded() {
        let paint = paint(Depth::Indexed);
        for colour in [
            Color::Reset,
            Color::Red,
            Color::Indexed(0),
            Color::Indexed(15),
        ] {
            assert_eq!(paint.shaded(colour), None, "{colour:?}");
        }
        assert!(paint.shaded(Color::Indexed(16)).is_some());
    }
}
