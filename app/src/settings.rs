//! The page of the panel where somebody chooses how it looks.

use crate::look::{Choices, Look, Strength, Theme};
use crate::panel::{Panel, icon_button};
use gpui::{Context, Div, FontWeight, Role, Stateful, div, prelude::*, px, transparent_black};

impl Panel {
    pub fn settings(&self, look: &Look, cx: &mut Context<Self>) -> Div {
        let choices = self.store.read(cx).choices;
        let unwanted = crate::glass::is_unwanted();
        let title = div()
            .id("settings-title")
            .role(Role::Heading)
            .aria_level(1)
            .text_size(px(17.))
            .font_weight(FontWeight::SEMIBOLD)
            .child("Appearance");
        let back = icon_button("back", "back.svg", "Back to the list", look).on_click(cx.listener(|this, _, _, cx| {
            this.in_settings = false;
            cx.notify();
        }));
        let glass_says = match unwanted {
            true => "Off, because macOS is set to reduce transparency.",
            false => "What is behind the panel shows through, blurred.",
        };
        div()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(6.))
                    .child(back)
                    .child(title),
            )
            .child(setting("Theme", "System follows macOS.", look).child(self.choice(
                "Theme",
                &[
                    ("System", Theme::System),
                    ("Light", Theme::Light),
                    ("Dark", Theme::Dark),
                ],
                choices.theme,
                |choices, theme| choices.theme = theme,
                look,
                cx,
            )))
            .child(setting("Liquid glass", glass_says, look).when(!unwanted, |row| {
                row.child(self.choice(
                    "Liquid glass",
                    &[("Off", false), ("On", true)],
                    choices.glass,
                    |choices, glass| choices.glass = glass,
                    look,
                    cx,
                ))
            }))
            .when(choices.glass().is_some(), |page| {
                page.child(
                    setting("Glass strength", "How much shows through.", look).child(self.choice(
                        "Glass strength",
                        &[
                            ("Low", Strength::Low),
                            ("Medium", Strength::Medium),
                            ("High", Strength::High),
                        ],
                        choices.strength,
                        |choices, strength| choices.strength = strength,
                        look,
                        cx,
                    )),
                )
            })
            .children(self.store.read(cx).problem.clone().map(|problem| {
                div()
                    .mx(px(12.))
                    .p(px(10.))
                    .rounded(px(8.))
                    .bg(look.now_soft)
                    .text_color(look.now_text)
                    .child(problem)
            }))
    }

    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        name: &'static str,
        options: &[(&'static str, T)],
        chosen: T,
        set: fn(&mut Choices, T),
        look: &Look,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let options = options.iter().map(|&(word, value)| {
            let is_chosen = value == chosen;
            let look = *look;
            div()
                .id(format!("{name} {word}"))
                .cursor_pointer()
                .tab_index(0)
                .flex()
                .items_center()
                .h(px(26.))
                .px(px(9.))
                .rounded(px(6.))
                .border_1()
                .border_color(transparent_black())
                .role(Role::RadioButton)
                .aria_label(word)
                .aria_toggled(is_chosen.into())
                .map(|option| match is_chosen {
                    true => option
                        .bg(look.button)
                        .text_color(look.button_text)
                        .focus_visible(move |style| style.border_color(look.now)),
                    false => option
                        .hover(move |style| style.bg(look.hover))
                        .active(move |style| style.bg(look.pressed))
                        .focus_visible(move |style| style.border_color(look.ring)),
                })
                .child(word)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let mut choices = this.store.read(cx).choices;
                    set(&mut choices, value);
                    choices.apply(window, cx);
                    this.act(cx, |store| store.choose(choices));
                }))
        });
        div()
            .id(name)
            .role(Role::RadioGroup)
            .aria_label(name)
            .flex()
            .flex_none()
            .gap(px(2.))
            .p(px(2.))
            .rounded(px(9.))
            .border_1()
            .border_color(look.line)
            .children(options)
    }
}

fn setting(name: &'static str, says: &'static str, look: &Look) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .px(px(16.))
        .py(px(10.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .text_color(look.quiet_text)
                        .child(says),
                ),
        )
}
