//! Os botões das configurações na janela mínima, nos dois idiomas. Fica num
//! binário à parte, com um teste só: o idioma é global ao processo.
//!
//! A barra lateral fica fechada: aberta, ela e o menu das configurações não
//! deixam largura nenhuma para a página na janela mínima.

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
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            scriba_app::commands::shell::run(shell, "settings.open", window, cx);
            scriba_app::commands::shell::run(shell, "view.toggle_sidebar", window, cx);
        });
    });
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
        let bar = ["keyboard-search", "reset-all", "open-file"];
        let wide = measure(cx, 1900., bar);
        // Sozinha na linha e encolhida, a busca tem a largura da página.
        let narrow = measure(cx, 640., bar);
        assert_eq!(wide[0].size.width, px(360.));
        for index in [1, 2] {
            assert_eq!(wide[index].center().y, wide[0].center().y);
            assert_whole(&wide[index], &narrow[index], &narrow[0]);
        }
    }
}
