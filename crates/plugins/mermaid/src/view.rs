//! O que um bloco `mermaid` mostra: o diagrama na largura do texto, o erro com
//! o código, e os avisos de vazio e de espera.

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode, ScrollbarThumbStyle};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview;
use scriba_shell::app::{self, zoomed};
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    DIAGRAM_BAR, DIAGRAM_ERROR_ICON, DIAGRAM_ERROR_TEXT, DIAGRAM_EXCERPT_LINE,
    DIAGRAM_EXCERPT_PADDING, DIAGRAM_EXCERPT_TEXT, DIAGRAM_MIN_SCALE, DIAGRAM_NOTE_TEXT,
    DIAGRAM_SCROLL_SPACE, DIAGRAM_STALE_OPACITY, HELP_LINE_HEIGHT, RADIUS_MD, RADIUS_SM, SPACE_0P5,
    SPACE_1, SPACE_2, SPACE_3,
};

use crate::blocks::{Diagrams, Visual};
use crate::error::{Failure, first_word};
use crate::palette::{Palette, Rgb};

fn rgb(color: Hsla) -> Rgb {
    let color = Rgba::from(color);
    [color.r, color.g, color.b].map(|channel| (channel * 255.).round() as u8)
}

/// As cores de `theme`, inclusive as que a pessoa mudou.
pub(crate) fn palette(theme: &Theme, cx: &App) -> Palette {
    let font = app::settings(cx).editor.text_font.clone();
    let canvas = rgb(theme.background);
    let mut node = rgb(theme.popover);
    // No tema claro a superfície é a cor do fundo, e a caixa sumiria.
    if node == canvas {
        node = rgb(theme.sidebar);
    }
    Palette {
        dark: theme.mode.is_dark(),
        font: font.unwrap_or_else(|| theme.font_family.to_string()),
        canvas,
        node,
        callout: rgb(theme.accent),
        guide: rgb(theme.input),
        connector: rgb(theme.muted_foreground),
        text: rgb(theme.foreground),
        muted: rgb(theme.secondary_foreground),
        accent: rgb(theme.link),
        info: rgb(theme.info),
        success: rgb(theme.success),
        warning: rgb(theme.warning),
        danger: rgb(theme.danger),
    }
}

/// O nome do desenho para o leitor de tela: o tipo do diagrama e o título.
pub fn label(body: &str) -> SharedString {
    let word = first_word(body).unwrap_or_default();
    let kind = t(match word {
        "flowchart" | "graph" => "mermaid.type.flowchart",
        "sequenceDiagram" => "mermaid.type.sequence",
        "classDiagram" | "classDiagram-v2" => "mermaid.type.class",
        "stateDiagram" | "stateDiagram-v2" => "mermaid.type.state",
        "erDiagram" => "mermaid.type.er",
        "gantt" => "mermaid.type.gantt",
        "pie" => "mermaid.type.pie",
        "mindmap" => "mermaid.type.mindmap",
        "gitGraph" => "mermaid.type.git",
        "journey" => "mermaid.type.journey",
        "timeline" => "mermaid.type.timeline",
        "quadrantChart" => "mermaid.type.quadrant",
        "xychart" | "xychart-beta" => "mermaid.type.xy",
        _ if word.starts_with("C4") => "mermaid.type.c4",
        _ => "mermaid.type.diagram",
    });
    match title(body, word) {
        Some(title) => tf("mermaid.label", &[("kind", &kind), ("title", title)]),
        None => kind,
    }
}

/// O `accTitle`, o `title` do cabeçalho ou a instrução `title`.
fn title<'a>(body: &'a str, kind: &str) -> Option<&'a str> {
    let lines = || body.lines().map(str::trim);
    let header = lines().next() == Some("---");
    let front = || {
        lines()
            .skip(1)
            .take_while(|line| *line != "---")
            .find_map(|line| line.strip_prefix("title:"))
            .filter(|_| header)
    };
    // Nos outros tipos, `title` pode ser o nome de um nó ou de um campo.
    let titled = matches!(
        kind,
        "gantt" | "pie" | "journey" | "timeline" | "quadrantChart" | "sequenceDiagram"
    ) || kind.starts_with("xychart")
        || kind.starts_with("C4");
    let statement = || {
        lines()
            .find_map(|line| {
                let inline = line.strip_prefix("pie ").and_then(|rest| {
                    let at = rest.find("title ")?;
                    rest.get(at + "title ".len()..)
                });
                line.strip_prefix("title ").or(inline)
            })
            .filter(|_| titled)
    };
    lines()
        .find_map(|line| line.strip_prefix("accTitle:"))
        .or_else(front)
        .or_else(statement)
        .map(|title| title.trim().trim_matches('"'))
        .filter(|title| !title.is_empty())
}

/// Onde o cursor fica ao clicar no desenho: o começo do corpo do bloco `unit`;
/// sem corpo, o fim da linha vazia dentro dele ou da que o abre.
fn first_body_line(text: &str, unit: usize) -> Option<usize> {
    let unit = preview::units(text).into_iter().nth(unit)?;
    let mut segments = unit.segments.iter();
    if let Some(body) = segments.find(|segment| segment.role == preview::Role::Content) {
        return Some(body.range.start);
    }
    let block = text.get(unit.range.clone())?;
    let blank = usize::from(block.lines().count() > 2);
    let before: usize = block.split_inclusive('\n').take(blank).map(str::len).sum();
    let line = block.lines().nth(blank).map_or(0, str::len);
    Some(unit.range.start + before + line)
}

fn place_cursor(
    editor: &WeakEntity<MarkdownEditor>,
    unit: usize,
    window: &mut Window,
    cx: &mut App,
) {
    editor
        .update(cx, |editor, cx| {
            let Some(at) = first_body_line(editor.text(), unit) else {
                return;
            };
            window.focus(&editor.focus_handle(cx), cx);
            editor.select(at..at, cx);
        })
        .ok();
}

/// Um aviso no lugar do desenho.
fn note(text: SharedString, selector: &'static str, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || selector.to_owned())
        .py(px(SPACE_1))
        .text_size(zoomed(cx, DIAGRAM_NOTE_TEXT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

/// O corpo do bloco, para quando o editor não o mostra.
fn code(body: &str, cx: &App) -> AnyElement {
    let editor = &app::settings(cx).editor;
    let theme = cx.theme();
    let family = editor.code_font.clone().map(SharedString::from);
    div()
        .debug_selector(|| "mermaid-code".to_owned())
        .w_full()
        .px(px(SPACE_3))
        .py(px(SPACE_2))
        .rounded(px(RADIUS_MD))
        .bg(theme.muted)
        .font_family(family.unwrap_or_else(|| theme.mono_font_family.clone()))
        .text_size(zoomed(cx, editor.font_size * 0.9))
        .line_height(relative(editor.line_height))
        .child(body.trim_end().to_owned())
        .into_any_element()
}

/// A frase do erro, em duas partes quando há um trecho entre elas, e o que o
/// `merman` disse. A linha é a que se vê: com `editing`, a da cerca conta.
fn message(failure: &Failure, editing: bool) -> (SharedString, Option<&str>, Option<&str>) {
    match failure {
        Failure::Empty => (t("mermaid.empty"), None, None),
        Failure::Unknown { word } => (tf("mermaid.error.unknown", &[("word", word)]), None, None),
        Failure::Syntax {
            line,
            excerpt,
            detail,
        } => (
            tf(
                "mermaid.error.syntax",
                &[("line", &(line + usize::from(editing)).to_string())],
            ),
            Some(excerpt),
            Some(detail),
        ),
        Failure::TooLarge => (t("mermaid.error.too_large"), None, None),
        Failure::TooSlow => (t("mermaid.error.too_slow"), None, None),
        Failure::Unsupported => (t("mermaid.error.unsupported"), None, None),
        Failure::Other(detail) => (t("mermaid.error.other"), None, Some(detail)),
    }
}

/// A frase do erro inteira, para o arquivo exportado: sem o destaque do trecho.
pub(crate) fn sentence(failure: &Failure) -> String {
    let (text, excerpt, _) = message(failure, false);
    text.replace("{excerpt}", excerpt.unwrap_or_default())
}

fn error_line(failure: &Failure, block: &CodeBlock, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (text, excerpt, detail) = message(failure, block.editing);
    let (before, after) = text.split_once("{excerpt}").unwrap_or((&text, ""));
    let chip = excerpt.map(|excerpt| {
        div()
            .px(px(DIAGRAM_EXCERPT_PADDING))
            .py(px(DIAGRAM_EXCERPT_LINE))
            .rounded(px(RADIUS_SM))
            .bg(theme.accent)
            .text_size(zoomed(cx, DIAGRAM_EXCERPT_TEXT))
            .font_family(theme.mono_font_family.clone())
            .text_color(theme.foreground)
            .child(excerpt.to_owned())
    });
    let sentence = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_x(px(SPACE_1))
        .min_w_0()
        .child(before.trim_end().to_owned())
        .children(chip)
        .when(!after.is_empty(), |this| this.child(after.to_owned()));
    let detail = detail.map(|detail| SharedString::from(detail.to_owned()));
    div()
        .id(("mermaid-error", block.unit))
        .debug_selector(|| "mermaid-error".to_owned())
        .flex()
        .items_start()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .text_size(zoomed(cx, DIAGRAM_ERROR_TEXT))
        .line_height(relative(HELP_LINE_HEIGHT))
        .text_color(theme.secondary_foreground)
        .child(
            Icon::new(IconName::TriangleAlert)
                .mt(px(SPACE_0P5))
                .size(zoomed(cx, DIAGRAM_ERROR_ICON))
                .text_color(theme.warning),
        )
        .child(sentence)
        .when_some(detail, |this, detail| {
            this.tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx))
        })
        .into_any_element()
}

/// A imagem, no tamanho natural até a largura do texto; mais larga, encolhe até
/// [`DIAGRAM_MIN_SCALE`].
fn picture(visual: Visual, block: &CodeBlock, stale: bool) -> impl IntoElement + use<> {
    let unit = block.unit;
    let selector = if stale {
        "mermaid-stale"
    } else {
        "mermaid-drawing"
    };
    div()
        .id(("mermaid", unit))
        .debug_selector(move || selector.to_owned())
        .role(Role::Image)
        .aria_label(label(&block.body))
        .relative()
        .flex_basis(px(visual.width))
        .flex_grow_0()
        .flex_shrink_1()
        .min_w(px(visual.width * DIAGRAM_MIN_SCALE))
        .aspect_ratio(visual.width / visual.height)
        .when(stale, |this| this.opacity(DIAGRAM_STALE_OPACITY))
        .child(
            img(ImageSource::Render(visual.image))
                .debug_selector(move || format!("mermaid-image-{unit}"))
                .absolute()
                .size_full(),
        )
}

/// O desenho na largura do texto, com rolagem e barra se nem encolhido cabe.
fn drawing(
    visual: Visual,
    block: &CodeBlock,
    stale: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let unit = block.unit;
    let scroll = window
        .use_keyed_state(("mermaid-scroll", unit), cx, |_, _| ScrollHandle::new())
        .read(cx)
        .clone();
    let area = div()
        .id(("mermaid-area", unit))
        .w_full()
        .flex()
        .items_start()
        .overflow_x_scroll()
        // A roda na vertical continua rolando a nota.
        .restrict_scroll_to_axis()
        .track_scroll(&scroll)
        .child(picture(visual, block, stale));
    let overflow = scroll.max_offset().x > px(0.);
    // A sobra só é conhecida depois do arranjo: se mudou, o editor se refaz.
    let measured = scroll.clone();
    let probe = canvas(
        move |_, window, cx| {
            if (measured.max_offset().x > px(0.)) != overflow {
                let view = window.current_view();
                window.defer(cx, move |_, cx| cx.notify(view));
            }
        },
        |_, _, _, _| {},
    );
    // O id separa o estado da barra de um bloco do dos outros.
    div()
        .id(("mermaid-frame", unit))
        .relative()
        .w_full()
        .when(overflow, |this| this.pb(px(DIAGRAM_SCROLL_SPACE)))
        .child(area)
        .child(probe.absolute())
        .when(overflow, |this| this.child(bar(&scroll, unit, cx)))
        .into_any_element()
}

/// A barra de um diagrama que rola, sempre à vista: é ela que diz que há mais. A
/// margem em cima dela também arrasta.
fn bar(scroll: &ScrollHandle, unit: usize, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let thumb = theme.input;
    let scrollbar = Scrollbar::horizontal(scroll)
        .id(("mermaid-bar", unit))
        .mode(ScrollbarMode::Always)
        .viewport_from_layout()
        .styles(|styles| {
            let flat = |style: ScrollbarThumbStyle| {
                style
                    .bg(thumb)
                    .width(px(DIAGRAM_BAR))
                    .inset(px(0.))
                    .radius(px(DIAGRAM_BAR / 2.))
            };
            styles
                .track(|style| {
                    style
                        .bg(transparent_black())
                        .width(px(DIAGRAM_SCROLL_SPACE))
                })
                .thumb(flat)
                .thumb_hover(flat)
                .thumb_active(flat)
        });
    let strip = || div().absolute().left_0().bottom_0().w_full();
    strip()
        .debug_selector(|| "mermaid-bar".to_owned())
        .h(px(DIAGRAM_SCROLL_SPACE))
        .child(
            strip()
                .h(px(DIAGRAM_BAR))
                .rounded(px(DIAGRAM_BAR / 2.))
                .bg(theme.accent),
        )
        .child(scrollbar)
}

impl Diagrams {
    pub(crate) fn view(
        &mut self,
        tab: u64,
        editor: &WeakEntity<MarkdownEditor>,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let shown = self.shown(tab, block, window, cx);
        let mut parts = Vec::new();
        match &shown.failure {
            Some(Failure::Empty) if block.editing => {}
            Some(Failure::Empty) => {
                let key = if block.editable {
                    "mermaid.empty.write"
                } else {
                    "mermaid.empty"
                };
                parts.push(note(t(key), "mermaid-empty", cx));
            }
            Some(failure) => {
                if !block.editing {
                    parts.push(code(&block.body, cx));
                }
                parts.push(error_line(failure, block, cx));
            }
            None if shown.picture.is_none() && shown.slow => {
                parts.push(note(t("mermaid.drawing"), "mermaid-waiting", cx));
            }
            None => {}
        }
        let stale = shown.failure.is_some();
        if let Some(visual) = shown.picture {
            parts.push(drawing(visual, block, stale, window, cx));
        }
        let (clicked, unit) = (editor.clone(), block.unit);
        div()
            .w_full()
            .flex()
            .flex_col()
            // Sob o código em edição o erro fica a 8 px, e não aos 12 do desenho.
            .gap(px(if block.editing { SPACE_3 } else { SPACE_2 }))
            .when(block.editing && stale, |this| this.mt(px(-SPACE_1)))
            .when(block.editable && !block.editing, |this| {
                this.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    place_cursor(&clicked, unit, window, cx);
                })
            })
            .children(parts)
            .into_any_element()
    }
}
