//! O tema do Scriba, claro e escuro, registrado no sistema de temas do GPUI Kit (D21).
//!
//! As views leem cores só de `cx.theme()`; os valores ficam todos aqui.

use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeConfig, ThemeMode, ThemeRegistry};
use gpui_kit::{Anchor, App, Global, Hsla, Window, WindowAppearance, px};
use scriba_core::preview::CalloutKind;
use serde_json::json;

use crate::settings::{Appearance, ThemeChoice};

pub mod metrics;
pub mod tokens;
pub mod watch;

use tokens::TokenFile;

/// Cores de destaque oferecidas nas configurações; a primeira é o padrão do tema.
pub const ACCENT_PRESETS: [&str; 6] = [
    "#ea580c", "#2563eb", "#7c3aed", "#0d9488", "#16a34a", "#db2777",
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
    /// Fundo do item ativo de listas e abas.
    selected: String,
    /// Texto de botões secundários.
    secondary_foreground: String,
    primary: String,
    /// Anel de foco (padrão: o laranja do destaque, mais claro que `primary`).
    ring: String,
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
        let mut colors = if dark {
            Self {
                background: s("#0b0b0c"),
                foreground: s("#ececef"),
                surface: s("#19191c"),
                sidebar: s("#111113"),
                muted: s("#19191c"),
                muted_foreground: s("#8e8e96"),
                hover: s("#222226"),
                border: s("#26262a"),
                input: s("#3a3a40"),
                selected: s("#2c2c31"),
                secondary_foreground: s("#b6b6bd"),
                primary: s("#c2410c"),
                ring: s("#ea580c"),
                link: s("#f97316"),
                heading: String::new(),
                selection: String::new(),
                status_bar: String::new(),
                overlay: s("#000000a6"),
                scrollbar_thumb: s("#ffffff29"),
                highlight: s("#5a4800"),
                success: s("#00bc7d"),
                warning: s("#fe9a00"),
                danger: s("#ff5c63"),
                info: s("#5b9dff"),
                callouts: Default::default(),
            }
        } else {
            Self {
                background: s("#ffffff"),
                foreground: s("#1a1a1c"),
                surface: s("#ffffff"),
                sidebar: s("#f6f6f4"),
                muted: s("#fafafa"),
                muted_foreground: s("#6a6a72"),
                hover: s("#ececea"),
                border: s("#e3e3df"),
                input: s("#c9c9c4"),
                selected: s("#e1e1de"),
                secondary_foreground: s("#4d4d54"),
                primary: s("#c2410c"),
                ring: s("#ea580c"),
                link: s("#c2410c"),
                heading: String::new(),
                selection: String::new(),
                status_bar: String::new(),
                overlay: s("#00000033"),
                scrollbar_thumb: s("#a1a1aa99"),
                highlight: s("#fff1a1"),
                // Mais escuras que as do outro modo, para aparecer no branco.
                success: s("#007f55"),
                warning: s("#a65200"),
                danger: s("#d11f2a"),
                info: s("#2b7fff"),
                callouts: Default::default(),
            }
        };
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
    // Branco enquanto tiver o contraste mínimo de texto (4,5:1).
    if 1.05 / (luminance + 0.05) >= 4.5 {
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
    let on = |color: &str| parse_hex(color).map_or("#ffffff", readable_foreground);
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
        (
            "secondary.foreground",
            palette.secondary_foreground.as_str(),
        ),
        ("popover.background", palette.surface.as_str()),
        ("popover.foreground", palette.foreground.as_str()),
        ("group_box.background", palette.surface.as_str()),
        ("primary.background", primary.as_str()),
        ("primary.foreground", on(&primary)),
        ("ring", palette.ring.as_str()),
        ("caret", palette.ring.as_str()),
        ("link", palette.link.as_str()),
        ("selection.background", selection.as_str()),
        ("success.background", palette.success.as_str()),
        ("warning.background", palette.warning.as_str()),
        ("danger.background", palette.danger.as_str()),
        ("info.background", palette.info.as_str()),
        ("success.foreground", "#ffffff"),
        ("warning.foreground", on(&palette.warning)),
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
        ("tab.active.background", palette.selected.as_str()),
        ("tab.active.foreground", palette.foreground.as_str()),
        ("tab_bar.background", palette.sidebar.as_str()),
        ("list.hover.background", palette.hover.as_str()),
        ("list.active.background", palette.selected.as_str()),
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
    place_notices(appearance.zoom, cx);
    cx.set_global(all);
    Theme::change(resolve_mode(appearance.theme, system), window, cx);
}

/// Os avisos que passam ficam embaixo, longe dos botões do alto da janela.
fn place_notices(zoom: f32, cx: &mut App) {
    let zoomed = |size: f32| px(size * zoom);
    let notices = &mut Theme::global_mut(cx).notification;
    notices.width = zoomed(metrics::CARD_WIDTH);
    notices.placement = Anchor::BottomRight;
    notices.margins.right = zoomed(metrics::NOTICE_INSET);
    notices.margins.bottom = zoomed(metrics::STATUS_BAR_HEIGHT + metrics::CARD_LIFT);
}

/// Sobe os avisos que passam enquanto outra coisa ocupa o canto deles.
pub fn raise_notices(raised: bool, cx: &mut App) {
    let place = match raised {
        true => Anchor::TopRight,
        false => Anchor::BottomRight,
    };
    Theme::global_mut(cx).notification.placement = place;
}

/// Aplica `pick` às cores do modo ativo; sem `apply`, usa os padrões do modo.
fn pick_color(cx: &App, pick: impl FnOnce(&Colors) -> &str) -> Hsla {
    with_mode(cx.theme().is_dark(), cx, |colors| swatch(pick(colors)))
}

/// Lê as cores de um modo: as resolvidas, ou as padrão se ainda não há tema aplicado.
fn with_mode<R>(dark: bool, cx: &App, read: impl FnOnce(&Colors) -> R) -> R {
    match cx.try_global::<ThemeColors>() {
        Some(colors) => read(if dark { &colors.dark } else { &colors.light }),
        None => read(&Colors::defaults(dark)),
    }
}

/// As cores do tema claro, o padrão com o `light` do `theme.json`, para a exportação.
pub fn light_tokens(cx: &App) -> Vec<(String, String)> {
    light_colors(cx).token_values()
}

/// O tema claro com as mesmas cores de [`light_tokens`], para o que a
/// exportação desenha.
pub fn light_theme(cx: &App) -> Theme {
    let config = config(ThemeMode::Light, &light_colors(cx), &Appearance::default());
    let mut theme = cx.theme().clone();
    theme.apply_config(&Rc::new(config));
    theme
}

fn light_colors(cx: &App) -> Colors {
    let light = cx.try_global::<TokenFile>().map(|file| &file.light);
    Colors::resolved(false, light.unwrap_or(&Default::default()), None)
}

/// O fundo do texto realçado (`==x==`) no modo ativo do tema.
pub fn highlight(cx: &App) -> Hsla {
    pick_color(cx, |colors| &colors.highlight)
}

/// O fundo das ocorrências de uma busca do vault: nos trechos do painel e na
/// nota. O canvas usa 16% no escuro e 12% no claro, onde 16% pesa.
pub fn found(cx: &App) -> Hsla {
    let alpha = if cx.theme().is_dark() { 0.16 } else { 0.12 };
    cx.theme().ring.opacity(alpha)
}

/// A sombra larga dos cartões sobre a janela (paleta): mais forte no escuro,
/// onde o fundo quase preto a engoliria.
pub fn popup_shadow(cx: &App) -> Vec<gpui_kit::BoxShadow> {
    let alpha = if cx.theme().is_dark() { 0.55 } else { 0.18 };
    vec![gpui_kit::BoxShadow {
        color: gpui_kit::hsla(0., 0., 0., alpha),
        offset: gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(16.)),
        blur_radius: gpui_kit::px(48.),
        spread_radius: gpui_kit::px(0.),
        inset: false,
    }]
}

/// O fundo opaco do item ativo de uma lista (o do Kit vem com transparência).
pub fn selected(cx: &App) -> Hsla {
    pick_color(cx, |colors| &colors.selected)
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

/// As cores de um modo que a miniatura do tema desenha.
pub struct Preview {
    pub background: Hsla,
    pub sidebar: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
}

/// As cores do modo pedido (claro ou escuro), com o `theme.json` aplicado.
pub fn preview(dark: bool, cx: &App) -> Preview {
    with_mode(dark, cx, |colors| Preview {
        background: swatch(&colors.background),
        sidebar: swatch(&colors.sidebar),
        border: swatch(&colors.border),
        text: swatch(&colors.foreground),
        muted: swatch(&colors.muted_foreground),
    })
}

/// A cor de um preset, para desenhar as amostras nas configurações.
pub fn swatch(hex: &str) -> Hsla {
    let [r, g, b] = parse_hex(hex).unwrap_or_default();
    gpui_kit::rgb(u32::from_be_bytes([0, r, g, b])).into()
}

/// A cor legível sobre um preset, para marcas desenhadas em cima da amostra.
pub fn readable_on(hex: &str) -> Hsla {
    swatch(parse_hex(hex).map_or("#ffffff", readable_foreground))
}

#[cfg(test)]
mod tests;
