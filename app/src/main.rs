//! Lockline in the menu bar. It shows what `lockline watch` has found, and never opens a project itself.

mod glass;
mod look;
mod panel;
mod service;
mod settings;
mod store;
#[cfg(test)]
mod tests;
mod tray;
mod waiting;

use gpui::{
    ActivationPolicy, App, AppContext, AssetSource, Entity, Global, QuitMode, SharedString, WindowBounds, WindowHandle,
    WindowKind, WindowOptions,
};
use panel::Panel;
use std::borrow::Cow;
use std::fs::File;
use std::time::{Duration, Instant};
use store::Store;
use tray::Pick;

struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        let file: &[u8] = match path {
            "right.svg" => include_bytes!("../assets/right.svg"),
            "down.svg" => include_bytes!("../assets/down.svg"),
            "again.svg" => include_bytes!("../assets/again.svg"),
            "folder.svg" => include_bytes!("../assets/folder.svg"),
            "back.svg" => include_bytes!("../assets/back.svg"),
            "settings.svg" => include_bytes!("../assets/settings.svg"),
            "spinner.svg" => include_bytes!("../assets/spinner.svg"),
            "done.svg" => include_bytes!("../assets/done.svg"),
            "close.svg" => include_bytes!("../assets/close.svg"),
            _ => return Ok(None),
        };
        Ok(Some(Cow::Borrowed(file)))
    }

    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

/// The one panel, when it is open.
#[derive(Default)]
struct Opened {
    panel: Option<WindowHandle<Panel>>,
    opening: bool,
    closed: Option<Instant>,
}

impl Global for Opened {}

fn main() -> anyhow::Result<()> {
    let folder = store::folder();
    std::fs::create_dir_all(&folder)?;
    // Two icons that say the same would only confuse.
    let single = File::create(folder.join("app.lock"))?;
    if single.try_lock().is_err() {
        eprintln!("Lockline is in the menu bar already");
        return Ok(());
    }
    // At sign-in only the icon comes. Somebody who opens the app wants to see something.
    let at_sign_in = std::env::args().any(|word| word == service::AT_SIGN_IN);
    let (send, picks) = async_channel::unbounded();
    let app = gpui_platform::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit);
    let again = send.clone();
    app.on_reopen(move |_| {
        let _ = again.try_send(Pick::Open);
    });
    app.run(move |cx| {
        cx.set_activation_policy(ActivationPolicy::Accessory);
        prepare(cx);
        let store = cx.new(|_| Store::open(folder, store::kept()));
        if let Err(error) = tray::install(service::opens_at_sign_in(), send, cx) {
            eprintln!("I cannot show an icon in the menu bar: {error}");
            return cx.quit();
        }
        tray::show(tray::Says::of(store.read(cx)), cx);
        cx.observe(&store, |store, cx| tray::show(tray::Says::of(store.read(cx)), cx))
            .detach();

        if !at_sign_in {
            let store = store.clone();
            cx.spawn(async move |cx| {
                // The icon gets its place a moment after it is made. Without one, the panel goes to the corner.
                for _ in 0..20 {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    if cx.update(|cx| tray::is_placed(cx)) {
                        break;
                    }
                }
                cx.update(|cx| open(&store, cx));
            })
            .detach();
        }
        let chosen = store.clone();
        cx.spawn(async move |cx| {
            while let Ok(pick) = picks.recv().await {
                cx.update(|cx| act(pick, &chosen, cx));
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            for turn in 0u64.. {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                cx.update(|cx| {
                    store.update(cx, |store, cx| {
                        let new = store.refresh() | store.check_progress();
                        if new | (turn % 6 == 0 && store.check_watch()) {
                            cx.notify();
                        }
                    })
                });
            }
        })
        .detach();
    });
    drop(single);
    Ok(())
}

fn prepare(cx: &mut App) {
    panel::keys(cx);
    cx.set_reduce_motion(glass::is_still());
    cx.set_global(Opened::default());
    cx.on_window_closed(|cx, _| {
        let opened = cx.global_mut::<Opened>();
        opened.panel = None;
        opened.closed = Some(Instant::now());
    })
    .detach();
}

fn act(pick: Pick, store: &Entity<Store>, cx: &mut App) {
    match pick {
        Pick::Quit => cx.quit(),
        Pick::Again => {
            store.update(cx, |store, cx| {
                // The panel shows what comes of it.
                let _ = store.ask();
                cx.notify();
            });
            open(store, cx);
        }
        Pick::AtSignIn => {
            let on = !service::opens_at_sign_in();
            if let Err(error) = service::open_at_sign_in(on) {
                eprintln!("I cannot change that: {error}");
            }
            tray::set_at_sign_in(service::opens_at_sign_in(), cx);
        }
        Pick::Open => open(store, cx),
        Pick::Toggle => {
            let opened = cx.global::<Opened>();
            // The same click can have closed the panel already, because it went to something else.
            let just_closed = opened
                .closed
                .is_some_and(|closed| closed.elapsed() < Duration::from_millis(300));
            match opened.panel {
                Some(panel) => {
                    let _ = panel.update(cx, |_, window, _| window.remove_window());
                }
                None if just_closed => {}
                None => open(store, cx),
            }
        }
    }
}

fn open(store: &Entity<Store>, cx: &mut App) {
    let opened = cx.global::<Opened>();
    if opened.opening || opened.panel.is_some() {
        return;
    }
    store.update(cx, |store, cx| {
        store.refresh();
        store.check_watch();
        cx.notify();
    });
    let (display_id, bounds) = tray::place(panel::WIDE, panel::HIGH, cx);
    let choices = store.read(cx).choices;
    choices.apply_theme(cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        titlebar: None,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: choices.background(),
        ..WindowOptions::default()
    };
    let store = store.clone();
    let opening = cx.open_window(options, |window, cx| cx.new(|cx| Panel::new(store, None, window, cx)));
    cx.global_mut::<Opened>().opening = true;
    cx.spawn(async move |cx| {
        let opened = opening.await;
        cx.update(|cx| {
            cx.global_mut::<Opened>().opening = false;
            match opened {
                Ok(panel) => {
                    cx.global_mut::<Opened>().panel = Some(panel);
                    cx.activate(true);
                    let _ = panel.update(cx, |_, window, _| window.activate_window());
                    glass::round_corners();
                }
                Err(error) => eprintln!("I cannot open the panel: {error}"),
            }
        });
    })
    .detach();
}
