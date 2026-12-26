//! O menu de contexto do trilho e da barra de estado: marca os itens e move o clicado.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::i18n::t;
use crate::settings::bars::{Bar, move_down, move_up, toggle};

/// O menu da barra; `clicked` é o item sob o clique, se houver.
pub(super) fn bar_menu(
    bar: Bar,
    clicked: Option<&'static str>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, cx| {
        let shown = bar.shown(cx);
        let action = |label: &str,
                      disabled: bool,
                      id: &'static str,
                      edit: fn(&[&str], &str) -> Vec<String>| {
            PopupMenuItem::new(t(label))
                .disabled(disabled)
                .on_click(move |_, _, cx| bar.change(cx, id, edit))
        };
        let menu = bar.items(cx).into_iter().fold(menu, |menu, item| {
            let checked = shown.contains(&item.id);
            menu.item(action(item.title_key, false, item.id, toggle).checked(checked))
        });
        let Some(id) = clicked.filter(|id| shown.contains(id)) else {
            return menu;
        };
        let position = shown.iter().position(|shown| *shown == id);
        menu.separator()
            .item(action("menu.move_up", position == Some(0), id, move_up))
            .item(action(
                "menu.move_down",
                position.is_some_and(|index| index + 1 == shown.len()),
                id,
                move_down,
            ))
    }
}
