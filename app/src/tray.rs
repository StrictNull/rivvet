//! The icon in the menu bar: a ring, like a rivet seen from above. It pulses when something needs somebody now.

use crate::store::Store;
use gpui::{App, Bounds, DisplayId, Global, Pixels, Point, Task, point, px, size};
use std::f32::consts::TAU;
use std::time::Duration;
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
    movement: Option<Task<()>>,
}

impl Global for Tray {}

const SIZE: u32 = 44;
/// The ring, from its middle to the middle of its line, and how wide the line is.
const RADIUS: f32 = 12.0;
const LINE: f32 = 5.0;

/// What the ring looks like. The number says how far it has turned, from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Calm,
    Faint,
    Turning(f32),
    /// Something needs somebody. The wave comes on top of it.
    Dotted,
}

/// How dark one point is. The ring has its middle in the middle of a square of 44 points, which is 22 on the screen.
fn shade(face: Face, x: f32, y: f32) -> f32 {
    let away = x.hypot(y);
    // Half a point on each side gives a soft edge.
    let ring = |radius: f32, wide: f32| (wide / 2. + 0.5 - (away - radius).abs()).clamp(0., 1.);
    let dot = |radius: f32| (radius + 0.5 - away).clamp(0., 1.);
    match face {
        Face::Calm => ring(RADIUS, LINE),
        Face::Faint => ring(RADIUS, LINE) * 0.4,
        Face::Turning(part) => {
            let behind = (part - y.atan2(x) / TAU).rem_euclid(1.);
            // The front is dark, and the tail behind it fades.
            ring(RADIUS, LINE) * (1. - behind * 1.4).clamp(0.2, 1.)
        }
        Face::Dotted => ring(RADIUS, LINE).max(dot(5.)),
    }
}

pub fn drawing(face: Face) -> Vec<u8> {
    let middle = |at: u32| at as f32 + 0.5 - SIZE as f32 / 2.;
    (0..SIZE * SIZE)
        .flat_map(|at| {
            let shade = shade(face, middle(at % SIZE), middle(at / SIZE));
            [0, 0, 0, (shade * 255.).round() as u8]
        })
        .collect()
}

/// The pictures to show, and whether a wave goes out from the ring.
fn film(says: Says, is_still: bool) -> (Vec<Face>, bool) {
    match says {
        Says::Off => (vec![Face::Faint], false),
        Says::Needs(0) => (vec![Face::Calm], false),
        Says::Needs(_) => (vec![Face::Dotted], !is_still),
        Says::Scanning if is_still => (vec![Face::Calm], false),
        Says::Scanning => (
            (0..20u8).map(|step| Face::Turning(f32::from(step) / 20.)).collect(),
            false,
        ),
    }
}

const FRAME: Duration = Duration::from_millis(50);

/// Shows the pictures again and again, for as long as somebody keeps the task.
fn play(says: Says, cx: &mut App) -> Option<Task<()>> {
    let (faces, beats) = film(says, cx.reduce_motion());
    let icons: Vec<Icon> = faces
        .iter()
        .filter_map(|face| Icon::from_rgba(drawing(*face), SIZE, SIZE).ok())
        .collect();
    let put = |icon: &Icon, cx: &mut App| {
        if let Some(tray) = cx.try_global::<Tray>() {
            let _ = tray.icon.set_icon_templated(Some(icon.clone()));
        }
    };
    put(icons.first()?, cx);
    if beats {
        return pulse(cx);
    }
    if icons.len() == 1 {
        return None;
    }
    Some(cx.spawn(async move |cx| {
        loop {
            for icon in &icons {
                cx.update(|cx| put(icon, cx));
                cx.background_executor().timer(FRAME).await;
            }
        }
    }))
}

/// A red ring on top of the icon, that lights up, grows and fades. To change the picture of the icon for every step would
/// take a tenth of a processor core all day, because macOS copies the icon for every screen each time. An animation of
/// macOS itself takes as much, because it draws at the full speed of the screen.
#[cfg(target_os = "macos")]
struct Wave(objc2::rc::Retained<objc2_quartz_core::CALayer>);

#[cfg(target_os = "macos")]
impl Wave {
    fn on(tray: &TrayIcon) -> Option<Wave> {
        use objc2_core_foundation::{CGPoint, CGRect, CGSize};
        let button = tray.ns_status_item()?.button(objc2::MainThreadMarker::new()?)?;
        let spot = button.cell()?.imageRectForBounds(button.bounds());
        button.setWantsLayer(true);
        let scale = spot.size.width / f64::from(SIZE);
        let (wide, line) = (2. * f64::from(RADIUS + LINE / 2.) * scale, f64::from(LINE) * scale);
        let layer = objc2_quartz_core::CALayer::new();
        layer.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(wide, wide)));
        layer.setPosition(CGPoint::new(
            spot.origin.x + spot.size.width / 2.,
            spot.origin.y + spot.size.height / 2.,
        ));
        layer.setCornerRadius(wide / 2.);
        layer.setBorderWidth(line);
        layer.setBorderColor(Some(&objc2_core_graphics::CGColor::new_srgb(1., 0.3, 0.37, 1.)));
        layer.setOpacity(0.);
        button.layer()?.addSublayer(&layer);
        Some(Wave(layer))
    }

    fn put(&self, size: f64, opacity: f32) {
        use objc2_quartz_core::CATransaction;
        CATransaction::begin();
        // Without this macOS adds a movement of its own, at the full speed of the screen.
        CATransaction::setDisableActions(true);
        self.0.setAffineTransform(objc2_core_foundation::CGAffineTransform {
            a: size,
            b: 0.,
            c: 0.,
            d: size,
            tx: 0.,
            ty: 0.,
        });
        self.0.setOpacity(opacity);
        CATransaction::commit();
    }
}

#[cfg(target_os = "macos")]
impl Drop for Wave {
    fn drop(&mut self) {
        self.0.removeFromSuperlayer();
    }
}

/// One beat: the size and the opacity of the wave in each step. It lights up in 5 steps, and grows and fades in 20.
#[cfg(target_os = "macos")]
fn beat() -> impl Iterator<Item = (f64, f32)> {
    let light = (1..=5u8).map(|step| (1., f32::from(step) / 5.));
    let grow = (1..=20u8).map(|step| {
        let left = 1. - f32::from(step) / 20.;
        // Quick at first, and slower towards the end.
        (1. + 0.6 * f64::from(1. - left * left), left * left)
    });
    light.chain(grow)
}

/// It goes on for as long as something needs somebody. The rest between two beats keeps it calm, and cheap.
#[cfg(target_os = "macos")]
fn pulse(cx: &mut App) -> Option<Task<()>> {
    const REST: Duration = Duration::from_millis(2750);
    let wave = Wave::on(&cx.try_global::<Tray>()?.icon)?;
    Some(cx.spawn(async move |cx| {
        loop {
            for (size, opacity) in beat() {
                wave.put(size, opacity);
                cx.background_executor().timer(FRAME).await;
            }
            cx.background_executor().timer(REST).await;
        }
    }))
}

#[cfg(not(target_os = "macos"))]
fn pulse(_: &mut App) -> Option<Task<()>> {
    None
}

/// Puts up the icon, and sends what somebody picks.
pub fn install(at_sign_in: bool, picks: async_channel::Sender<Pick>, cx: &mut App) -> anyhow::Result<()> {
    let menu = Menu::new();
    let at_sign_in = CheckMenuItem::with_id("sign-in", "Open at sign-in", true, at_sign_in, None);
    menu.append_items(&[
        &MenuItem::with_id("open", "Open rivvet", true, None),
        &MenuItem::with_id("again", "Look again now", true, None),
        &PredefinedMenuItem::separator(),
        &at_sign_in,
        &PredefinedMenuItem::separator(),
        &MenuItem::with_id("quit", "Quit rivvet", true, None),
    ])?;
    let icon = TrayIconBuilder::new()
        .with_icon_templated(Icon::from_rgba(drawing(Face::Calm), SIZE, SIZE)?)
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
        movement: None,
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
        Says::Scanning => ("Scanning".into(), "rivvet is scanning your computer".into()),
        Says::Off => (String::new(), "rivvet is off".to_string()),
        Says::Needs(0) => (String::new(), "rivvet: nothing needs you now".into()),
        Says::Needs(number) => (
            number.to_string(),
            format!("rivvet: {} to look at now", crate::store::count(number, "package")),
        ),
    };
    tray.icon.set_title(Some(title));
    let _ = tray.icon.set_tooltip(Some(text));
    let movement = play(says, cx);
    let tray = cx.global_mut::<Tray>();
    tray.movement = movement;
    tray.shown = Some(says);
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
