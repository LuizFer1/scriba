//! O menu de contexto do trilho e da barra de estado: marca os itens e move o clicado.

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;

use crate::i18n::t;
use crate::settings::bars::{Bar, move_down, move_up, toggle};

/// Os itens da barra: id e chave do nome.
pub(crate) type Items = Vec<(&'static str, &'static str)>;

/// O menu da barra; `clicked` é o item sob o clique, se houver.
pub(super) fn bar_menu(
    bar: Bar,
    items: Items,
    clicked: Option<&'static str>,
) -> impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static {
    move |menu, _, cx| {
        let ids: Vec<&'static str> = items.iter().map(|(id, _)| *id).collect();
        let shown = bar.shown(cx, &ids);
        let action = |label: &str,
                      disabled: bool,
                      id: &'static str,
                      edit: fn(&[&str], &str) -> Vec<String>| {
            let ids = ids.clone();
            PopupMenuItem::new(t(label))
                .disabled(disabled)
                .on_click(move |_, _, cx| bar.change(cx, &ids, id, edit))
        };
        let menu = items.iter().fold(menu, |menu, (id, key)| {
            menu.item(action(key, false, id, toggle).checked(shown.contains(id)))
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
