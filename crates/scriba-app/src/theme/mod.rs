//! O tema do Scriba, claro e escuro, registrado no sistema de temas do GPUI Kit (D21).
//!
//! As views leem cores só de `cx.theme()`; os valores ficam todos aqui.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Hsla, Window, WindowAppearance};
use scriba_core::preview::CalloutKind;
use serde_json::json;

use crate::settings::{Appearance, ThemeChoice};

/// Cores de destaque oferecidas nas configurações; a primeira é o padrão do tema.
pub const ACCENT_PRESETS: [&str; 6] = [
    "#2563eb", "#7c3aed", "#0d9488", "#16a34a", "#ea580c", "#db2777",
];

/// Tamanho base (rem) da interface; o texto compacto (`text_sm`) fica em ~13 px.
pub const UI_FONT_SIZE: f32 = 15.0;

/// Altura única dos cabeçalhos de painel e das barras laterais.
pub const HEADER_HEIGHT: f32 = 36.;

struct Palette {
    background: &'static str,
    foreground: &'static str,
    surface: &'static str,
    sidebar: &'static str,
    muted: &'static str,
    muted_foreground: &'static str,
    hover: &'static str,
    border: &'static str,
    input: &'static str,
    primary: &'static str,
    overlay: &'static str,
    scrollbar_thumb: &'static str,
    /// Fundo do texto `==realçado==`.
    highlight: &'static str,
}

const DARK: Palette = Palette {
    background: "#000000",
    foreground: "#f1f3f7",
    surface: "#111111",
    sidebar: "#000000",
    muted: "#0a0a0a",
    muted_foreground: "#a3a3a3",
    hover: "#191a1d",
    border: "#ffffff14",
    input: "#ffffff1c",
    primary: "#346bf1",
    overlay: "#000000a6",
    scrollbar_thumb: "#ffffff29",
    highlight: "#5a4800",
};

const LIGHT: Palette = Palette {
    background: "#fcfcfc",
    foreground: "#18181b",
    surface: "#ffffff",
    sidebar: "#fafafa",
    muted: "#fafafa",
    muted_foreground: "#71717b",
    hover: "#f4f4f5",
    border: "#e4e4e7",
    input: "#d4d4d8",
    primary: "#1b4ed8",
    overlay: "#00000033",
    scrollbar_thumb: "#a1a1aa99",
    highlight: "#fff1a1",
};

/// Lê `#rrggbb`; qualquer outra coisa é recusada.
pub fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let digits = value.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

/// Texto legível (preto ou branco) sobre a cor dada.
pub fn readable_foreground(background: [u8; 3]) -> &'static str {
    let linear = |channel: u8| {
        let value = f32::from(channel) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let [r, g, b] = background.map(linear);
    let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    // Branco enquanto tiver o contraste mínimo de componentes (3:1).
    if 1.05 / (luminance + 0.05) >= 3.0 {
        "#ffffff"
    } else {
        "#000000"
    }
}

/// Modo efetivo para a escolha do usuário e a aparência do sistema.
pub fn resolve_mode(choice: ThemeChoice, system: WindowAppearance) -> ThemeMode {
    match choice {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => ThemeMode::from(system),
    }
}

/// A configuração de tema de um modo, com a cor de destaque escolhida.
fn config(mode: ThemeMode, appearance: &Appearance) -> ThemeConfig {
    let accent = appearance.accent.as_deref();
    let palette = if mode.is_dark() { &DARK } else { &LIGHT };
    let (primary, on_primary) = match accent.and_then(|value| Some((value, parse_hex(value)?))) {
        Some((value, rgb)) => (value.to_owned(), readable_foreground(rgb)),
        None => (palette.primary.to_owned(), "#ffffff"),
    };
    let selection = format!("{primary}4d");
    let transparent = "#00000000";
    let colors: serde_json::Map<String, serde_json::Value> = [
        ("background", palette.background),
        ("foreground", palette.foreground),
        ("border", palette.border),
        ("input.border", palette.input),
        ("muted.background", palette.muted),
        ("muted.foreground", palette.muted_foreground),
        ("accent.background", palette.hover),
        ("accent.foreground", palette.foreground),
        ("secondary.background", palette.hover),
        ("secondary.foreground", palette.foreground),
        ("popover.background", palette.surface),
        ("popover.foreground", palette.foreground),
        ("group_box.background", palette.surface),
        ("primary.background", &primary),
        ("primary.foreground", on_primary),
        ("ring", &primary),
        ("caret", palette.foreground),
        ("link", &primary),
        ("selection.background", &selection),
        ("success.background", "#00bc7d"),
        ("warning.background", "#fe9a00"),
        ("danger.background", "#fb2c36"),
        ("info.background", "#2b7fff"),
        ("success.foreground", "#ffffff"),
        ("warning.foreground", "#000000"),
        ("danger.foreground", "#ffffff"),
        ("info.foreground", "#ffffff"),
        ("sidebar.background", palette.sidebar),
        ("sidebar.foreground", palette.foreground),
        ("sidebar.border", palette.border),
        ("sidebar.accent.background", palette.hover),
        ("sidebar.accent.foreground", palette.foreground),
        ("title_bar.background", palette.sidebar),
        ("title_bar.border", palette.border),
        ("status_bar.background", palette.sidebar),
        ("status_bar.border", palette.border),
        ("tab.background", transparent),
        ("tab.foreground", palette.muted_foreground),
        ("tab.active.background", palette.hover),
        ("tab.active.foreground", palette.foreground),
        ("tab_bar.background", palette.sidebar),
        ("list.hover.background", palette.hover),
        ("list.active.background", palette.hover),
        ("list.active.border", transparent),
        ("scrollbar.background", transparent),
        ("scrollbar.thumb.background", palette.scrollbar_thumb),
        ("window.border", palette.border),
        ("overlay", palette.overlay),
    ]
    .into_iter()
    .map(|(key, value): (&str, &str)| (key.to_owned(), value.into()))
    .collect();
    let mut value = json!({
        "name": if mode.is_dark() { "Scriba Dark" } else { "Scriba Light" },
        "mode": if mode.is_dark() { "dark" } else { "light" },
        "font.size": appearance.ui_font_size * appearance.zoom,
        "radius": 6,
        "radius.lg": 8,
        "colors": colors,
    });
    if let Some(family) = &appearance.ui_font {
        value["font.family"] = family.as_str().into();
    }
    // Todas as chaves são fixas e do esquema; um erro aqui é pego pelos testes.
    serde_json::from_value(value).unwrap_or_default()
}

/// Instala e ativa o tema, com a cor de destaque, o zoom e a fonte da interface.
pub fn apply(appearance: &Appearance, window: Option<&mut Window>, cx: &mut App) {
    let system = match &window {
        Some(window) => window.appearance(),
        None => cx.window_appearance(),
    };
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let mut theme = config(mode, appearance);
        let registry = ThemeRegistry::global(cx);
        let base = if mode.is_dark() {
            registry.default_dark_theme()
        } else {
            registry.default_light_theme()
        };
        // Realce de sintaxe do tema padrão sobre o nosso fundo.
        theme.highlight = base.highlight.clone();
        if let Some(highlight) = &mut theme.highlight {
            let palette = if mode.is_dark() { &DARK } else { &LIGHT };
            highlight.editor_background = Some(swatch(palette.background));
            highlight.editor_foreground = Some(swatch(palette.foreground));
        }
        let global = Theme::global_mut(cx);
        if mode.is_dark() {
            global.dark_theme = Rc::new(theme);
        } else {
            global.light_theme = Rc::new(theme);
        }
    }
    Theme::change(resolve_mode(appearance.theme, system), window, cx);
}

/// O fundo do texto realçado (`==x==`) no modo ativo do tema.
pub fn highlight(cx: &App) -> Hsla {
    let palette = if cx.theme().is_dark() { &DARK } else { &LIGHT };
    swatch(palette.highlight)
}

/// A cor de um grupo de callout: um token de estado do tema, ou o neutro.
pub fn callout_color(kind: CalloutKind, cx: &App) -> Hsla {
    let theme = cx.theme();
    match kind {
        CalloutKind::Info | CalloutKind::Note | CalloutKind::Todo => theme.info,
        CalloutKind::Tip | CalloutKind::Success => theme.success,
        CalloutKind::Warning | CalloutKind::Question => theme.warning,
        CalloutKind::Danger | CalloutKind::Failure | CalloutKind::Bug => theme.danger,
        CalloutKind::Quote | CalloutKind::Abstract | CalloutKind::Example => theme.muted_foreground,
    }
}

/// A cor de um preset, para desenhar as amostras nas configurações.
pub fn swatch(hex: &str) -> Hsla {
    let [r, g, b] = parse_hex(hex).unwrap_or_default();
    gpui_kit::rgb(u32::from_be_bytes([0, r, g, b])).into()
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::Colorize as _;
    use gpui_kit::{TestAppContext, rgb, rgba};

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
            assert_eq!(theme.border, rgba(0xffffff14).into());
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
}
