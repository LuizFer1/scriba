//! As listas da ribbon e da barra de estado: caixa por item e botões de ordem.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::*;

use super::model::{Row, Section, keywords};
use super::parts;
use crate::app::zoomed;
use crate::i18n::t;
use crate::settings::bars::{Bar, move_down, move_up, toggle};
use crate::theme::metrics::SETTINGS_SELECT;
use crate::workspace::{rail_items, status_items};

type Items = Vec<(&'static str, &'static str)>;

pub(super) fn section(cx: &App) -> Section {
    Section::card(
        "settings.group.bars",
        vec![
            bar_row(Bar::Ribbon, "settings.ribbon", rail_items, cx),
            bar_row(Bar::Status, "settings.status_bar", status_items, cx),
        ],
    )
}

fn bar_row(bar: Bar, title_key: &'static str, items: fn(&App) -> Items, cx: &App) -> Row {
    let mut words = keywords(title_key, Some("settings.bars.help"));
    words.extend(status_items(cx).into_iter().map(|(_, key)| t(key)));
    Row::new(words, move |_, cx| {
        let list = bar_list(bar, title_key, items(cx), cx).into_any_element();
        let help = parts::help(t("settings.bars.help"), cx).into_any_element();
        parts::option_row(t(title_key), Some(help), list, cx).items_start()
    })
}

/// Os itens mostrados, na ordem, e depois os ocultos.
fn bar_list(bar: Bar, title_key: &str, items: Items, cx: &App) -> impl IntoElement + use<> {
    let ids: Vec<&'static str> = items.iter().map(|(id, _)| *id).collect();
    let shown = bar.shown(cx, &ids);
    let hidden = items.iter().filter(|(id, _)| !shown.contains(id));
    let rows: Vec<AnyElement> = shown
        .iter()
        .filter_map(|id| items.iter().find(|(known, _)| known == id))
        .chain(hidden)
        .map(|&(id, key)| {
            let position = shown.iter().position(|known| *known == id);
            let last = shown.len().saturating_sub(1);
            let ids = ids.clone();
            let step = |suffix: &str, icon: IconName, tip: &str, disabled: bool, edit| {
                let ids = ids.clone();
                Button::new(SharedString::from(format!("bar-{title_key}-{id}-{suffix}")))
                    .ghost()
                    .xsmall()
                    .icon(icon)
                    .tooltip(t(tip))
                    .disabled(disabled)
                    .on_click(move |_, _, cx| bar.change(cx, &ids, id, edit))
            };
            let edit_ids = ids.clone();
            // A caixa ocupa a sobra, para as setas formarem uma coluna.
            div()
                .h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    div().flex_1().child(
                        Checkbox::new(SharedString::from(format!("bar-{title_key}-{id}")))
                            .checked(position.is_some())
                            .label(t(key))
                            .on_click(move |_, _, cx| bar.change(cx, &edit_ids, id, toggle)),
                    ),
                )
                .child(step(
                    "up",
                    IconName::ChevronUp,
                    "menu.move_up",
                    position.is_none_or(|index| index == 0),
                    move_up,
                ))
                .child(step(
                    "down",
                    IconName::ChevronDown,
                    "menu.move_down",
                    position.is_none_or(|index| index == last),
                    move_down,
                ))
                .into_any_element()
        })
        .collect();
    div()
        .v_flex()
        .w(zoomed(cx, SETTINGS_SELECT))
        .gap_1()
        .children(rows)
}
