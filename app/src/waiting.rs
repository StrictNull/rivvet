//! What the panel shows when there is no report yet: how far the first look has come, or how to start one.

use crate::look::Look;
use crate::panel::{Panel, button, icon, spinner};
use crate::store::{Watch, count};
use gpui::{
    Animation, AnimationExt, AnyElement, Context, Div, Role, Stateful, div, ease_in_out, prelude::*, px, relative,
};
use rivvet_engine::shown::{Progress, Step};
use std::time::Duration;

/// After so many seconds without anything new, macOS is probably waiting for an answer.
const STILL: u64 = 6;

impl Panel {
    pub fn waiting(&self, look: &Look, cx: &mut Context<Self>) -> Stateful<Div> {
        let store = self.store.read(cx);
        let page = div()
            .id("waiting")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(20.))
            .px(px(16.))
            .pt(px(4.))
            .pb(px(16.));
        let problem = store.problem.clone().map(|problem| {
            div()
                .p(px(10.))
                .rounded(px(8.))
                .bg(look.now_soft)
                .text_color(look.now_text)
                .child(problem)
        });
        if !store.is_first_look() {
            let (text, word) = match store.watch {
                Watch::Old => (
                    "This app cannot read what it has found. After a restart rivvet scans your computer again, and \
                     macOS can ask once more whether it may read your folders.",
                    "Restart",
                ),
                _ => (
                    "rivvet looks for packages with known holes in your projects, and goes on watching in the \
                     background. macOS can ask whether it may read your folders.",
                    "Turn on",
                ),
            };
            let start = button("turn-on", word, look).on_click(cx.listener(|this, _, _, cx| this.turn_on(cx)));
            return page
                .child(div().text_color(look.quiet_text).child(text))
                .child(div().flex().child(start))
                .children(problem);
        }

        let progress = store.progress.clone().unwrap_or_default();
        let hangs = progress.step == Step::Projects && progress.still >= STILL;
        page.child(bar(&progress, look, cx.reduce_motion()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .children(steps(&progress).into_iter().map(|step| step.draw(progress.step, look))),
            )
            .when(hangs, |page| {
                page.child(
                    div()
                        .p(px(10.))
                        .rounded(px(8.))
                        .border_1()
                        .border_color(look.line)
                        .child(
                            "Nothing has happened for a while. macOS may be asking you whether rivvet can read a folder",
                        ),
                )
            })
            .child(squares(&progress, look))
            .children(problem)
    }
}

/// Grows while we fetch the lists, because we know how large they are. After that it only moves, and does not pretend to
/// know how much is left.
fn bar(progress: &Progress, look: &Look, is_still: bool) -> Stateful<Div> {
    let part = div().absolute().top_0().h_full().rounded_full().bg(look.button);
    let fetched = (progress.step == Step::Lists && progress.advisories == 0 && progress.size > 0)
        .then(|| (progress.bytes as f32 / progress.size as f32).min(1.));
    let bar = div()
        .id("bar")
        .role(Role::ProgressIndicator)
        .aria_label("Scanning your computer")
        .relative()
        .flex_none()
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(look.line);
    if let Some(fetched) = fetched {
        return bar
            .aria_min_numeric_value(0.)
            .aria_max_numeric_value(100.)
            .aria_numeric_value(f64::from((fetched * 100.).round()))
            .child(part.left_0().w(relative(fetched)));
    }
    let part = part.w(relative(0.35));
    let part = match is_still {
        true => part.left(relative(0.32)).into_any_element(),
        false => {
            let slide = Animation::new(Duration::from_millis(1500))
                .repeat()
                .with_max_fps(60.)
                .with_easing(ease_in_out);
            part.with_animation("slide", slide, |part, time| part.left(relative(1.35 * time - 0.35)))
                .into_any_element()
        }
    };
    bar.child(part)
}

struct Line {
    step: Step,
    title: &'static str,
    /// What it has done until now.
    says: String,
}

fn steps(progress: &Progress) -> [Line; 3] {
    let fetched = match (progress.bytes, progress.advisories) {
        (0, _) => String::new(),
        (bytes, 0) => format!("{} of {} MB", bytes / 1_000_000, progress.size.max(bytes) / 1_000_000),
        (_, read) => count(read, "advisory").replace("advisorys", "advisories"),
    };
    let found = match progress.folders {
        0 => String::new(),
        folders => count(folders, "folder"),
    };
    let packages = match progress.packages {
        0 => String::new(),
        packages => count(packages, "package"),
    };
    [
        Line {
            step: Step::Lists,
            title: "Get the list of known holes",
            says: fetched,
        },
        Line {
            step: Step::Projects,
            title: "Find your projects",
            says: found,
        },
        Line {
            step: Step::Compare,
            title: "Compare your packages with the list",
            says: packages,
        },
    ]
}

impl Line {
    fn draw(self, now: Step, look: &Look) -> AnyElement {
        // Before the first one has begun, it is the one we wait for.
        let now = now.max(Step::Lists);
        let sign = if self.step < now {
            icon("done.svg", look.good).into_any_element()
        } else if self.step == now {
            spinner("step", look.text).into_any_element()
        } else {
            div()
                .size(px(14.))
                .flex()
                .items_center()
                .justify_center()
                .child(div().size(px(5.)).rounded_full().bg(look.calm))
                .into_any_element()
        };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .when(self.step != now, |line| line.text_color(look.quiet_text))
            .child(sign)
            .child(div().flex_1().min_w_0().child(self.title))
            .child(div().flex_none().text_color(look.quiet_text).child(self.says))
            .into_any_element()
    }
}

/// The same squares as in the list, one for each project that has been found. They get their colours at the end.
fn squares(progress: &Progress, look: &Look) -> Div {
    let found = progress.projects.len();
    let side = px(if found > 80 { 9. } else { 14. });
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .when(found > 0, |part| {
            part.child(
                div()
                    .text_color(look.quiet_text)
                    .child(format!("{} so far", count(found, "project"))),
            )
        })
        .child(div().flex().flex_wrap().gap(px(4.)).children((0..found).map(|index| {
            let square = div().size(side).rounded(px(2.)).bg(look.calm);
            square.with_animation(
                ("found", index),
                Animation::new(Duration::from_millis(350)),
                |square, time| square.opacity(time),
            )
        })))
}
