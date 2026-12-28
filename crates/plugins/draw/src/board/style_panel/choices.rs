//! O que o painel oferece, com os desenhos do canvas.

use serde_json::{Value, json};

use crate::edit::{Layering, Prop};

/// O valor de uma opção.
#[derive(Clone, Copy)]
pub(super) enum Pick {
    Word(&'static str),
    Number(i64),
    Flag(bool),
}

impl Pick {
    pub fn json(self) -> Value {
        match self {
            Self::Word(word) => json!(word),
            Self::Number(number) => json!(number),
            Self::Flag(flag) => json!(flag),
        }
    }
}

/// O que o botão mostra: um desenho, com o lado da caixa dele, ou um texto, que
/// pode estar na fonte que ele nomeia.
#[derive(Clone, Copy)]
pub(super) enum Face {
    Glyph(u32, &'static str),
    Word(&'static str),
    Hand(&'static str),
    Code(&'static str),
}

pub(super) struct Choice {
    pub id: &'static str,
    /// A chave do nome.
    pub name: &'static str,
    pub value: Pick,
    pub face: Face,
}

const fn choice(id: &'static str, name: &'static str, value: Pick, face: Face) -> Choice {
    Choice {
        id,
        name,
        value,
        face,
    }
}

/// Uma parte do painel: cores ou opções.
pub(super) struct Section {
    pub prop: Prop,
    pub name: &'static str,
    /// A cor como vai para o arquivo e a chave do nome dela.
    pub colors: &'static [(&'static str, &'static str)],
    pub choices: &'static [Choice],
}

const fn colors(
    prop: Prop,
    name: &'static str,
    colors: &'static [(&'static str, &'static str)],
) -> Section {
    Section {
        prop,
        name,
        colors,
        choices: &[],
    }
}

const fn options(prop: Prop, name: &'static str, choices: &'static [Choice]) -> Section {
    Section {
        prop,
        name,
        colors: &[],
        choices,
    }
}

const FILL: [Choice; 3] = [
    choice(
        "draw-fill-hachure",
        "draw.style.fill.hachure",
        Pick::Word("hachure"),
        Face::Glyph(
            20,
            r#"<rect x="3" y="3" width="14" height="14" rx="3"/><path d="M4 11 L11 4 M4 16 L16 4 M9 16 L16 9"/>"#,
        ),
    ),
    choice(
        "draw-fill-cross",
        "draw.style.fill.cross",
        Pick::Word("cross-hatch"),
        Face::Glyph(
            20,
            r#"<rect x="3" y="3" width="14" height="14" rx="3"/><path d="M4 11 L11 4 M4 16 L16 4 M9 16 L16 9 M4 9 L11 16 M4 4 L16 16 M9 4 L16 11" stroke-width="1"/>"#,
        ),
    ),
    choice(
        "draw-fill-solid",
        "draw.style.fill.solid",
        Pick::Word("solid"),
        Face::Glyph(
            20,
            r#"<rect x="3" y="3" width="14" height="14" rx="3" fill="currentColor"/>"#,
        ),
    ),
];

const WIDTH: [Choice; 3] = [
    choice(
        "draw-width-thin",
        "draw.style.width.thin",
        Pick::Number(1),
        Face::Glyph(20, r#"<path d="M3 10.5 H17" stroke-width="1"/>"#),
    ),
    choice(
        "draw-width-medium",
        "draw.style.width.medium",
        Pick::Number(2),
        Face::Glyph(20, r#"<path d="M3 10 H17" stroke-width="2"/>"#),
    ),
    choice(
        "draw-width-bold",
        "draw.style.width.bold",
        Pick::Number(4),
        Face::Glyph(20, r#"<path d="M3 10 H17" stroke-width="4"/>"#),
    ),
];

const DASH: [Choice; 3] = [
    choice(
        "draw-dash-solid",
        "draw.style.dash.solid",
        Pick::Word("solid"),
        Face::Glyph(20, r#"<path d="M3 10 H17" stroke-width="1.8"/>"#),
    ),
    choice(
        "draw-dash-dashed",
        "draw.style.dash.dashed",
        Pick::Word("dashed"),
        Face::Glyph(
            20,
            r#"<path d="M3 10 H17" stroke-dasharray="4 3.5" stroke-width="1.8"/>"#,
        ),
    ),
    choice(
        "draw-dash-dotted",
        "draw.style.dash.dotted",
        Pick::Word("dotted"),
        Face::Glyph(
            20,
            r#"<path d="M3 10 H17" stroke-dasharray=".5 3.5" stroke-width="2.2"/>"#,
        ),
    ),
];

const ROUGHNESS: [Choice; 3] = [
    choice(
        "draw-rough-none",
        "draw.style.rough.none",
        Pick::Number(0),
        Face::Glyph(20, r#"<path d="M3 13 C7 6 13 6 17 13"/>"#),
    ),
    choice(
        "draw-rough-hand",
        "draw.style.rough.hand",
        Pick::Number(1),
        Face::Glyph(
            20,
            r#"<path d="M3 13 C7 6 12 7 17 12 M3 12 C8 7 13 5 17 13" stroke-width="1.2"/>"#,
        ),
    ),
    choice(
        "draw-rough-scribble",
        "draw.style.rough.scribble",
        Pick::Number(2),
        Face::Glyph(
            20,
            r#"<path d="M3 13 C6 4 10 14 13 7 C15 5 16 10 17 12 M3 11 C7 8 12 4 17 13" stroke-width="1.2"/>"#,
        ),
    ),
];

const CORNERS: [Choice; 2] = [
    choice(
        "draw-corners-sharp",
        "draw.style.corners.sharp",
        Pick::Flag(false),
        Face::Glyph(20, r#"<path d="M4 16 V4 H16"/>"#),
    ),
    choice(
        "draw-corners-round",
        "draw.style.corners.round",
        Pick::Flag(true),
        Face::Glyph(20, r#"<path d="M4 16 V11 C4 6 6 4 11 4 H16"/>"#),
    ),
];

const FONT: [Choice; 3] = [
    choice(
        "draw-font-hand",
        "draw.style.font.hand",
        Pick::Number(5),
        Face::Hand("draw.style.font.hand"),
    ),
    choice(
        "draw-font-normal",
        "draw.style.font.normal",
        Pick::Number(6),
        Face::Word("draw.style.font.normal"),
    ),
    choice(
        "draw-font-code",
        "draw.style.font.code",
        Pick::Number(8),
        Face::Code("draw.style.font.code"),
    ),
];

const SIZE: [Choice; 4] = [
    choice(
        "draw-size-s",
        "draw.style.size.small",
        Pick::Number(16),
        Face::Word("draw.style.size.s"),
    ),
    choice(
        "draw-size-m",
        "draw.style.size.medium",
        Pick::Number(20),
        Face::Word("draw.style.size.m"),
    ),
    choice(
        "draw-size-l",
        "draw.style.size.large",
        Pick::Number(28),
        Face::Word("draw.style.size.l"),
    ),
    choice(
        "draw-size-xl",
        "draw.style.size.huge",
        Pick::Number(36),
        Face::Word("draw.style.size.xl"),
    ),
];

const ALIGN: [Choice; 3] = [
    choice(
        "draw-align-left",
        "draw.style.align.left",
        Pick::Word("left"),
        Face::Glyph(24, r#"<path d="M21 5H3 M15 12H3 M17 19H3"/>"#),
    ),
    choice(
        "draw-align-center",
        "draw.style.align.center",
        Pick::Word("center"),
        Face::Glyph(24, r#"<path d="M21 5H3 M17 12H7 M19 19H5"/>"#),
    ),
    choice(
        "draw-align-right",
        "draw.style.align.right",
        Pick::Word("right"),
        Face::Glyph(24, r#"<path d="M21 5H3 M21 12H9 M21 19H7"/>"#),
    ),
];

/// Na ordem do canvas.
pub(super) const SECTIONS: [Section; 10] = [
    colors(
        Prop::Stroke,
        "draw.style.stroke",
        &[
            ("#1e1e1e", "draw.color.default"),
            ("#e03131", "draw.color.red"),
            ("#2f9e44", "draw.color.green"),
            ("#1971c2", "draw.color.blue"),
            ("#f08c00", "draw.color.orange"),
        ],
    ),
    colors(
        Prop::Background,
        "draw.style.background",
        &[
            ("transparent", "draw.color.none"),
            ("#ffc9c9", "draw.color.red"),
            ("#b2f2bb", "draw.color.green"),
            ("#a5d8ff", "draw.color.blue"),
            ("#ffec99", "draw.color.yellow"),
        ],
    ),
    options(Prop::Fill, "draw.style.fill", &FILL),
    options(Prop::Width, "draw.style.width", &WIDTH),
    options(Prop::Dash, "draw.style.dash", &DASH),
    options(Prop::Roughness, "draw.style.rough", &ROUGHNESS),
    options(Prop::Corners, "draw.style.corners", &CORNERS),
    options(Prop::Font, "draw.style.font", &FONT),
    options(Prop::Size, "draw.style.size", &SIZE),
    options(Prop::Align, "draw.style.align", &ALIGN),
];

/// Cada ponta, sem e com seta.
pub(super) const HEADS: [(Prop, Choice, Choice); 2] = [
    (
        Prop::StartHead,
        choice(
            "draw-head-start",
            "draw.style.head.no_start",
            Pick::Word("arrow"),
            Face::Glyph(24, r#"<path d="M5 12h14"/>"#),
        ),
        choice(
            "draw-head-start",
            "draw.style.head.start",
            Pick::Word("arrow"),
            Face::Glyph(24, r#"<path d="M19 12H5 M12 19l-7-7 7-7"/>"#),
        ),
    ),
    (
        Prop::EndHead,
        choice(
            "draw-head-end",
            "draw.style.head.no_end",
            Pick::Word("arrow"),
            Face::Glyph(24, r#"<path d="M5 12h14"/>"#),
        ),
        choice(
            "draw-head-end",
            "draw.style.head.end",
            Pick::Word("arrow"),
            Face::Glyph(24, r#"<path d="M5 12h14 M12 5l7 7-7 7"/>"#),
        ),
    ),
];

pub(super) const LAYERS: [(Layering, Choice); 4] = [
    (
        Layering::Back,
        choice(
            "draw-layer-back",
            "draw.style.layer.back",
            Pick::Flag(false),
            Face::Glyph(
                24,
                r#"<rect x="14" y="14" width="8" height="8" rx="2"/><rect x="2" y="2" width="8" height="8" rx="2"/><path d="M7 14v1a2 2 0 0 0 2 2h1M14 7h1a2 2 0 0 1 2 2v1"/>"#,
            ),
        ),
    ),
    (
        Layering::Backward,
        choice(
            "draw-layer-backward",
            "draw.style.layer.backward",
            Pick::Flag(false),
            Face::Glyph(24, r#"<path d="M8 18L12 22L16 18 M12 2V22"/>"#),
        ),
    ),
    (
        Layering::Forward,
        choice(
            "draw-layer-forward",
            "draw.style.layer.forward",
            Pick::Flag(false),
            Face::Glyph(24, r#"<path d="M8 6L12 2L16 6 M12 2V22"/>"#),
        ),
    ),
    (
        Layering::Front,
        choice(
            "draw-layer-front",
            "draw.style.layer.front",
            Pick::Flag(false),
            Face::Glyph(
                24,
                r#"<rect x="8" y="8" width="8" height="8" rx="2"/><path d="M4 10a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2M14 20a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2"/>"#,
            ),
        ),
    ),
];
