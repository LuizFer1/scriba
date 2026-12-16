//! O painel de atualização: versão instalada, estado e botões.

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::commands::shell::{Commands, RunCommand};
use crate::i18n::{t, tf};
use crate::update;

/// A versão instalada, o que a última verificação achou e os botões.
pub(super) fn update_panel(cx: &mut App) -> impl IntoElement + use<> {
    let status = update::status(cx);
    let button = |id: &'static str, label: &str, command: &'static str| {
        Button::new(id)
            .outline()
            .small()
            .label(t(label))
            .on_click(move |_, window, cx| {
                let generation = cx.global::<Commands>().generation;
                let action = RunCommand {
                    id: command.into(),
                    generation,
                };
                window.dispatch_action(Box::new(action), cx);
            })
    };
    div()
        .h_flex()
        .w_full()
        .justify_between()
        .gap_4()
        .child(
            div()
                .v_flex()
                .child(tf(
                    "update.version",
                    &[("version", &update::version().to_string())],
                ))
                .child(
                    div()
                        .debug_selector(|| "settings-update-status".to_owned())
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(update::describe(&status)),
                ),
        )
        .when(status != update::Status::NotConfigured, |this| {
            this.child(
                div()
                    .h_flex()
                    .gap_2()
                    .child(button("update-check", "update.check_now", "update.check"))
                    .when(matches!(status, update::Status::Ready(_)), |this| {
                        this.child(button("update-restart", "update.restart", "update.restart"))
                    }),
            )
        })
}
