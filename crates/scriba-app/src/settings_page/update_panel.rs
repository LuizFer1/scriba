//! O painel de atualização: versão instalada, estado e botões.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::setting::{SettingField, SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::search::{keywords, searchable};
use crate::app;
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
                        .text_caption()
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

pub(super) fn updates_page() -> SettingPage {
    SettingPage::new(t("settings.updates"))
        .icon(Icon::new(IconName::Download))
        .resettable(false)
        .group(updates_group())
}

fn updates_group() -> SettingGroup {
    SettingGroup::new()
        .item(searchable(
            SettingItem::new(
                t("settings.auto_update"),
                SettingField::switch(
                    |cx| app::settings(cx).auto_update,
                    |value, cx| app::update_settings(cx, |s| s.auto_update = value),
                ),
            )
            .description(t("settings.auto_update.help")),
            "settings.auto_update",
            Some("settings.auto_update.help"),
        ))
        .item(
            SettingItem::render(|_, _, cx| update_panel(cx))
                .keywords(keywords("settings.updates", None)),
        )
}
