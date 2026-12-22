//! The skin the dashboard wears, out of those there are, with its colours as
//! this terminal can show them.

use super::Skin;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::paint::Paint;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    skins: &'static [&'static Skin],
    pub(in crate::ui::dashboard) skin: &'static Skin,
    pub paint: Paint,
}

impl Look {
    pub fn new(skins: &'static [&'static Skin], skin: &'static Skin, depth: Depth) -> Self {
        Self {
            skins,
            skin,
            paint: Paint::new(&skin.tones, depth),
        }
    }

    /// The same in another skin.
    pub(in crate::ui::dashboard) fn wearing(self, skin: &'static Skin) -> Self {
        Self::new(self.skins, skin, self.paint.depth())
    }

    pub(in crate::ui::dashboard) fn skins(&self) -> &'static [&'static Skin] {
        self.skins
    }

    /// The place of the worn one among them.
    pub(in crate::ui::dashboard) fn at(&self) -> usize {
        let worn = |skin: &&Skin| *skin == self.skin;
        self.skins.iter().position(worn).unwrap_or(0)
    }
}
