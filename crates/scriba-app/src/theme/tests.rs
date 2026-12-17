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
    assert_eq!(readable_foreground([0x34, 0x6b, 0xf1]), "#ffffff");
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
        assert_eq!(theme.background, rgb(0x000000).into());
        assert_eq!(theme.foreground, rgb(0xf1f3f7).into());
        assert_eq!(theme.popover, rgb(0x111111).into());
        assert_eq!(theme.muted_foreground, rgb(0xa3a3a3).into());
        assert_eq!(theme.accent, rgb(0x191a1d).into());
        assert_eq!(theme.border, rgb(0x242424).into());
        assert_eq!(theme.primary, rgb(0x346bf1).into());
        assert_eq!(theme.success, rgb(0x00bc7d).into());
        assert_eq!(theme.warning, rgb(0xfe9a00).into());
        assert_eq!(theme.danger, rgb(0xfb2c36).into());
        assert_eq!(theme.info, rgb(0x2b7fff).into());

        apply(&chosen(ThemeChoice::Light, None), None, cx);
        let theme = cx.theme();
        assert!(!theme.is_dark());
        assert_eq!(theme.background, rgb(0xfcfcfc).into());
        assert_eq!(theme.sidebar, rgb(0xfafafa).into());
        assert_eq!(theme.border, rgb(0xe4e4e7).into());
        assert_eq!(theme.input, rgb(0xd4d4d8).into());
        assert_eq!(theme.primary, rgb(0x1b4ed8).into());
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
        assert_eq!(cx.theme().primary, rgb(0x346bf1).into());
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
        assert_eq!(cx.theme().accent, rgb(0xf4f4f5).into());
        assert_eq!(highlight(cx), rgb(0xaabbcc).into());
        assert_eq!(heading(cx), rgb(0x223344).into());
        apply(&chosen(ThemeChoice::Dark, None), None, cx);
        assert_eq!(cx.theme().primary, rgb(0x346bf1).into());
        assert_eq!(highlight(cx), rgb(0x5a4800).into());
        assert_eq!(heading(cx), rgb(0xf1f3f7).into());
    });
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
