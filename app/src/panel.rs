//! The panel under the icon.

use crate::look::Look;
use crate::store::{Group, Store, Watch, address, ago, count, home, name, short};
use gpui::{
    Animation, AnimationExt, AnyElement, App, ClipboardItem, Context, Div, ElementId, Entity, FocusHandle, FontWeight,
    Hsla, Pixels, Role, SharedString, Stateful, Subscription, Task, Transformation, Window, actions, div, percentage,
    prelude::*, px, svg, transparent_black,
};
use lockline_engine::Ecosystem;
use lockline_engine::check::Level;
use lockline_engine::shown::Item;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

actions!(lockline, [Close, Next, Previous]);

pub const WIDE: Pixels = px(400.);
pub const HIGH: Pixels = px(620.);
pub const CORNER: Pixels = px(12.);

/// A package in the list, by its level, ecosystem and name.
type Key = (Level, Ecosystem, String);

pub struct Panel {
    pub store: Entity<Store>,
    focus: FocusHandle,
    /// Only for pictures in tests. Otherwise the panel follows the system.
    look: Option<Look>,
    open: HashSet<Key>,
    project: Option<PathBuf>,
    show_aside: bool,
    copied: Option<Key>,
    pub in_settings: bool,
    was_active: bool,
    _parts: Vec<Subscription>,
    _clock: Task<()>,
}

impl Panel {
    pub fn new(store: Entity<Store>, look: Option<Look>, window: &mut Window, cx: &mut Context<Self>) -> Panel {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let parts = vec![
            cx.observe(&store, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |_, _, cx| cx.notify()),
            // Like a menu, it goes away when somebody clicks on something else.
            cx.observe_window_activation(window, |this, window, _| {
                if window.is_window_active() {
                    this.was_active = true;
                } else if this.was_active {
                    window.remove_window();
                }
            }),
        ];
        // Somebody is looking, so what happens has to show at once. "4 minutes ago" also becomes five.
        let clock = cx.spawn(async move |this, cx| {
            for turn in 1u64.. {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let looked = this.update(cx, |this: &mut Panel, cx| {
                    this.store.update(cx, |store, cx| {
                        let new = store.refresh() | store.check_progress() | (turn % 2 == 0 && store.check_watch());
                        if new || turn % 40 == 0 {
                            cx.notify();
                        }
                    })
                });
                if looked.is_err() {
                    break;
                }
            }
        });
        Panel {
            store,
            focus,
            look,
            open: HashSet::new(),
            project: None,
            show_aside: false,
            copied: None,
            in_settings: false,
            was_active: false,
            _parts: parts,
            _clock: clock,
        }
    }

    #[cfg(test)]
    pub fn unfold(&mut self, name: &str, project: Option<PathBuf>) {
        self.open
            .extend([Level::ActNow, Level::PlanIt].map(|level| (level, Ecosystem::Npm, name.to_string())));
        self.project = project;
    }

    fn header(&self, look: &Look, cx: &mut Context<Self>) -> Div {
        let store = self.store.read(cx);
        let needs = store.needs_now();
        let title = match (&store.shown, needs) {
            (None, _) if store.is_first_look() => "Scanning your computer".to_string(),
            (None, _) if store.watch == Watch::Old => "Restart Lockline to see your packages".into(),
            (None, _) => "Lockline is off".into(),
            (_, 0) => "Nothing needs you now".into(),
            (_, 1) => "1 package needs you now".into(),
            (_, number) => format!("{number} packages need you now"),
        };
        let below = match &store.shown {
            None if store.is_first_look() => {
                "You can close this. The number in the menu bar tells you when it is done".into()
            }
            None if store.watch == Watch::Old => "The part that runs in the background is from another version".into(),
            None => "It has not looked at anything yet".to_string(),
            Some(_) if store.looks() => match &store.progress {
                Some(progress) if !progress.projects.is_empty() => format!(
                    "Scanning again: {}, {}",
                    count(progress.folders, "folder"),
                    count(progress.projects.len(), "project")
                ),
                _ => "Scanning again".into(),
            },
            Some(shown) => {
                format!(
                    "Looked {}. Advisories from {}",
                    ago(shown.looked),
                    ago(shown.advisories)
                )
            }
        };
        let looks = store.shown.is_some() && store.looks();
        let can_ask = store.watch == Watch::On && !store.looks();
        let words = div().flex_1().min_w_0().child(
            div()
                .id("title")
                .role(Role::Heading)
                .aria_level(1)
                .text_size(px(17.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        );
        div()
            .flex()
            .items_start()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(14.))
            .pb(px(12.))
            .child(words.child(div().text_color(look.quiet_text).child(below)))
            .when(looks, |header| {
                header.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.))
                        .child(spinner("looks", look.quiet_text)),
                )
            })
            .when(can_ask, |header| {
                header.child(
                    icon_button("again", "again.svg", "Look at everything again", look)
                        .on_click(cx.listener(|this, _, _, cx| this.act(cx, |store| store.ask()))),
                )
            })
            .child(
                icon_button("settings", "settings.svg", "Appearance", look).on_click(cx.listener(|this, _, _, cx| {
                    this.in_settings = true;
                    cx.notify();
                })),
            )
    }

    /// One square for each project.
    fn projects(&self, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let store = self.store.read(cx);
        let projects: Vec<(PathBuf, Option<Level>)> = store
            .projects()
            .into_iter()
            .map(|(path, level)| (path.to_path_buf(), level))
            .collect();
        if projects.is_empty() {
            return None;
        }
        // With many projects the squares get smaller, so that the list keeps its room.
        let side = px(if projects.len() > 80 { 9. } else { 14. });
        let home = home();
        let squares = projects.into_iter().enumerate().map(|(index, (path, level))| {
            let chosen = self.project.as_ref() == Some(&path);
            let color = look.level(level);
            let faded = self.project.is_some() && !chosen;
            let full = short(&home, &path);
            let says = match level {
                Some(Level::ActNow) => "something to do now",
                Some(Level::PlanIt) => "something to plan",
                _ => "nothing known",
            };
            let label = SharedString::from(format!("{full}: {says}"));
            let look = *look;
            div()
                .id(("project", index))
                .size(side)
                .rounded(px(2.))
                .cursor_pointer()
                // Hollow when there is nothing, so that nobody has to tell the colours apart.
                .map(|square| match level {
                    None => square.border_1().border_color(color),
                    Some(_) => square.bg(color),
                })
                .when(faded, |square| square.opacity(0.35))
                .when(chosen, |square| square.border_2().border_color(look.text))
                .hover(|square| square.opacity(0.75))
                .role(Role::Button)
                .aria_label(label.clone())
                .aria_selected(chosen)
                .tooltip(move |_, cx| {
                    cx.new(|_| Tip {
                        text: label.clone(),
                        look,
                    })
                    .into()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.project = (this.project.as_ref() != Some(&path)).then(|| path.clone());
                    cx.notify();
                }))
        });
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .px(px(16.))
                .pb(px(12.))
                .children(squares),
        )
    }

    /// What the user has to know before the list, because the list can be wrong without it.
    fn notices(&self, look: &Look, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let store = self.store.read(cx);
        let mut notices = Vec::new();
        let notice = || {
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .mx(px(12.))
                .mb(px(8.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(look.now_soft)
                .text_color(look.now_text)
        };
        let (off, old, closed) = (
            match store.watch {
                _ if store.turns_on() => Some(("Lockline is starting", None)),
                Watch::Off => Some(("Lockline is not watching, so this can be out of date", Some("Turn on"))),
                Watch::Old => Some(("Another version of Lockline runs in the background", Some("Restart"))),
                _ => None,
            },
            store.is_old(),
            store
                .shown
                .iter()
                .flat_map(|shown| &shown.closed)
                .map(|(path, _)| short(&home(), path))
                .collect::<Vec<_>>(),
        );
        if let Some((text, word)) = off {
            let button =
                word.map(|word| button("turn-on", word, look).on_click(cx.listener(|this, _, _, cx| this.turn_on(cx))));
            notices.push(
                notice()
                    .child(div().flex_1().min_w_0().child(text))
                    .children(button)
                    .into_any_element(),
            );
        } else if old {
            notices.push(
                notice()
                    .child("This is more than two days old. New holes can be missing")
                    .into_any_element(),
            );
        }
        if !closed.is_empty() {
            let text = format!("Lockline cannot read {}. Nothing there is watched", closed.join(", "));
            notices.push(notice().child(div().min_w_0().child(text)).into_any_element());
        }
        if let Some(problem) = &store.problem {
            notices.push(
                notice()
                    .child(div().min_w_0().child(problem.clone()))
                    .into_any_element(),
            );
        }
        notices
    }

    fn list(&self, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let store = self.store.read(cx);
        let groups = store.groups(self.project.as_deref(), false);
        let aside = store.groups(self.project.as_deref(), true);
        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some(project) = &self.project {
            let name = short(&home(), project);
            let clear = icon_button("all", "close.svg", "Show all projects", look);
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(16.))
                    .pr(px(12.))
                    .py(px(4.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name),
                    )
                    .child(clear.on_click(cx.listener(|this, _, _, cx| {
                        this.project = None;
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        for (level, title) in [(Level::ActNow, "Act now"), (Level::PlanIt, "Plan it")] {
            let of: Vec<&Group> = groups.iter().filter(|group| group.level == level).collect();
            if !of.is_empty() {
                rows.push(heading(title, of.len(), look).into_any_element());
                rows.extend(of.into_iter().map(|group| self.row(group, false, look, cx)));
            }
        }
        if groups.is_empty() && store.shown.is_some() {
            let text = match self.project {
                Some(_) => "Nobody has reported anything serious about what this project uses.",
                None => "Nobody has reported anything serious about what you use.",
            };
            rows.push(
                div()
                    .px(px(16.))
                    .py(px(24.))
                    .text_color(look.quiet_text)
                    .child(text)
                    .into_any_element(),
            );
        }
        if !aside.is_empty() {
            let text = format!("Set aside: {}", aside.len());
            let sign = if self.show_aside { "down.svg" } else { "right.svg" };
            rows.push(
                pressable("aside", look)
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .mx(px(8.))
                    .mt(px(8.))
                    .px(px(8.))
                    .h(px(32.))
                    .rounded(px(6.))
                    .role(Role::Button)
                    .aria_expanded(self.show_aside)
                    .aria_label(text.clone())
                    .text_color(look.quiet_text)
                    .child(icon(sign, look.quiet_text))
                    .child(text)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_aside = !this.show_aside;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
            if self.show_aside {
                rows.extend(aside.iter().map(|group| self.row(group, true, look, cx)));
            }
        }
        div()
            .id("list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(10.))
            .children(rows)
    }

    fn row(&self, group: &Group, aside: bool, look: &Look, cx: &Context<Self>) -> AnyElement {
        let key: Key = (group.level, group.ecosystem, group.name.to_string());
        let open = self.open.contains(&key);
        let worst = group.worst();
        let versions = group.versions();
        let version = match versions.len() {
            1 => versions
                .keys()
                .next()
                .map(|version| version.to_string())
                .unwrap_or_default(),
            number => count(number, "version"),
        };
        let places = match group.projects() {
            1 => name(&worst.at),
            number => count(number, "place"),
        };
        let id = |what: &str| ElementId::Name(format!("{what} {:?} {aside} {}", key.0, group.name).into());
        let label = format!("{}, {}, {places}", group.name, worst.summary);
        let toggle = key.clone();
        let head = pressable(id("row"), look)
            .flex()
            .items_start()
            .gap(px(10.))
            .mx(px(8.))
            .px(px(8.))
            .py(px(7.))
            .rounded(px(8.))
            .role(Role::Button)
            .aria_expanded(open)
            .aria_label(label)
            .child(
                div()
                    .mt(px(5.))
                    .size(px(8.))
                    .flex_none()
                    .rounded(px(2.))
                    .bg(look.level(Some(group.level))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(group.name.to_string()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(px(12.))
                                    .text_color(look.quiet_text)
                                    .child(version),
                            ),
                    )
                    .child(div().when(!open, |text| text.truncate()).child(worst.summary.clone()))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .text_color(look.quiet_text)
                            .child(places),
                    ),
            )
            .child(
                div()
                    .mt(px(2.))
                    .child(icon(if open { "down.svg" } else { "right.svg" }, look.quiet_text)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open.remove(&toggle) {
                    this.open.insert(toggle.clone());
                }
                cx.notify();
            }));
        if !open {
            return head.into_any_element();
        }

        let severity = worst
            .severity
            .map(|severity| format!(" Severity: {}.", severity.word()))
            .unwrap_or_default();
        let versions = versions.into_iter().enumerate().map(|(number, (version, items))| {
            let places = items
                .iter()
                .enumerate()
                .map(|(index, item)| self.place(item, id(&format!("place {number} {index}")), look));
            div()
                .flex()
                .flex_col()
                .child(
                    div().child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("{version}: {}", items[0].advice)),
                    ),
                )
                .children(places)
        });
        let copied = self.copied.as_ref() == Some(&key);
        let copy = key.clone();
        let task = group.task(&home());
        let page = worst.ids.iter().find_map(|id| address(id));
        let items: Vec<Item> = group.items.iter().map(|item| (*item).clone()).collect();
        let more = div()
            .flex()
            .flex_col()
            .gap(px(10.))
            .ml(px(34.))
            .mr(px(16.))
            .pb(px(12.))
            .pt(px(2.))
            .child(
                div()
                    .text_color(look.quiet_text)
                    .child(format!("{}.{severity}", worst.reason)),
            )
            .children(versions)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        button(id("copy"), if copied { "Copied" } else { "Copy as a task" }, look).on_click(
                            cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(task.clone()));
                                this.copied = Some(copy.clone());
                                cx.notify();
                            }),
                        ),
                    )
                    .children(page.map(|page| {
                        quiet_button(id("page"), "Read more", look).on_click(move |_, _, cx| cx.open_url(&page))
                    }))
                    // Somebody has to do something about a harmful package, whatever they think of it.
                    .when(!worst.harmful, |buttons| {
                        let text = if aside { "Take back" } else { "Set aside" };
                        buttons.child(quiet_button(id("aside"), text, look).on_click(cx.listener(
                            move |this, _, _, cx| {
                                let items = items.clone();
                                this.act(cx, move |store| store.set_aside(&items, !aside));
                            },
                        )))
                    }),
            );
        div().child(head).child(more).into_any_element()
    }

    fn place(&self, item: &Item, id: ElementId, look: &Look) -> Stateful<Div> {
        let full = SharedString::from(short(&home(), &item.at));
        let through = (item.way.len() > 1).then(|| format!("Through {}", item.way[..item.way.len() - 1].join(" > ")));
        let (at, tip, label) = (item.at.clone(), *look, format!("Show {full} in Finder"));
        pressable(id, look)
            .flex()
            .items_start()
            .gap(px(6.))
            .ml(px(-6.))
            .px(px(6.))
            .py(px(3.))
            .rounded(px(6.))
            .role(Role::Button)
            .aria_label(label)
            .tooltip(move |_, cx| {
                cx.new(|_| Tip {
                    text: full.clone(),
                    look: tip,
                })
                .into()
            })
            .child(div().mt(px(2.)).child(icon("folder.svg", look.quiet_text)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name(&item.at)))
                    .children(
                        through.map(|through| div().text_size(px(12.)).text_color(look.quiet_text).child(through)),
                    ),
            )
            .on_click(move |_, _, cx| cx.reveal_path(&at))
    }

    fn footer(&self, look: &Look, cx: &mut Context<Self>) -> Option<Div> {
        let store = self.store.read(cx);
        let shown = store.shown.as_ref()?;
        let (color, state) = match store.watch {
            Watch::Off | Watch::Old => (look.now, "Not watching"),
            _ => (look.good, "Watching"),
        };
        let packages = count(shown.packages, "package");
        let projects = count(shown.projects.len(), "project");
        Some(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(16.))
                .h(px(36.))
                .flex_none()
                .border_t_1()
                .border_color(look.line)
                .text_size(px(12.))
                .text_color(look.quiet_text)
                .child(div().size(px(7.)).rounded_full().bg(color))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(format!("{state} {packages} in {projects}")),
                ),
        )
    }

    pub fn act(&mut self, cx: &mut Context<Self>, act: impl FnOnce(&mut Store) -> std::io::Result<()>) {
        self.store.update(cx, |store, cx| {
            let done = act(store);
            store.problem = done.err().map(|error| format!("I cannot save that: {error}"));
            cx.notify();
        });
    }

    pub fn turn_on(&mut self, cx: &mut Context<Self>) {
        let store = self.store.clone();
        store.update(cx, |store, cx| {
            store.turning_on();
            cx.notify();
        });
        // It takes a moment, and goes on when the panel closes: macOS can ask something, and then the panel is not in
        // front any more.
        cx.spawn(async move |_, cx| {
            let done = cx
                .background_executor()
                .spawn(async { crate::service::turn_on() })
                .await;
            store.update(cx, |store, cx| {
                store.turned_on(done.err().map(|error| format!("I cannot turn it on: {error}")));
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let look = self.look.unwrap_or_else(|| {
            let glass = self.store.read(cx).choices.glass();
            Look::of(window.appearance(), glass)
        });
        div()
            .id("panel")
            .key_context("Panel")
            .track_focus(&self.focus)
            .role(Role::Application)
            .aria_label("Lockline")
            .on_action(cx.listener(|this, _: &Close, window, cx| {
                if this.in_settings {
                    this.in_settings = false;
                    cx.notify();
                } else {
                    window.remove_window();
                }
            }))
            .on_action(|_: &Next, window, cx| window.focus_next(cx))
            .on_action(|_: &Previous, window, cx| window.focus_prev(cx))
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(CORNER)
            .border_1()
            .border_color(look.line)
            .bg(look.background)
            .text_color(look.text)
            .text_size(px(13.))
            .line_height(px(18.))
            .font_family(".SystemUIFont")
            .map(|panel| match self.in_settings {
                true => panel.child(self.settings(&look, cx)),
                false if self.store.read(cx).shown.is_none() => {
                    panel.child(self.header(&look, cx)).child(self.waiting(&look, cx))
                }
                false => panel
                    .child(self.header(&look, cx))
                    .children(self.projects(&look, cx))
                    .children(self.notices(&look, cx))
                    .child(self.list(&look, cx)),
            })
            .children(self.footer(&look, cx))
    }
}

struct Tip {
    text: SharedString,
    look: Look,
}

impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            // Never glass: it lies on top of other text.
            .bg(self.look.button)
            .text_color(self.look.button_text)
            .text_size(px(12.))
            .font_family(".SystemUIFont")
            .child(self.text.clone())
    }
}

pub fn icon(name: &'static str, color: Hsla) -> impl IntoElement {
    svg().path(name).size(px(14.)).flex_none().text_color(color)
}

/// Goes round for as long as something happens.
pub fn spinner(id: &'static str, color: Hsla) -> impl IntoElement {
    let turn = Animation::new(Duration::from_millis(900)).repeat().with_max_fps(30.);
    svg()
        .path("spinner.svg")
        .size(px(14.))
        .flex_none()
        .text_color(color)
        .with_animation(id, turn, |svg, part| {
            svg.with_transformation(Transformation::rotate(percentage(part)))
        })
}

/// Anything that somebody can press, with the mouse or the keyboard.
pub fn pressable(id: impl Into<ElementId>, look: &Look) -> Stateful<Div> {
    let look = *look;
    div()
        .id(id)
        .cursor_pointer()
        .tab_index(0)
        .border_1()
        .border_color(transparent_black())
        .hover(move |style| style.bg(look.hover))
        .active(move |style| style.bg(look.pressed))
        .focus_visible(move |style| style.border_color(look.ring))
}

pub fn icon_button(id: &'static str, name: &'static str, label: &'static str, look: &Look) -> Stateful<Div> {
    let tip = *look;
    pressable(id, look)
        .flex()
        .items_center()
        .justify_center()
        .size(px(28.))
        .flex_none()
        .rounded(px(6.))
        .role(Role::Button)
        .aria_label(label)
        .tooltip(move |_, cx| {
            cx.new(|_| Tip {
                text: label.into(),
                look: tip,
            })
            .into()
        })
        .child(icon(name, look.quiet_text))
}

fn quiet_button(id: impl Into<ElementId>, text: &'static str, look: &Look) -> Stateful<Div> {
    pressable(id, look)
        .flex()
        .items_center()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .border_color(look.line)
        .role(Role::Button)
        .aria_label(text)
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

pub fn button(id: impl Into<ElementId>, text: &'static str, look: &Look) -> Stateful<Div> {
    let look = *look;
    div()
        .id(id)
        .cursor_pointer()
        .tab_index(0)
        .flex()
        .flex_none()
        .items_center()
        .h(px(28.))
        .px(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(look.button)
        .bg(look.button)
        .text_color(look.button_text)
        .hover(|style| style.opacity(0.88))
        .active(|style| style.opacity(0.75))
        .focus_visible(move |style| style.border_color(look.now))
        .role(Role::Button)
        .aria_label(text)
        .font_weight(FontWeight::MEDIUM)
        .child(text)
}

fn heading(title: &'static str, number: usize, look: &Look) -> Stateful<Div> {
    div()
        .id(title)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(format!("{title}, {number}"))
        .flex()
        .gap(px(6.))
        .px(px(16.))
        .pt(px(10.))
        .pb(px(4.))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_color(look.quiet_text).child(number.to_string()))
}

pub fn keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("escape", Close, Some("Panel")),
        gpui::KeyBinding::new("cmd-w", Close, Some("Panel")),
        gpui::KeyBinding::new("tab", Next, Some("Panel")),
        gpui::KeyBinding::new("shift-tab", Previous, Some("Panel")),
    ]);
}
