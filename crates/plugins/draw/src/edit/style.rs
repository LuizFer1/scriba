//! O estilo dos elementos: o que vale para cada um, o valor comum aos
//! escolhidos e o que o próximo elemento vai ter.

use std::borrow::Cow;

use serde_json::{Value, json};

use super::create::{ID_LENGTH, blank, roundness};
use super::{Changes, Editor, select, text};
use crate::paint::line_height;
use crate::scene::{Element, Kind};

/// Uma propriedade do painel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Prop {
    Stroke,
    Background,
    Fill,
    Width,
    Dash,
    Roughness,
    Corners,
    StartHead,
    EndHead,
    Font,
    Size,
    Align,
    Opacity,
}

impl Prop {
    /// O campo do elemento no arquivo.
    fn key(self) -> &'static str {
        match self {
            Self::Stroke => "strokeColor",
            Self::Background => "backgroundColor",
            Self::Fill => "fillStyle",
            Self::Width => "strokeWidth",
            Self::Dash => "strokeStyle",
            Self::Roughness => "roughness",
            Self::Corners => "roundness",
            Self::StartHead => "startArrowhead",
            Self::EndHead => "endArrowhead",
            Self::Font => "fontFamily",
            Self::Size => "fontSize",
            Self::Align => "textAlign",
            Self::Opacity => "opacity",
        }
    }

    /// Muda as medidas de um texto.
    fn reshapes_text(self) -> bool {
        matches!(self, Self::Font | Self::Size | Self::Align)
    }

    /// Faz sentido num elemento deste tipo.
    fn fits(self, kind: Kind) -> bool {
        use Kind::*;
        match self {
            Self::Stroke => !matches!(kind, Image | Frame | Unknown),
            Self::Background | Self::Fill => {
                matches!(kind, Rectangle | Diamond | Ellipse | Line | Freedraw)
            }
            Self::Width => matches!(
                kind,
                Rectangle | Diamond | Ellipse | Line | Arrow | Freedraw
            ),
            Self::Dash | Self::Roughness => {
                matches!(kind, Rectangle | Diamond | Ellipse | Line | Arrow)
            }
            Self::Corners => matches!(kind, Rectangle | Diamond | Line),
            Self::StartHead | Self::EndHead => kind == Arrow,
            Self::Font | Self::Size | Self::Align => kind == Text,
            Self::Opacity => true,
        }
    }

    /// O valor no elemento. Os cantos são só "redondos ou não".
    fn read(self, element: &Element) -> Value {
        let own = |fallback: Value| element.raw.get(self.key()).cloned().unwrap_or(fallback);
        match self {
            Self::Stroke => json!(element.stroke_color),
            Self::Background => json!(element.background_color),
            Self::Fill => json!(element.fill_style),
            Self::Width => number(element.stroke_width),
            Self::Dash => json!(element.stroke_style),
            Self::Roughness => number(element.roughness),
            Self::Corners => json!(element.roundness.is_some()),
            Self::Opacity => number(element.opacity),
            Self::StartHead | Self::EndHead => own(Value::Null),
            Self::Font => own(json!(5)),
            Self::Size => own(json!(20)).as_f64().map_or_else(|| json!(20), number),
            Self::Align => own(json!("left")),
        }
    }

    fn write(self, element: &mut Element, value: &Value) {
        let mut raw = element.merged();
        let value = match self {
            Self::Corners if value == &Value::Bool(true) => {
                let kind = raw.get("type").and_then(Value::as_str);
                roundness(kind.unwrap_or_default())
            }
            Self::Corners => Value::Null,
            _ => value.clone(),
        };
        if self == Self::Font {
            let height = line_height(value.as_i64().unwrap_or_default());
            raw.insert("lineHeight".into(), json!(height));
        }
        raw.insert(self.key().into(), value);
        *element = Element::new(raw);
    }
}

/// Um número como o arquivo o escreve: `2`, e não `2.0`.
pub(crate) fn number(value: f64) -> Value {
    if value.fract() == 0. {
        json!(value as i64)
    } else {
        json!(value)
    }
}

impl Editor {
    /// Dá ao elemento novo o último estilo escolhido.
    pub(super) fn styled(&self, element: &mut Element) {
        for (prop, value) in &self.style {
            if prop.fits(element.kind) {
                prop.write(element, value);
            }
        }
    }

    /// De quem o painel fala: os escolhidos e os textos neles ou, com uma
    /// ferramenta de desenho, o elemento que ela criaria.
    fn subjects(&self) -> Vec<Cow<'_, Element>> {
        if let Some(kind) = self.tool.creates() {
            let id = "x".repeat(ID_LENGTH);
            let mut next = blank(kind, id, [0., 0.], self.clock, 0);
            self.styled(&mut next);
            return vec![Cow::Owned(next)];
        }
        let chosen = select::followers(&self.scene, &self.selected, false);
        let elements = chosen.iter().filter_map(|&ix| self.scene.elements.get(ix));
        elements.map(Cow::Borrowed).collect()
    }

    /// Das propriedades `asked`, as que servem ao que o painel fala, cada uma
    /// com o valor comum a todos; `None` se diferem.
    pub fn properties(&self, asked: &[Prop]) -> Vec<(Prop, Option<Value>)> {
        let subjects = self.subjects();
        let found = asked.iter().filter_map(|&prop| {
            let mut values = subjects
                .iter()
                .filter(|one| prop.fits(one.kind))
                .map(|one| prop.read(one));
            let first = values.next()?;
            let same = values.all(|value| value == first);
            Some((prop, same.then_some(first)))
        });
        found.collect()
    }

    /// Dá o valor aos escolhidos e ao próximo elemento. Uma mudança só, ainda
    /// que sejam vários.
    pub fn set(&mut self, prop: Prop, value: Value) -> Changes {
        self.slide(prop, value, true)
    }

    /// Como [`Editor::set`], num controle que se arrasta: só com `done` o
    /// gesto acabou e vira um passo do desfazer.
    pub fn slide(&mut self, prop: Prop, value: Value, done: bool) -> Changes {
        let mut changes = self.restyle(prop, value);
        changes.done &= done;
        self.recorded(changes)
    }

    fn restyle(&mut self, prop: Prop, value: Value) -> Changes {
        self.style.insert(prop, value.clone());
        if self.busy() || self.selected.is_empty() {
            return Changes::default();
        }
        let mut changed = std::collections::BTreeSet::new();
        for ix in select::followers(&self.scene, &self.selected, false) {
            let Some(element) = self.scene.elements.get_mut(ix) else {
                continue;
            };
            if !prop.fits(element.kind) || prop.read(element) == value {
                continue;
            }
            prop.write(element, &value);
            changed.insert(ix);
            if prop.reshapes_text() {
                changed.extend(text::recompose(&mut self.scene.elements, ix));
            }
        }
        Changes {
            elements: changed.into_iter().collect(),
            done: true,
            ..Changes::default()
        }
    }
}
