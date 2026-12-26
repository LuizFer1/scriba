//! O que um bloco `mermaid` mostra: o diagrama na largura do texto, o erro com
//! o código, e os avisos de vazio e de espera.

use gpui_kit::assets::IconName;
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview;
use scriba_shell::app::{self, zoomed};
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{
    DIAGRAM_ERROR_ICON, DIAGRAM_ERROR_TEXT, DIAGRAM_MIN_SCALE, DIAGRAM_NOTE_TEXT,
    DIAGRAM_SCROLL_SPACE, DIAGRAM_STALE_OPACITY, RADIUS_MD, RADIUS_SM, SPACE_1, SPACE_2, SPACE_3,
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

/// Onde o cursor fica ao clicar no desenho: a primeira linha do corpo do bloco
/// `unit`; sem corpo, o fim da linha que o abre.
fn first_body_line(text: &str, unit: usize) -> Option<usize> {
    let range = preview::units(text).into_iter().nth(unit)?.range;
    let block = text.get(range.clone())?;
    let Some((opening, _)) = block.split_once('\n') else {
        return Some(range.start + block.len());
    };
    let at = if preview::code_body(block).is_empty() {
        opening.trim_end_matches('\r').len()
    } else {
        opening.len() + 1
    };
    Some(range.start + at)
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
/// `merman` disse.
fn message(failure: &Failure) -> (SharedString, Option<&str>, Option<&str>) {
    match failure {
        Failure::Empty => (t("mermaid.empty"), None, None),
        Failure::Unknown { word } => (tf("mermaid.error.unknown", &[("word", word)]), None, None),
        Failure::Syntax {
            line,
            excerpt,
            detail,
        } => (
            tf("mermaid.error.syntax", &[("line", &line.to_string())]),
            Some(excerpt),
            Some(detail),
        ),
        Failure::TooLarge => (t("mermaid.error.too_large"), None, None),
        Failure::Unsupported => (t("mermaid.error.unsupported"), None, None),
        Failure::Other(detail) => (t("mermaid.error.other"), None, Some(detail)),
    }
}

/// A frase do erro da tela, inteira, para onde não há como destacar o trecho.
pub(crate) fn sentence(failure: &Failure) -> String {
    let (text, excerpt, _) = message(failure);
    text.replace("{excerpt}", excerpt.unwrap_or_default())
}

fn error_line(failure: &Failure, unit: usize, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (text, excerpt, detail) = message(failure);
    let (before, after) = text.split_once("{excerpt}").unwrap_or((&text, ""));
    let chip = excerpt.map(|excerpt| {
        div()
            .px(px(SPACE_1))
            .rounded(px(RADIUS_SM))
            .bg(theme.accent)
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
        .id(("mermaid-error", unit))
        .debug_selector(|| "mermaid-error".to_owned())
        .flex()
        .items_start()
        .gap(px(SPACE_2))
        .px(px(SPACE_3))
        .text_size(zoomed(cx, DIAGRAM_ERROR_TEXT))
        .text_color(theme.secondary_foreground)
        .child(
            Icon::new(IconName::TriangleAlert)
                .size(zoomed(cx, DIAGRAM_ERROR_ICON))
                .text_color(theme.warning),
        )
        .child(sentence)
        .when_some(detail, |this, detail| {
            this.tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx))
        })
        .into_any_element()
}

/// O desenho no tamanho natural até a largura do texto; mais largo, encolhe até
/// [`DIAGRAM_MIN_SCALE`] e daí em diante rola.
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
    let selector = if stale {
        "mermaid-stale"
    } else {
        "mermaid-drawing"
    };
    let picture = div()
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
        );
    let area = div()
        .id(("mermaid-area", unit))
        .w_full()
        .flex()
        .items_start()
        .overflow_x_scroll()
        // A roda na vertical continua rolando a nota.
        .restrict_scroll_to_axis()
        .track_scroll(&scroll)
        .child(picture);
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
        .horizontal_scrollbar(&scroll)
        .into_any_element()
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
            Some(Failure::Empty) => parts.push(note(t("mermaid.empty"), "mermaid-empty", cx)),
            Some(failure) => {
                if !block.editing {
                    parts.push(code(&block.body, cx));
                }
                parts.push(error_line(failure, block.unit, cx));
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
            .when(block.interactive && !block.editing, |this| {
                this.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    place_cursor(&clicked, unit, window, cx);
                })
            })
            .children(parts)
            .into_any_element()
    }
}
