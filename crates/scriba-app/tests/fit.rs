//! Os botões das configurações na janela mínima, nos dois idiomas. Fica num
//! binário à parte, com um teste só: o idioma é global ao processo.

use gpui_kit::{Bounds, Pixels, TestAppContext, VisualTestContext, px, size};
use scriba_app::app;
use scriba_app::settings::LanguageChoice;
use scriba_app::settings_page::SettingsView;
use scriba_shell::testing::{self, *};

/// As posições das páginas no menu das configurações.
const FILES: usize = 2;
const KEYBOARD: usize = 7;

fn measure<const N: usize>(
    cx: &mut VisualTestContext,
    width: f32,
    selectors: [&'static str; N],
) -> [Bounds<Pixels>; N] {
    cx.simulate_resize(size(px(width), px(420.)));
    settle(cx);
    selectors.map(|selector| cx.debug_bounds(selector).expect(selector))
}

/// Dentro de `page` e do mesmo tamanho que tinha na janela larga: nem cortado
/// pelo cartão, nem encolhido.
fn assert_whole(wide: &Bounds<Pixels>, narrow: &Bounds<Pixels>, page: &Bounds<Pixels>) {
    assert_eq!(wide.size, narrow.size);
    assert!(narrow.left() >= page.left(), "{narrow:?} {page:?}");
    assert!(narrow.right() <= page.right(), "{narrow:?} {page:?}");
}

#[gpui_kit::test]
fn the_settings_buttons_fit_the_minimum_window(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (shell, cx) = testing::open(cx, scriba_app::init, pt_br_settings(), dir.path());
    let run = |cx: &mut VisualTestContext, command| {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                scriba_app::commands::shell::run(shell, command, window, cx);
            });
        });
        settle(cx);
    };
    run(cx, "settings.open");
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    let settings = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    settle(cx);
    for language in [LanguageChoice::PtBr, LanguageChoice::En] {
        cx.update(|_, cx| {
            app::update_settings(cx, |settings| settings.appearance.language = language);
        });
        let show = |cx: &mut VisualTestContext, page| {
            cx.update(|_, cx| settings.update(cx, |view, cx| view.select(page, cx)));
            settle(cx);
        };

        show(cx, FILES);
        let row = ["vault-row", "vault-reveal", "vault-switch"];
        let wide = measure(cx, 1900., row);
        let narrow = measure(cx, 640., row);
        for index in [1, 2] {
            assert_whole(&wide[index], &narrow[index], &narrow[0]);
        }

        show(cx, KEYBOARD);
        let bar = ["settings-page", "keyboard-search", "reset-all", "open-file"];
        let wide = measure(cx, 1900., bar);
        let narrow = measure(cx, 640., bar);
        assert_eq!(wide[1].size.width, px(360.));
        for index in [2, 3] {
            assert_eq!(wide[index].center().y, wide[1].center().y);
            assert_whole(&wide[index], &narrow[index], &narrow[0]);
        }
    }

    // Com os dois painéis abertos, o menu vai para cima da página e volta.
    let menu = ["settings-page", "settings-menu-0"];
    let wide = measure(cx, 1900., menu);
    assert!(wide[1].right() <= wide[0].left(), "{wide:?}");
    run(cx, "view.toggle_right_sidebar");
    let narrow = measure(cx, 1100., menu);
    assert!(narrow[1].bottom() <= narrow[0].top(), "{narrow:?}");
    assert!(narrow[0].size.width > px(400.), "{narrow:?}");
    assert_eq!(measure(cx, 1900., menu)[1].size, wide[1].size);
}
