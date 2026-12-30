use gpui_kit::component::Colorize as _;
use gpui_kit::{TestAppContext, rgb};

use super::*;

fn chosen(theme: ThemeChoice, accent: Option<&str>) -> Appearance {
    Appearance {
        theme,
        accent: accent.map(str::to_owned),
        ..Appearance::default()
    }
}

/// O Kit aplica alfa no fundo do item ativo; a cor do token é a opaca.
fn opaque(color: Hsla) -> Hsla {
    Hsla { a: 1.0, ..color }
}

#[test]
fn only_six_digit_hex_colors_are_accepted() {
    assert_eq!(parse_hex("#0a1BfF"), Some([10, 27, 255]));
    for invalid in ["", "0a1bff", "#fff", "#12345g", "#1234567", "#ção12"] {
        assert_eq!(parse_hex(invalid), None, "{invalid}");
    }
}

#[test]
fn foreground_over_the_accent_stays_readable() {
    assert_eq!(readable_foreground([0x1b, 0x4e, 0xd8]), "#ffffff");
    assert_eq!(readable_foreground([0xea, 0x58, 0x0c]), "#000000");
    assert_eq!(readable_foreground([0xc2, 0x41, 0x0c]), "#ffffff");
    assert_eq!(readable_foreground([0xfd, 0xe0, 0x47]), "#000000");
    assert_eq!(readable_foreground([0, 0, 0]), "#ffffff");
    assert_eq!(readable_foreground([255, 255, 255]), "#000000");
}

#[test]
fn the_system_choice_follows_the_window_appearance() {
    use WindowAppearance::{Dark, Light, VibrantDark};
    assert!(resolve_mode(ThemeChoice::System, Dark).is_dark());
    assert!(resolve_mode(ThemeChoice::System, VibrantDark).is_dark());
    assert!(!resolve_mode(ThemeChoice::System, Light).is_dark());
    assert!(!resolve_mode(ThemeChoice::Light, Dark).is_dark());
    assert!(resolve_mode(ThemeChoice::Dark, Light).is_dark());
}

#[gpui_kit::test]
fn the_design_tokens_reach_the_active_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply(&chosen(ThemeChoice::Dark, None), None, cx);
        let theme = cx.theme();
        assert!(theme.is_dark());
        assert_eq!(theme.background, rgb(0x0b0b0c).into());
        assert_eq!(theme.foreground, rgb(0xececef).into());
        assert_eq!(theme.popover, rgb(0x19191c).into());
        assert_eq!(theme.muted_foreground, rgb(0x8e8e96).into());
        assert_eq!(theme.accent, rgb(0x222226).into());
        assert_eq!(theme.border, rgb(0x26262a).into());
        assert_eq!(opaque(theme.list_active), rgb(0x2c2c31).into());
        assert_eq!(theme.secondary_foreground, rgb(0xb6b6bd).into());
        assert_eq!(theme.primary, rgb(0xc2410c).into());
        assert_eq!(theme.primary_foreground, rgb(0xffffff).into());
        assert_eq!(theme.ring, rgb(0xea580c).into());
        assert_eq!(theme.link, rgb(0xf97316).into());
        assert_eq!(theme.success, rgb(0x00bc7d).into());
        assert_eq!(theme.warning, rgb(0xfe9a00).into());
        assert_eq!(theme.danger, rgb(0xff5c63).into());
        assert_eq!(theme.info, rgb(0x5b9dff).into());

        apply(&chosen(ThemeChoice::Light, None), None, cx);
        let theme = cx.theme();
        assert!(!theme.is_dark());
        assert_eq!(theme.background, rgb(0xffffff).into());
        assert_eq!(theme.sidebar, rgb(0xf6f6f4).into());
        assert_eq!(theme.border, rgb(0xe3e3df).into());
        assert_eq!(theme.input, rgb(0xc9c9c4).into());
        assert_eq!(theme.primary, rgb(0xc2410c).into());
        assert_eq!(theme.link, rgb(0xc2410c).into());
        assert_eq!(opaque(theme.list_active), rgb(0xe1e1de).into());
        assert_eq!(theme.success, rgb(0x007f55).into());
        assert_eq!(theme.warning, rgb(0xa65200).into());
        assert_eq!(theme.warning_foreground, rgb(0xffffff).into());
        assert_eq!(theme.danger, rgb(0xd11f2a).into());
    });
}

#[gpui_kit::test]
fn the_accent_replaces_primary_and_can_be_changed_again(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply(&chosen(ThemeChoice::Dark, Some("#16a34a")), None, cx);
        assert_eq!(cx.theme().primary, rgb(0x16a34a).into());
        assert_eq!(cx.theme().ring, rgb(0x16a34a).into());
        apply(&chosen(ThemeChoice::Dark, Some("#db2777")), None, cx);
        assert_eq!(cx.theme().primary, rgb(0xdb2777).into());
        apply(&chosen(ThemeChoice::Dark, Some("lixo")), None, cx);
        assert_eq!(cx.theme().primary, rgb(0xc2410c).into());
        let _ = cx.theme().primary.to_hex();
    });
}

#[gpui_kit::test]
fn the_highlight_color_follows_the_mode(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply(&chosen(ThemeChoice::Light, None), None, cx);
        assert_eq!(highlight(cx), rgb(0xfff1a1).into());
        apply(&chosen(ThemeChoice::Dark, None), None, cx);
        assert_eq!(highlight(cx), rgb(0x5a4800).into());
    });
}

#[gpui_kit::test]
fn every_callout_group_has_a_theme_token_in_both_modes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        for choice in [ThemeChoice::Light, ThemeChoice::Dark] {
            apply(&chosen(choice, None), None, cx);
            let theme = cx.theme();
            let tokens = [
                theme.info,
                theme.success,
                theme.warning,
                theme.danger,
                theme.muted_foreground,
            ];
            for kind in CalloutKind::ALL {
                assert!(tokens.contains(&callout_color(kind, cx)), "{kind:?}");
            }
            assert_eq!(callout_color(CalloutKind::Warning, cx), theme.warning);
        }
    });
}

#[gpui_kit::test]
fn the_theme_file_changes_only_the_mode_it_names(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(tokens::parse(
            r##"{ "light": { "accent": "#e11d48", "highlight": "#aabbcc", "heading": "#223344" } }"##,
        ));
        apply(&chosen(ThemeChoice::Light, Some("#16a34a")), None, cx);
        assert_eq!(cx.theme().primary, rgb(0xe11d48).into());
        assert_eq!(cx.theme().ring, rgb(0xe11d48).into());
        assert_eq!(cx.theme().primary_foreground, rgb(0xffffff).into());
        assert_eq!(cx.theme().accent, rgb(0xececea).into());
        assert_eq!(highlight(cx), rgb(0xaabbcc).into());
        assert_eq!(heading(cx), rgb(0x223344).into());
        apply(&chosen(ThemeChoice::Dark, None), None, cx);
        assert_eq!(cx.theme().primary, rgb(0xc2410c).into());
        assert_eq!(highlight(cx), rgb(0x5a4800).into());
        assert_eq!(heading(cx), rgb(0xececef).into());
    });
}

#[gpui_kit::test]
fn the_theme_file_can_set_selected(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        cx.set_global(tokens::parse(r##"{ "dark": { "selected": "#123456" } }"##));
        apply(&chosen(ThemeChoice::Dark, None), None, cx);
        assert_eq!(opaque(cx.theme().list_active), rgb(0x123456).into());
    });
}

#[test]
fn the_example_keeps_the_default_ring_primary_and_link() {
    let file = tokens::parse(&tokens::example_json());
    for dark in [false, true] {
        let reread = Colors::resolved(dark, file.mode(dark), None);
        let defaults = Colors::defaults(dark);
        assert_eq!(reread.ring, defaults.ring);
        assert_eq!(reread.primary, defaults.primary);
        assert_eq!(reread.link, defaults.link);
    }
}

#[test]
fn the_defaults_match_the_foundations_table() {
    let sample = |dark| {
        let c = Colors::defaults(dark);
        [
            c.background,
            c.sidebar,
            c.hover,
            c.border,
            c.muted_foreground,
        ]
    };
    assert_eq!(
        sample(true),
        ["#0b0b0c", "#111113", "#222226", "#26262a", "#8e8e96"]
    );
    assert_eq!(
        sample(false),
        ["#ffffff", "#f6f6f4", "#ececea", "#e3e3df", "#6a6a72"]
    );
    assert_eq!(ACCENT_PRESETS[0], "#ea580c");
}

#[gpui_kit::test]
fn zoom_scales_the_rem_size(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let mut appearance = chosen(ThemeChoice::Dark, None);
        appearance.zoom = 1.5;
        appearance.ui_font_size = 14.0;
        apply(&appearance, None, cx);
        assert_eq!(cx.theme().font_size, gpui_kit::px(21.0));
        apply(&Appearance::default(), None, cx);
        assert_eq!(cx.theme().font_size, gpui_kit::px(UI_FONT_SIZE));
    });
}

#[gpui_kit::test]
fn the_notices_fit_their_text_at_any_zoom(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let mut appearance = Appearance::default();
        apply(&appearance, None, cx);
        let notices = &cx.theme().notification;
        assert_eq!(notices.width, gpui_kit::px(470.0));
        // Sobre a barra de status, no canto de baixo, longe dos botões do alto.
        assert_eq!(notices.placement, gpui_kit::Anchor::BottomRight);
        assert_eq!(notices.margins.right, gpui_kit::px(24.0));
        assert_eq!(notices.margins.bottom, gpui_kit::px(52.0));
        appearance.zoom = 1.5;
        apply(&appearance, None, cx);
        assert_eq!(cx.theme().notification.width, gpui_kit::px(705.0));
    });
}
