//! O aviso de um arquivo cujo plugin está desligado.

use gpui_kit::{KeyUpEvent, Keystroke};

use super::plugins::{TABLE, blocks_vault, has_table_tab, turn, with_plugin_off};
use super::*;

/// Enter como num teclado: o botão só age quando a tecla sobe.
pub(super) fn press_enter(cx: &mut VisualTestContext) {
    keys(cx, "enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    settle(cx);
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_notice_turns_the_plugin_on(cx: &mut TestAppContext) {
    let dir = blocks_vault();
    let (shell, cx) = open(cx, with_plugin_off("bases"), dir.path());
    open_note(&shell, cx, "x.base");
    let tab = shell.read_with(cx, |shell, _| shell.active_tab_id());

    // Sem texto à vista, não há modo nem cursor.
    for hidden in ["header-mode-live", "status-cursor"] {
        assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
    }

    // O teclado começa no botão de ligar.
    press_enter(cx);
    assert!(cx.debug_bounds("disabled-file").is_none());
    assert!(has_table_tab(&shell, cx));
    assert_eq!(shell.read_with(cx, |shell, _| shell.active_tab_id()), tab);
    assert!(cx.update(|_, cx| app::settings(cx).plugins["bases"]));

    // E com o mouse.
    turn(cx, "bases", false);
    click(cx, "disabled-file-turn-on");
    assert!(has_table_tab(&shell, cx));
    assert_eq!(content(&dir, "x.base"), TABLE);

    // Tab leva ao outro botão, e o teclado segue para o texto.
    turn(cx, "bases", false);
    keys(cx, "tab");
    press_enter(cx);
    type_text(cx, "z");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert!(text.is_some_and(|text| text.contains('z')));
    for shown in ["header-mode-live", "status-cursor"] {
        assert!(cx.debug_bounds(shown).is_some(), "{shown}");
    }
}
