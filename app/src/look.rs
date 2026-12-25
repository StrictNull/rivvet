//! Colours from StrictNull's Trueline design, in light and dark, solid and as glass.

use gpui::{App, Hsla, Window, WindowAppearance, WindowBackgroundAppearance, black, rgb, white};
use lockline_engine::check::Level;
use serde::{Deserialize, Serialize};

/// What somebody has chosen for the look of the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Choices {
    pub theme: Theme,
    pub glass: bool,
    pub strength: Strength,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            theme: Theme::System,
            glass: true,
            strength: Strength::Medium,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// How much of what lies behind the panel shows through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Strength {
    Low,
    Medium,
    High,
}

impl Strength {
    /// How much the panel covers. With less than the last one, small text gets hard to read when there is something
    /// bright behind a dark panel, or something dark behind a light one. A test watches over that.
    fn cover(self) -> f32 {
        match self {
            Strength::Low => 0.90,
            Strength::Medium => 0.81,
            Strength::High => 0.72,
        }
    }
}

impl Choices {
    /// The strength, when the panel is glass. macOS has a setting for people who cannot use it.
    pub fn glass(&self) -> Option<Strength> {
        (self.glass && !crate::glass::is_unwanted()).then_some(self.strength)
    }

    pub fn background(&self) -> WindowBackgroundAppearance {
        match self.glass() {
            Some(_) => WindowBackgroundAppearance::Blurred,
            // Not opaque, because of the round corners.
            None => WindowBackgroundAppearance::Transparent,
        }
    }

    pub fn apply_theme(&self, cx: &App) {
        cx.set_window_appearance(match self.theme {
            Theme::System => None,
            Theme::Light => Some(WindowAppearance::Light),
            Theme::Dark => Some(WindowAppearance::Dark),
        });
    }

    pub fn apply(&self, window: &Window, cx: &App) {
        self.apply_theme(cx);
        window.set_background_appearance(self.background());
        crate::glass::round_corners();
    }
}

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
    pub fn of(appearance: WindowAppearance, glass: Option<Strength>) -> Look {
        let is_dark = matches!(appearance, WindowAppearance::Dark | WindowAppearance::VibrantDark);
        let color = |light: u32, dark: u32| rgb(if is_dark { dark } else { light }).into();
        let solid = Look {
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
        };
        let Some(strength) = glass else { return solid };
        // Panes and lines let the glass through. The text gets stronger, because what is behind it can be anything.
        let pane = |light: f32, dark: f32| match is_dark {
            true => white().opacity(dark),
            false => black().opacity(light),
        };
        let tint: Hsla = color(0xffffff, 0x06121a);
        Look {
            background: tint.opacity(strength.cover()),
            quiet_text: color(0x2b3c48, 0xe3eaef),
            line: pane(0.14, 0.18),
            hover: pane(0.05, 0.08),
            pressed: pane(0.09, 0.12),
            calm: pane(0.35, 0.40),
            ..solid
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
