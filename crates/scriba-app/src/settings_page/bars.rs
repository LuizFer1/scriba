//! As listas da ribbon e da barra de estado: caixa por item e botões de ordem.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::setting::{SettingGroup, SettingItem};
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::*;

use super::search::keywords;
use crate::i18n::t;
use crate::settings::bars::{Bar, move_down, move_up, toggle};
use crate::workspace::{STATUS_ITEMS, rail_items};

type Items = Vec<(&'static str, &'static str)>;

pub(super) fn bars_group() -> SettingGroup {
    SettingGroup::new()
        .title(t("settings.group.bars"))
        .item(bar_item(Bar::Ribbon, "settings.ribbon", |cx| {
            rail_items(cx)
        }))
        .item(bar_item(Bar::Status, "settings.status_bar", |_| {
            STATUS_ITEMS.to_vec()
        }))
}

fn bar_item(bar: Bar, title_key: &'static str, items: fn(&App) -> Items) -> SettingItem {
    let mut words = keywords(title_key, Some("settings.bars.help"));
    words.extend(STATUS_ITEMS.iter().map(|(_, key)| t(key)));
    SettingItem::render(move |_, _, cx| bar_list(bar, title_key, items(cx), cx)).keywords(words)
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
            div()
                .h_flex()
                .gap_2()
                .items_center()
                .child(
                    Checkbox::new(SharedString::from(format!("bar-{title_key}-{id}")))
                        .checked(position.is_some())
                        .label(t(key))
                        .on_click(move |_, _, cx| bar.change(cx, &edit_ids, id, toggle)),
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
        .gap_1()
        .child(div().child(t(title_key)))
        .children(rows)
}
