//! A página "Atualizações": o cartão de estado com a ação do momento, a opção
//! automática e os detalhes à direita.

use std::time::SystemTime;

use crate::views::header::labeled;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::update::RELEASES_URL;

use super::files::run_command;
use super::model::{Page, Row, Section};
use super::parts;
use crate::app::{self, zoomed};
use crate::i18n::{t, tf};
use crate::theme::metrics::{
    RADIUS_LG, RADIUS_MD, SETTINGS_BUTTON_PAD, SPACE_1, SPACE_2P5, SPACE_3, SPACE_4, SPACE_5,
    TEXT_BODY, TEXT_HEADING, TEXT_SMALL, UPDATE_BUTTON, UPDATE_ICON_BOX,
};
use crate::update::{self, Status};

/// Onde a coluna da direita começa: a altura do cartão de estado.
const ASIDE_TOP: f32 = 51.;

pub(super) fn page(cx: &App) -> Page {
    let ready = matches!(update::status(cx), Status::Ready(_));
    Page::new(
        "settings.updates",
        IconName::Download,
        vec![Section::card(
            "settings.group.automatic",
            vec![Row::option(
                "settings.auto_update",
                Some("settings.auto_update.help"),
                |_, cx| {
                    let on = app::settings(cx).auto_update;
                    parts::toggle(
                        "settings.auto_update",
                        on,
                        |value, _, cx| app::update_settings(cx, |s| s.auto_update = value),
                        cx,
                    )
                },
            )],
        )],
    )
    .dot(ready)
    .lead(|_, cx| status_card(cx))
    .aside(ASIDE_TOP, |_, cx| details(cx))
}

/// "hoje às 11:02", ou a data quando foi outro dia.
fn moment(time: SystemTime) -> SharedString {
    let Ok(stamp) = jiff::Timestamp::try_from(time) else {
        return SharedString::default();
    };
    let zone = jiff::tz::TimeZone::system();
    let local = stamp.to_zoned(zone.clone());
    let clock = local.strftime("%H:%M").to_string();
    if local.date() == jiff::Timestamp::now().to_zoned(zone).date() {
        tf("update.today_at", &[("time", &clock)])
    } else {
        let format = t("update.date_format");
        let date = local.strftime(format.as_ref() as &str).to_string();
        tf("update.date_at", &[("date", &date), ("time", &clock)])
    }
}

fn last_check(cx: &App) -> SharedString {
    update::last_check(cx).map_or_else(|| t("update.never"), moment)
}

/// O ícone, a cor dele, o título e o texto de cada estado.
fn describe(status: &Status, cx: &App) -> (IconName, Hsla, SharedString, SharedString) {
    let theme = cx.theme();
    let current = update::version().to_string();
    let version = tf("update.version", &[("version", &current)]);
    match status {
        Status::Ready(next) => (
            IconName::Download,
            theme.link,
            tf("update.ready.title", &[("version", &next.to_string())]),
            tf("update.ready.text", &[("version", &current)]),
        ),
        Status::UpToDate => (
            IconName::Check,
            theme.success,
            t("update.up_to_date"),
            version,
        ),
        Status::Checking => (
            IconName::RefreshCw,
            theme.secondary_foreground,
            t("update.checking"),
            version,
        ),
        Status::Failed(_) => (
            IconName::X,
            theme.danger,
            t("update.failed.title"),
            update::describe(status),
        ),
        Status::Waiting { limited, .. } => (
            IconName::Clock,
            theme.warning,
            t(if *limited {
                "update.limited.title"
            } else {
                "update.unavailable.title"
            }),
            update::describe(status),
        ),
        Status::Skipped(_) => (
            IconName::TriangleAlert,
            theme.warning,
            version,
            update::describe(status),
        ),
        Status::Idle | Status::NotConfigured => (
            IconName::Info,
            theme.secondary_foreground,
            version,
            update::describe(status),
        ),
    }
}

/// O cartão de estado: diz uma coisa só e oferece a ação dela.
fn status_card(cx: &App) -> Div {
    let status = update::status(cx);
    let theme = cx.theme();
    let (icon, color, title, text) = describe(&status, cx);
    let ready = matches!(status, Status::Ready(_));
    let actions = match &status {
        Status::Ready(next) => {
            let url = format!("{RELEASES_URL}/tag/v{next}");
            Some(
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_3))
                    .mt(zoomed(cx, SPACE_3))
                    .child(
                        div().debug_selector(|| "update-restart".to_owned()).child(
                            Button::new("update-restart")
                                .primary()
                                .h(zoomed(cx, UPDATE_BUTTON))
                                .px(zoomed(cx, SETTINGS_BUTTON_PAD))
                                .rounded(px(RADIUS_MD))
                                .font_semibold()
                                .map(|button| labeled(button, t("update.restart"), cx))
                                .on_click(|_, window, cx| {
                                    run_command("update.restart", window, cx)
                                }),
                        ),
                    )
                    .child(
                        div()
                            .id("update-changes")
                            .h_flex()
                            .gap(zoomed(cx, 6.))
                            .cursor_pointer()
                            .text_size(zoomed(cx, TEXT_BODY))
                            .text_color(theme.link)
                            .child(tf("update.changes", &[("version", &next.to_string())]))
                            .child(Icon::new(IconName::ExternalLink).size(zoomed(cx, 14.)))
                            .on_click(move |_, _, cx| cx.open_url(&url)),
                    ),
            )
        }
        Status::Failed(_) => Some(
            div().mt(zoomed(cx, SPACE_3)).child(
                parts::button("update-retry", t("update.retry"), None, true, cx)
                    .on_click(|_, window, cx| run_command("update.check", window, cx)),
            ),
        ),
        _ => None,
    };
    let configured = status != Status::NotConfigured;
    let footer = configured.then(|| {
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_3))
            .py(zoomed(cx, SPACE_2P5))
            .px(zoomed(cx, SPACE_5))
            .border_t_1()
            .border_color(theme.border)
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(theme.muted_foreground)
            .child(
                div()
                    .flex_1()
                    .child(tf("update.last_check", &[("when", &last_check(cx))])),
            )
            .child(
                parts::button(
                    "update-check",
                    t("update.check_now"),
                    Some(IconName::RefreshCw),
                    false,
                    cx,
                )
                .h(zoomed(cx, 28.))
                .text_size(zoomed(cx, TEXT_SMALL))
                .on_click(|_, window, cx| run_command("update.check", window, cx)),
            )
    });
    parts::frame(cx)
        .mt(zoomed(cx, SPACE_5))
        .border_color(theme.input)
        .child(
            div()
                .h_flex()
                .items_start()
                .gap(zoomed(cx, SPACE_4))
                .p(zoomed(cx, SPACE_5))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(zoomed(cx, UPDATE_ICON_BOX))
                        .rounded(px(RADIUS_LG))
                        .bg(if ready {
                            crate::theme::found(cx)
                        } else {
                            theme.popover
                        })
                        .text_color(color)
                        .child(Icon::new(icon).size(zoomed(cx, 18.))),
                )
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap(zoomed(cx, SPACE_1))
                        .child(
                            div()
                                .text_size(zoomed(cx, TEXT_HEADING))
                                .font_semibold()
                                .child(title),
                        )
                        .child(
                            div()
                                .debug_selector(|| "settings-update-status".to_owned())
                                .text_size(zoomed(cx, TEXT_BODY))
                                .line_height(relative(1.5))
                                .text_color(theme.secondary_foreground)
                                .child(text),
                        )
                        .children(actions),
                ),
        )
        .children(footer)
}

/// A versão instalada, a disponível e de onde e quando as versões vêm.
fn details(cx: &App) -> Div {
    let status = update::status(cx);
    let theme = cx.theme();
    let dash = || SharedString::from("—");
    let (available, signature) = match &status {
        Status::Ready(next) => (
            tf(
                "update.available.downloaded",
                &[("version", &next.to_string())],
            ),
            Some(t("update.signature.checked")),
        ),
        Status::UpToDate => (t("update.available.none"), None),
        _ => (dash(), None),
    };
    let signature = match signature {
        Some(text) => div()
            .h_flex()
            .gap(zoomed(cx, 6.))
            .child(
                Icon::new(IconName::Check)
                    .size(zoomed(cx, 14.))
                    .text_color(theme.success),
            )
            .child(text)
            .into_any_element(),
        None => div().child(dash()).into_any_element(),
    };
    let schedule = if app::settings(cx).auto_update {
        t("update.schedule.auto")
    } else {
        t("update.schedule.manual")
    };
    let text = |value: SharedString| div().child(value).into_any_element();
    let label = |key: &str| t(key).into_any_element();
    parts::summary(
        Some(t("update.details")),
        [
            (
                label("update.installed"),
                text(update::version().to_string().into()),
            ),
            (label("update.available"), text(available)),
            (label("update.signature"), signature),
            (label("update.source"), text(t("update.source.github"))),
            (label("update.schedule"), text(schedule)),
            (label("update.last_check.label"), text(last_check(cx))),
        ],
        cx,
    )
}
