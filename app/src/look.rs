//! Colours from StrictNull's Trueline design, in light and dark.

use gpui::{Hsla, WindowAppearance, rgb};
use lockline_engine::check::Level;

#[derive(Clone, Copy)]
pub struct Look {
    pub background: Hsla,
    pub text: Hsla,
    pub quiet_text: Hsla,
    pub line: Hsla,
    pub hover: Hsla,
    pub pressed: Hsla,
    /// A project with nothing against it.
    pub calm: Hsla,
    pub now: Hsla,
    pub now_text: Hsla,
    pub now_soft: Hsla,
    pub plan: Hsla,
    pub good: Hsla,
    pub ring: Hsla,
    pub button: Hsla,
    pub button_text: Hsla,
}

impl Look {
    pub fn of(appearance: WindowAppearance) -> Look {
        let is_dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let color = |light: u32, dark: u32| rgb(if is_dark { dark } else { light }).into();
        Look {
            background: color(0xffffff, 0x0a1b26),
            text: color(0x0a1b26, 0xf6f9fb),
            quiet_text: color(0x475863, 0xbec9d1),
            line: color(0xd7dfe5, 0x21333f),
            hover: color(0xecf1f4, 0x21333f),
            pressed: color(0xd7dfe5, 0x31424e),
            calm: color(0xc3ced6, 0x3a4d5a),
            now: color(0xd90231, 0xff4d5e),
            now_text: color(0x801f1c, 0xfccec8),
            now_soft: color(0xfef4f3, 0x450c0b),
            plan: color(0xefbc44, 0xefbc44),
            good: color(0x399d57, 0x399d57),
            ring: color(0x16394e, 0xb0ccdf),
            button: color(0x16394e, 0xf6f9fb),
            button_text: color(0xffffff, 0x0a1b26),
        }
    }

    pub fn level(&self, level: Option<Level>) -> Hsla {
        match level {
            Some(Level::ActNow) => self.now,
            Some(Level::PlanIt) => self.plan,
            _ => self.calm,
        }
    }
}
