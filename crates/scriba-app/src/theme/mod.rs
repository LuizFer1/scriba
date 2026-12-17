//! O tema do Scriba, claro e escuro, registrado no sistema de temas do GPUI Kit (D21).
//!
//! As views leem cores só de `cx.theme()`; os valores ficam todos aqui.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{App, Global, Hsla, Window, WindowAppearance};
use scriba_core::preview::CalloutKind;
use serde_json::json;

use crate::settings::{Appearance, ThemeChoice};

pub mod tokens;
pub mod watch;

use tokens::TokenFile;

/// Cores de destaque oferecidas nas configurações; a primeira é o padrão do tema.
pub const ACCENT_PRESETS: [&str; 6] = [
    "#2563eb", "#7c3aed", "#0d9488", "#16a34a", "#ea580c", "#db2777",
];

/// Tamanho base (rem) da interface; o texto compacto (`text_sm`) fica em ~13 px.
pub const UI_FONT_SIZE: f32 = 15.0;

/// Altura única dos cabeçalhos de painel e das barras laterais.
pub const HEADER_HEIGHT: f32 = 36.;

/// As cores resolvidas de um modo: fonte única de `config` e das leituras de cor.
struct Colors {
    background: String,
    foreground: String,
    surface: String,
    sidebar: String,
    muted: String,
    muted_foreground: String,
    hover: String,
    border: String,
    input: String,
    primary: String,
    /// Cor dos links (padrão: o destaque).
    link: String,
    /// Cor dos títulos do editor (padrão: o texto).
    heading: String,
    /// Fundo da seleção, sem o alfa (padrão: o destaque).
    selection: String,
    /// Fundo da barra de status (padrão: o da barra lateral).
    status_bar: String,
    overlay: String,
    scrollbar_thumb: String,
    /// Fundo do texto `==realçado==`.
    highlight: String,
    success: String,
    warning: String,
    danger: String,
    info: String,
    /// Uma cor por grupo de callout, na ordem de `CalloutKind::ALL`.
    callouts: [String; CalloutKind::ALL.len()],
}

/// Cores dos dois modos, guardadas pelo `apply` para as leituras de `highlight` e callouts.
struct ThemeColors {
    light: Colors,
    dark: Colors,
}

impl Global for ThemeColors {}

impl Colors {
    /// Os padrões de um modo; os callouts usam os tokens de estado (P21).
    fn defaults(dark: bool) -> Self {
        let s = String::from;
        let (success, warning, danger, info) =
            (s("#00bc7d"), s("#fe9a00"), s("#fb2c36"), s("#2b7fff"));
        let mut colors = if dark {
            Self {
                background: s("#000000"),
                foreground: s("#f1f3f7"),
                surface: s("#111111"),
                sidebar: s("#000000"),
                muted: s("#0a0a0a"),
                muted_foreground: s("#a3a3a3"),
                hover: s("#191a1d"),
                border: s("#242424"),
                input: s("#ffffff1c"),
                primary: s("#346bf1"),
                link: String::new(),
                heading: String::new(),
                selection: String::new(),
                status_bar: String::new(),
                overlay: s("#000000a6"),
                scrollbar_thumb: s("#ffffff29"),
                highlight: s("#5a4800"),
                success,
                warning,
                danger,
                info,
                callouts: Default::default(),
            }
        } else {
            Self {
                background: s("#fcfcfc"),
                foreground: s("#18181b"),
                surface: s("#ffffff"),
                sidebar: s("#fafafa"),
                muted: s("#fafafa"),
                muted_foreground: s("#71717b"),
                hover: s("#f4f4f5"),
                border: s("#e4e4e7"),
                input: s("#d4d4d8"),
                primary: s("#1b4ed8"),
                link: String::new(),
                heading: String::new(),
                selection: String::new(),
                status_bar: String::new(),
                overlay: s("#00000033"),
                scrollbar_thumb: s("#a1a1aa99"),
                highlight: s("#fff1a1"),
                success,
                warning,
                danger,
                info,
                callouts: Default::default(),
            }
        };
        colors.link = colors.primary.clone();
        colors.selection = colors.primary.clone();
        colors.heading = colors.foreground.clone();
        colors.status_bar = colors.sidebar.clone();
        colors.callouts = CalloutKind::ALL.map(|kind| match kind {
            CalloutKind::Info | CalloutKind::Note | CalloutKind::Todo => colors.info.clone(),
            CalloutKind::Tip | CalloutKind::Success => colors.success.clone(),
            CalloutKind::Warning | CalloutKind::Question => colors.warning.clone(),
            CalloutKind::Danger | CalloutKind::Failure | CalloutKind::Bug => colors.danger.clone(),
            CalloutKind::Quote | CalloutKind::Abstract | CalloutKind::Example => {
                colors.muted_foreground.clone()
            }
        });
        colors
    }
}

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

/// A configuração de tema de um modo, a partir das cores já resolvidas.
fn config(mode: ThemeMode, palette: &Colors, appearance: &Appearance) -> ThemeConfig {
    let primary = palette.primary.clone();
    let on_primary = parse_hex(&primary).map_or("#ffffff", readable_foreground);
    let selection = format!("{}4d", palette.selection);
    let transparent = "#00000000";
    let colors: serde_json::Map<String, serde_json::Value> = [
        ("background", palette.background.as_str()),
        ("foreground", palette.foreground.as_str()),
        ("border", palette.border.as_str()),
        ("input.border", palette.input.as_str()),
        ("muted.background", palette.muted.as_str()),
        ("muted.foreground", palette.muted_foreground.as_str()),
        ("accent.background", palette.hover.as_str()),
        ("accent.foreground", palette.foreground.as_str()),
        ("secondary.background", palette.hover.as_str()),
        ("secondary.foreground", palette.foreground.as_str()),
        ("popover.background", palette.surface.as_str()),
        ("popover.foreground", palette.foreground.as_str()),
        ("group_box.background", palette.surface.as_str()),
        ("primary.background", primary.as_str()),
        ("primary.foreground", on_primary),
        ("ring", primary.as_str()),
        ("caret", palette.foreground.as_str()),
        ("link", palette.link.as_str()),
        ("selection.background", selection.as_str()),
        ("success.background", palette.success.as_str()),
        ("warning.background", palette.warning.as_str()),
        ("danger.background", palette.danger.as_str()),
        ("info.background", palette.info.as_str()),
        ("success.foreground", "#ffffff"),
        ("warning.foreground", "#000000"),
        ("danger.foreground", "#ffffff"),
        ("info.foreground", "#ffffff"),
        ("sidebar.background", palette.sidebar.as_str()),
        ("sidebar.foreground", palette.foreground.as_str()),
        ("sidebar.border", palette.border.as_str()),
        ("sidebar.accent.background", palette.hover.as_str()),
        ("sidebar.accent.foreground", palette.foreground.as_str()),
        ("title_bar.background", palette.sidebar.as_str()),
        ("title_bar.border", palette.border.as_str()),
        ("status_bar.background", palette.status_bar.as_str()),
        ("status_bar.border", palette.border.as_str()),
        ("tab.background", transparent),
        ("tab.foreground", palette.muted_foreground.as_str()),
        ("tab.active.background", palette.hover.as_str()),
        ("tab.active.foreground", palette.foreground.as_str()),
        ("tab_bar.background", palette.sidebar.as_str()),
        ("list.hover.background", palette.hover.as_str()),
        ("list.active.background", palette.hover.as_str()),
        ("list.active.border", transparent),
        ("scrollbar.background", transparent),
        (
            "scrollbar.thumb.background",
            palette.scrollbar_thumb.as_str(),
        ),
        ("window.border", palette.border.as_str()),
        ("overlay", palette.overlay.as_str()),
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
    let file = cx.try_global::<TokenFile>();
    let resolve = |dark| {
        let tokens = file.map(|file| file.mode(dark));
        Colors::resolved(
            dark,
            tokens.unwrap_or(&Default::default()),
            appearance.accent.as_deref(),
        )
    };
    let all = ThemeColors {
        light: resolve(false),
        dark: resolve(true),
    };
    for mode in [ThemeMode::Light, ThemeMode::Dark] {
        let palette = if mode.is_dark() {
            &all.dark
        } else {
            &all.light
        };
        let mut theme = config(mode, palette, appearance);
        let registry = ThemeRegistry::global(cx);
        let base = if mode.is_dark() {
            registry.default_dark_theme()
        } else {
            registry.default_light_theme()
        };
        // Realce de sintaxe do tema padrão sobre o nosso fundo.
        theme.highlight = base.highlight.clone();
        if let Some(highlight) = &mut theme.highlight {
            highlight.editor_background = Some(swatch(&palette.background));
            highlight.editor_foreground = Some(swatch(&palette.foreground));
        }
        let global = Theme::global_mut(cx);
        if mode.is_dark() {
            global.dark_theme = Rc::new(theme);
        } else {
            global.light_theme = Rc::new(theme);
        }
    }
    cx.set_global(all);
    Theme::change(resolve_mode(appearance.theme, system), window, cx);
}

/// Aplica `pick` às cores do modo ativo; sem `apply`, usa os padrões do modo.
fn pick_color(cx: &App, pick: impl FnOnce(&Colors) -> &str) -> Hsla {
    let dark = cx.theme().is_dark();
    match cx.try_global::<ThemeColors>() {
        Some(colors) => swatch(pick(if dark { &colors.dark } else { &colors.light })),
        None => swatch(pick(&Colors::defaults(dark))),
    }
}

/// As cores do tema claro, o padrão com o `light` do `theme.json`, para a exportação.
pub fn light_tokens(cx: &App) -> Vec<(String, String)> {
    let light = cx.try_global::<TokenFile>().map(|file| &file.light);
    Colors::resolved(false, light.unwrap_or(&Default::default()), None).token_values()
}

/// O fundo do texto realçado (`==x==`) no modo ativo do tema.
pub fn highlight(cx: &App) -> Hsla {
    pick_color(cx, |colors| &colors.highlight)
}

/// A cor dos títulos do editor no modo ativo.
pub fn heading(cx: &App) -> Hsla {
    pick_color(cx, |colors| &colors.heading)
}

/// Lê o `theme.json` da pasta de configuração, uma vez; avisos vão para o erro padrão.
pub fn load_tokens(dir: Option<&std::path::Path>, cx: &mut App) {
    let mut file = dir.map(tokens::load).unwrap_or_default();
    if file.broken
        && let Some(old) = cx.try_global::<TokenFile>()
    {
        file.light = old.light.clone();
        file.dark = old.dark.clone();
    }
    for warning in &file.warnings {
        eprintln!("scriba: {warning}");
    }
    cx.set_global(file);
}

/// Os avisos da última leitura do `theme.json`.
pub fn file_warnings(cx: &App) -> &[String] {
    cx.try_global::<TokenFile>()
        .map_or(&[], |file| file.warnings.as_slice())
}

/// Se o `theme.json` define o token no modo ativo.
pub fn file_defines(name: &str, cx: &App) -> bool {
    cx.try_global::<TokenFile>()
        .is_some_and(|file| file.mode(cx.theme().is_dark()).contains_key(name))
}

/// A cor de um grupo de callout no modo ativo.
pub fn callout_color(kind: CalloutKind, cx: &App) -> Hsla {
    pick_color(cx, |colors| {
        colors
            .callouts
            .get(kind as usize)
            .unwrap_or(&colors.muted_foreground)
    })
}

/// A cor de um preset, para desenhar as amostras nas configurações.
pub fn swatch(hex: &str) -> Hsla {
    let [r, g, b] = parse_hex(hex).unwrap_or_default();
    gpui_kit::rgb(u32::from_be_bytes([0, r, g, b])).into()
}

#[cfg(test)]
mod tests {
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
}
