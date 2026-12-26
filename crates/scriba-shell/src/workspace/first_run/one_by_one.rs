//! A tela de um a um: os plugins nos grupos da página Plugins, num rascunho
//! que só "Continuar" grava.

use std::collections::BTreeMap;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::Workspace;
use super::{continue_button, screen, title_and_hint};
use crate::app::zoomed;
use crate::i18n::t;
use crate::plugins::{About, listed, title};
use crate::settings_page::parts;
use crate::settings_page::plugins::{GROUPS, count, plugin_row, plugin_switch};
use crate::theme::metrics::*;
use crate::views::header::labeled;

impl Workspace {
    pub(super) fn render_one_by_one(
        &self,
        draft: &BTreeMap<String, bool>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let all = listed(cx);
        let [notes, time, outside] = GROUPS.map(|(group, heading)| {
            let plugins = all.iter().filter(|(_, about)| about.group == group);
            let rows: Vec<AnyElement> = plugins
                .enumerate()
                .map(|(at, &(id, about))| draft_row(at, id, about, picked(draft, id), cx))
                .collect();
            div()
                .child(parts::section_title(t(heading), SPACE_4, cx))
                .child(parts::card(rows, cx))
        });
        // As colunas lado a lado; sem largura para as duas, uma sob a outra.
        let column = || {
            div()
                .v_flex()
                .flex_auto()
                .flex_basis(zoomed(cx, CHOICE_MIN))
                .min_w_0()
        };
        let columns = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(zoomed(cx, SPACE_6))
            .mt(zoomed(cx, SPACE_4))
            .child(column().child(notes))
            .child(column().child(time).child(outside));
        let on = all.iter().filter(|(id, _)| picked(draft, id)).count();
        let heading = div()
            .h_flex()
            .gap(zoomed(cx, SPACE_4))
            .child(title_and_hint(
                t("first_run.each.title"),
                t("first_run.each.subtitle"),
                cx,
            ))
            .child(count(on, all.len(), cx).text_size(zoomed(cx, TEXT_BODY)));
        let content = div().child(heading).child(columns).child(actions(cx));
        // Esc volta, como "Voltar".
        div()
            .v_flex()
            .flex_1()
            .min_h_0()
            .track_focus(&self.first_run.each)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.back_to_choice(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(screen("first-run-plugins", content, cx))
            .into_any_element()
    }
}

fn picked(draft: &BTreeMap<String, bool>, id: &str) -> bool {
    draft.get(id).copied().unwrap_or(true)
}

/// A linha da página Plugins, com o interruptor no rascunho e alcançável pelo
/// Tab.
fn draft_row(
    at: usize,
    id: &'static str,
    about: About,
    on: bool,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    let workspace = cx.entity();
    let flip = move |on, _: &mut Window, cx: &mut App| {
        workspace.update(cx, |this, cx| this.mark_plugin(id, on, cx));
    };
    let toggled = if on { Toggled::True } else { Toggled::False };
    let ring = parts::focus_ring(cx);
    let switch = plugin_switch(id, on, flip, cx)
        .rounded_full()
        .tab_index(0)
        .role(Role::Switch)
        .aria_toggled(toggled)
        .aria_label(title(id))
        .focus_visible(move |style| style.shadow(ring));
    plugin_row(id, about.icon, on, cx.theme().accent, switch, cx)
        // O divisor de cima conta na altura da linha.
        .when(at > 0, |this| this.h(zoomed(cx, PLUGIN_ROW) - px(1.)))
        .into_any_element()
}

/// "Continuar" e "Voltar".
fn actions(cx: &mut Context<Workspace>) -> Div {
    let back = Button::new("first-run-back")
        .ghost()
        .h(zoomed(cx, WELCOME_BUTTON))
        .px(zoomed(cx, SPACE_3))
        .text_color(cx.theme().secondary_foreground);
    let back = labeled(back, t("first_run.back"), cx)
        .on_click(cx.listener(|this, _, window, cx| this.back_to_choice(window, cx)));
    div()
        .h_flex()
        .mt(zoomed(cx, SPACE_8))
        .gap(zoomed(cx, SPACE_2))
        .child(continue_button(cx))
        .child(
            div()
                .debug_selector(|| "first-run-back".to_owned())
                .child(back),
        )
}
