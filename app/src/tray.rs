//! The icon in the menu bar: a padlock whose body is three lines of a lock file.

use crate::store::Store;
use gpui::{App, Bounds, DisplayId, Global, Pixels, Point, point, px, size};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum Pick {
    Toggle,
    Open,
    Again,
    AtSignIn,
    Quit,
}

pub struct Tray {
    icon: TrayIcon,
    at_sign_in: CheckMenuItem,
    shown: Option<Says>,
}

impl Global for Tray {}

const SIZE: u32 = 44;

/// How much of each point the drawing covers, from the middle of a 44 point square.
fn covers(x: f32, y: f32) -> bool {
    let bars = [21.0, 27.5, 34.0].iter().any(|top| (*top..top + 4.0).contains(&y)) && (9.0..35.0).contains(&x);
    let (dx, dy) = (x - 22.0, y - 14.0);
    let ring = |distance: f32| (5.5..9.5).contains(&distance);
    let shackle = if dy < 0.0 {
        ring(dx.hypot(dy))
    } else {
        y < 21.0 && ring(dx.abs())
    };
    bars || shackle
}

fn glyph() -> Vec<u8> {
    const FINE: u32 = 4;
    let point = |at: u32, part: u32| at as f32 + (part as f32 + 0.5) / FINE as f32;
    let alpha = |x: u32, y: u32| {
        let parts = (0..FINE * FINE).filter(|part| covers(point(x, part % FINE), point(y, part / FINE)));
        (parts.count() as u32 * 255 / (FINE * FINE)) as u8
    };
    (0..SIZE * SIZE)
        .flat_map(|at| [0, 0, 0, alpha(at % SIZE, at / SIZE)])
        .collect()
}

/// Puts up the icon, and sends what somebody picks.
pub fn install(at_sign_in: bool, picks: async_channel::Sender<Pick>, cx: &mut App) -> anyhow::Result<()> {
    let menu = Menu::new();
    let at_sign_in = CheckMenuItem::with_id("sign-in", "Open at sign-in", true, at_sign_in, None);
    menu.append_items(&[
        &MenuItem::with_id("open", "Open Lockline", true, None),
        &MenuItem::with_id("again", "Look again now", true, None),
        &PredefinedMenuItem::separator(),
        &at_sign_in,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", "Quit Lockline", true, None),
    ])?;
    let icon = TrayIconBuilder::new()
        .with_icon_templated(Icon::from_rgba(glyph(), SIZE, SIZE)?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()?;
    let clicks = picks.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Down,
            ..
        } = event
        {
            let _ = clicks.try_send(Pick::Toggle);
        }
    }));
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        let _ = picks.try_send(match event.id.as_ref() {
            "open" => Pick::Open,
            "again" => Pick::Again,
            "sign-in" => Pick::AtSignIn,
            _ => Pick::Quit,
        });
    })));
    cx.set_global(Tray {
        icon,
        at_sign_in,
        shown: None,
    });
    Ok(())
}

/// What stands beside the icon.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Says {
    /// It takes the first look, and there is nothing to show yet.
    Scanning,
    /// It shows nothing until somebody does something.
    Off,
    /// The number of packages that need somebody now. Without any, the icon is alone.
    Needs(usize),
}

impl Says {
    pub fn of(store: &Store) -> Says {
        match store.shown {
            _ if store.is_first_look() => Says::Scanning,
            None => Says::Off,
            Some(_) => Says::Needs(store.needs_now()),
        }
    }
}

pub fn show(says: Says, cx: &mut App) {
    let Some(tray) = cx.try_global::<Tray>() else { return };
    if tray.shown == Some(says) {
        return;
    }
    let (title, text) = match says {
        Says::Scanning => ("Scanning".into(), "Lockline is scanning your computer".into()),
        Says::Off => (String::new(), "Lockline is off".to_string()),
        Says::Needs(0) => (String::new(), "Lockline: nothing needs you now".into()),
        Says::Needs(number) => (
            number.to_string(),
            format!("Lockline: {} to look at now", crate::store::count(number, "package")),
        ),
    };
    tray.icon.set_title(Some(title));
    let _ = tray.icon.set_tooltip(Some(text));
    cx.global_mut::<Tray>().shown = Some(says);
}

pub fn set_at_sign_in(on: bool, cx: &App) {
    if let Some(tray) = cx.try_global::<Tray>() {
        tray.at_sign_in.set_checked(on);
    }
}

/// Whether macOS has given the icon its place.
pub fn is_placed(cx: &App) -> bool {
    spot(cx).is_some()
}

/// Where the panel goes: under the middle of the icon, and inside the screen that the icon is on.
pub fn place(wide: Pixels, high: Pixels, cx: &App) -> (Option<DisplayId>, Bounds<Pixels>) {
    const GAP: f32 = 6.0;
    let found = spot(cx);
    let display = found.as_ref().map(|(display, ..)| *display);
    let (middle, top, screen) = match found {
        Some((_, spot, screen)) => (spot.x, spot.y + px(GAP), screen),
        None => {
            let screen = cx
                .primary_display()
                .map(|display| display.bounds().size)
                .unwrap_or(size(px(1280.), px(800.)));
            (screen.width, px(40.), screen)
        }
    };
    let last = (screen.width - wide - px(GAP)).max(px(GAP));
    let left = (middle - wide / 2.).clamp(px(GAP), last);
    let high = high.min(screen.height - top - px(4. * GAP));
    (display, Bounds::new(point(left, top), size(wide, high)))
}

/// The screen of the icon, the middle of the icon's lower edge from the corner of that screen, and the screen's size.
#[cfg(target_os = "macos")]
fn spot(cx: &App) -> Option<(DisplayId, Point<Pixels>, gpui::Size<Pixels>)> {
    let marker = objc2::MainThreadMarker::new()?;
    let window = cx
        .try_global::<Tray>()?
        .icon
        .ns_status_item()?
        .button(marker)?
        .window()?;
    let (icon, screen) = (window.frame(), window.screen()?.frame());
    // AppKit counts from the lower left corner.
    let x = icon.origin.x + icon.size.width / 2. - screen.origin.x;
    let y = screen.origin.y + screen.size.height - icon.origin.y;
    // Just after the start, and when there is no room for the icon, its place makes no sense.
    if !(1.0..=80.0).contains(&y) || !(0.0..=screen.size.width).contains(&x) {
        return None;
    }
    let same = |display: &DisplayId| {
        let bounds = objc2_core_graphics::CGDisplayBounds(u64::from(*display) as u32);
        bounds.origin.x == screen.origin.x && bounds.size.width == screen.size.width
    };
    let display = cx.displays().iter().map(|display| display.id()).find(same)?;
    let full = size(px(screen.size.width as f32), px(screen.size.height as f32));
    Some((display, point(px(x as f32), px(y as f32)), full))
}

#[cfg(not(target_os = "macos"))]
fn spot(_: &App) -> Option<(DisplayId, Point<Pixels>, gpui::Size<Pixels>)> {
    None
}
