//! As ferramentas e a criação: arrastar faz a forma; linha e seta também saem
//! ponto a ponto. O elemento novo entra no fim da cena, com os campos que o
//! Excalidraw pede, e sai dela se o gesto não der em nada.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::transform::SNAP;
use super::{Changes, Editor, Modifiers, Point, State};
use crate::paint::{extent, points};
use crate::scene::{Element, Stamp};

/// A distância na tela abaixo da qual um ponto do traço livre é dispensável.
/// Maior que isto, o `streamline` do desenho passa a cortar os cantos.
const CLOSEST: f64 = 1.5;
/// O alfabeto e o tamanho dos ids do Excalidraw (`nanoid`).
const ID_ALPHABET: &[u8; 64] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_-";
pub(super) const ID_LENGTH: usize = 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Tool {
    #[default]
    Select,
    Hand,
    Rectangle,
    Diamond,
    Ellipse,
    Arrow,
    Line,
    Freedraw,
    Text,
    Image,
    Eraser,
}

impl Tool {
    /// O `type` do elemento que a ferramenta cria arrastando. O texto é escrito
    /// (`text.rs`) e a imagem vem de um arquivo.
    fn shape(self) -> Option<&'static str> {
        match self {
            Self::Rectangle => Some("rectangle"),
            Self::Diamond => Some("diamond"),
            Self::Ellipse => Some("ellipse"),
            Self::Arrow => Some("arrow"),
            Self::Line => Some("line"),
            Self::Freedraw => Some("freedraw"),
            _ => None,
        }
    }

    fn by_points(self) -> bool {
        matches!(self, Self::Arrow | Self::Line)
    }

    pub fn draws(self) -> bool {
        self.shape().is_some()
    }

    /// O `type` do que a ferramenta cria, arrastando ou escrevendo.
    pub(super) fn creates(self) -> Option<&'static str> {
        match self {
            Self::Text => Some("text"),
            _ => self.shape(),
        }
    }
}

/// Um elemento sendo criado.
#[derive(Debug, Clone, Copy)]
pub(super) struct Creation {
    pub from: Point,
    pub zoom: f64,
    /// Onde ele está na cena; até o ponteiro arrastar, não há elemento.
    pub ix: Option<usize>,
}

/// Espalha os bits de um número (`splitmix64`).
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// Os cantos redondos de um elemento de `kind`, ou `null` se ele não os tem.
pub(super) fn roundness(kind: &str) -> Value {
    match kind {
        "rectangle" => json!({ "type": 3 }),
        "diamond" | "line" | "arrow" => json!({ "type": 2 }),
        _ => Value::Null,
    }
}

/// Um elemento novo de `kind` em `at`, com o estilo padrão do Excalidraw.
pub(super) fn blank(kind: &str, id: String, at: Point, stamp: Stamp, seed: u64) -> Element {
    let roundness = roundness(kind);
    let mut raw = json!({
        "id": id, "type": kind, "x": at[0], "y": at[1], "width": 0, "height": 0,
        "angle": 0, "strokeColor": "#1e1e1e", "backgroundColor": "transparent",
        "fillStyle": "solid", "strokeWidth": 2, "strokeStyle": "solid",
        "roughness": 1, "opacity": 100, "groupIds": [], "frameId": null,
        "index": null, "roundness": roundness, "seed": seed >> 33,
        "version": 1, "versionNonce": stamp.nonce >> 1, "isDeleted": false,
        "boundElements": null, "updated": stamp.updated, "created": stamp.updated,
        "link": null, "locked": false,
    });
    let own = match kind {
        "text" => json!({
            "text": "", "originalText": "", "fontSize": 20, "fontFamily": 5,
            "textAlign": "left", "verticalAlign": "top", "containerId": null,
            "lineHeight": 1.25, "autoResize": true, "baseFontSize": null,
            "labelPosition": null,
        }),
        "line" | "arrow" => json!({
            "points": [[0, 0]], "startBinding": null, "endBinding": null,
            "startArrowhead": null,
            "endArrowhead": (kind == "arrow").then_some("arrow"),
        }),
        "freedraw" => json!({
            "points": [[0, 0]], "pressures": [], "simulatePressure": true,
            "strokeOptions": { "variability": "variable", "streamline": 0.5 },
        }),
        _ => json!({}),
    };
    if let (Some(raw), Value::Object(own)) = (raw.as_object_mut(), own) {
        raw.extend(own);
        match kind {
            "arrow" => raw.insert("elbowed".into(), false.into()),
            "line" => raw.insert("polygon".into(), false.into()),
            _ => None,
        };
    }
    let raw = match raw {
        Value::Object(raw) => raw,
        _ => Map::new(),
    };
    Element::new(raw)
}

/// Tira os pontos a menos de `apart` do anterior que ficou; as pontas ficam.
/// Não abre vãos: o desenho suaviza o traço ponto a ponto.
fn thin(points: &[Point], apart: f64) -> Vec<Point> {
    let mut kept: Vec<Point> = Vec::new();
    for (ix, &[x, y]) in points.iter().enumerate() {
        let near = kept
            .last()
            .is_some_and(|[u, v]| (x - u).hypot(y - v) < apart);
        if !near || ix + 1 == points.len() {
            kept.push([x, y]);
        }
    }
    kept
}

fn point_list(element: &mut Element) -> Option<&mut Vec<Value>> {
    element.raw.get_mut("points")?.as_array_mut()
}

/// A largura e a altura que os pontos ocupam.
pub(super) fn measure(element: &mut Element) {
    let [low, high] = extent(element);
    element.width = high[0] - low[0];
    element.height = high[1] - low[1];
}

/// `to` visto de `from`; `snapped`, em passos de 15 graus.
fn offset(from: Point, to: Point, snapped: bool) -> Point {
    let by = [to[0] - from[0], to[1] - from[1]];
    if !snapped {
        return by;
    }
    let length = by[0].hypot(by[1]);
    let angle = (by[1].atan2(by[0]) / SNAP).round() * SNAP;
    [length * angle.cos(), length * angle.sin()]
}

/// Leva o último ponto de uma linha até `at`; com Shift, o trecho anda em
/// passos de 15 graus.
fn lead(element: &mut Element, at: Point, snapped: bool) {
    let origin = [element.x, element.y];
    let all = points(element);
    let previous = all.len().checked_sub(2).and_then(|ix| all.get(ix));
    let previous = previous.copied().unwrap_or_default();
    let from = [origin[0] + previous[0], origin[1] + previous[1]];
    let by = offset(from, at, snapped);
    let last = json!([previous[0] + by[0], previous[1] + by[1]]);
    if let Some(list) = point_list(element) {
        if list.len() < 2 {
            list.push(last);
        } else if let Some(end) = list.last_mut() {
            *end = last;
        }
    }
    measure(element);
}

/// Dá ao elemento a forma que vai de `from` até `at`.
fn shape(element: &mut Element, tool: Tool, from: Point, at: Point, snapped: bool) {
    match tool {
        Tool::Arrow | Tool::Line => lead(element, at, snapped),
        Tool::Freedraw => {
            let by = json!([at[0] - element.x, at[1] - element.y]);
            if let Some(list) = point_list(element) {
                list.push(by);
            }
            measure(element);
        }
        _ => {
            let mut by = offset(from, at, false);
            if snapped {
                let side = by[0].abs().max(by[1].abs());
                by = by.map(|one| side.copysign(one));
            }
            element.x = from[0].min(from[0] + by[0]);
            element.y = from[1].min(from[1] + by[1]);
            element.width = by[0].abs();
            element.height = by[1].abs();
        }
    }
}

impl Editor {
    /// A hora e o sorteio dos elementos que o próximo gesto criar.
    pub fn stamp(&mut self, stamp: Stamp) {
        self.clock = stamp;
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    /// O cadeado: a ferramenta continua depois de criar.
    pub fn keeps_tool(&self) -> bool {
        self.keeps_tool
    }

    pub fn keep_tool(&mut self) {
        self.keeps_tool = !self.keeps_tool;
    }

    /// Há uma linha sendo feita ponto a ponto.
    pub fn by_points(&self) -> bool {
        matches!(self.state, State::Points(_))
    }

    /// Troca de ferramenta, terminando a linha que estiver por acabar. No meio
    /// de um arrasto não troca.
    pub fn choose(&mut self, tool: Tool) -> Changes {
        let changes = self.finish();
        if !self.busy() {
            self.tool = tool;
            if tool != Tool::Select {
                self.selected.clear();
                self.entered = None;
            }
        }
        self.recorded(changes)
    }

    pub(super) fn fresh_seed(&mut self) -> u64 {
        self.made = self.made.wrapping_add(1);
        let Stamp { updated, nonce } = self.clock;
        mix(updated ^ (u64::from(nonce) << 32) ^ mix(self.made))
    }

    /// Um id de `length` letras das primeiras `letters` do alfabeto.
    pub(super) fn fresh_id(&mut self, length: usize, letters: u64) -> String {
        loop {
            let mut bits = 0;
            let id: String = (0..length)
                .map(|ix| {
                    if ix % 10 == 0 {
                        bits = self.fresh_seed();
                    }
                    let letter = ID_ALPHABET[(bits % letters) as usize];
                    bits >>= 6;
                    char::from(letter)
                })
                .collect();
            if self.scene.elements.iter().all(|one| one.id != id) {
                return id;
            }
        }
    }

    /// Uma imagem de `size` no alto da cena, com os bytes em `file`.
    pub(super) fn add_image(&mut self, file: &str, at: Point, [width, height]: [f64; 2]) -> usize {
        let (id, seed) = (self.fresh_id(ID_LENGTH, 64), self.fresh_seed());
        let mut element = blank("image", id, at, self.clock, seed);
        (element.width, element.height) = (width, height);
        element.stroke_color = "transparent".into();
        for (key, value) in [
            ("fileId", json!(file)),
            ("status", json!("saved")),
            ("scale", json!([1, 1])),
            ("crop", Value::Null),
        ] {
            element.raw.insert(key.into(), value);
        }
        self.scene.elements.push(element);
        let ix = self.scene.elements.len() - 1;
        super::order::reindex(&mut self.scene.elements, &BTreeSet::from([ix]));
        ix
    }

    fn add(&mut self, at: Point) -> Option<usize> {
        let kind = self.tool.shape()?;
        let (id, seed) = (self.fresh_id(ID_LENGTH, 64), self.fresh_seed());
        let mut element = blank(kind, id, at, self.clock, seed);
        self.styled(&mut element);
        self.scene.elements.push(element);
        Some(self.scene.elements.len() - 1)
    }

    pub(super) fn create_to(&mut self, at: Point, modifiers: Modifiers) -> Changes {
        let ix = match self.state {
            State::Points(ix) => ix,
            State::Create(Creation { from, zoom, ix }) => {
                let far = (at[0] - from[0]).hypot(at[1] - from[1]) > super::DRAG_SLOP / zoom;
                let Some(ix) = ix.or_else(|| far.then(|| self.add(from)).flatten()) else {
                    return Changes::default();
                };
                self.state = State::Create(Creation {
                    from,
                    zoom,
                    ix: Some(ix),
                });
                ix
            }
            _ => return Changes::default(),
        };
        let from = match self.state {
            State::Create(creation) => creation.from,
            _ => at,
        };
        let tool = self.tool;
        if let Some(element) = self.scene.elements.get_mut(ix) {
            shape(element, tool, from, at, modifiers.shift);
        }
        Changes {
            elements: vec![ix],
            ..Changes::default()
        }
    }

    pub(super) fn release_creation(&mut self) -> Changes {
        let State::Create(Creation { from, zoom, ix }) = self.state else {
            return Changes::default();
        };
        self.state = State::Idle;
        match ix {
            Some(ix) => {
                if let Some(element) = self.scene.elements.get_mut(ix)
                    && self.tool == Tool::Freedraw
                {
                    let fewer = thin(&points(element), CLOSEST / zoom);
                    element.raw.insert("points".into(), json!(fewer));
                    measure(element);
                }
                self.complete(ix)
            }
            // Um clique começa a linha ponto a ponto.
            None if self.tool.by_points() => {
                let Some(ix) = self.add(from) else {
                    return Changes::default();
                };
                if let Some(element) = self.scene.elements.get_mut(ix) {
                    lead(element, from, false);
                }
                self.state = State::Points(ix);
                Changes {
                    elements: vec![ix],
                    ..Changes::default()
                }
            }
            None => Changes::default(),
        }
    }

    /// Um clique a mais numa linha ponto a ponto; o duplo a termina.
    pub(super) fn add_point(
        &mut self,
        at: Point,
        zoom: f64,
        clicks: usize,
        modifiers: Modifiers,
    ) -> Changes {
        let State::Points(ix) = self.state else {
            return Changes::default();
        };
        if clicks >= 2 {
            return self.finish();
        }
        let Some(element) = self.scene.elements.get_mut(ix) else {
            return Changes::default();
        };
        lead(element, at, modifiers.shift);
        let all = points(element);
        if let [.., before, last] = all.as_slice()
            && (last[0] - before[0]).hypot(last[1] - before[1]) > super::DRAG_SLOP / zoom
        {
            let floating = json!(last);
            if let Some(list) = point_list(element) {
                list.push(floating);
            }
        }
        Changes {
            elements: vec![ix],
            ..Changes::default()
        }
    }

    /// Termina a linha ponto a ponto, sem o ponto que segue o ponteiro.
    pub(super) fn finish(&mut self) -> Changes {
        let State::Points(ix) = self.state else {
            return Changes::default();
        };
        self.state = State::Idle;
        if let Some(element) = self.scene.elements.get_mut(ix) {
            if let Some(list) = point_list(element) {
                list.pop();
            }
            measure(element);
        }
        self.complete(ix)
    }

    /// O elemento pronto fica escolhido, na Seleção; o de tamanho zero sai.
    fn complete(&mut self, ix: usize) -> Changes {
        let empty = self
            .scene
            .elements
            .get(ix)
            .is_none_or(|one| one.width == 0. && one.height == 0.);
        if empty {
            return self.discard(ix);
        }
        let mut elements = self.tie(ix, [true, true]);
        elements.push(ix);
        elements.sort_unstable();
        if !self.keeps_tool {
            self.tool = Tool::Select;
            self.selected = BTreeSet::from([ix]);
        }
        Changes {
            elements,
            done: true,
            ..Changes::default()
        }
    }

    /// Tira da cena o elemento que estava sendo criado, o último dela.
    pub(super) fn discard(&mut self, ix: usize) -> Changes {
        self.scene.elements.truncate(ix);
        Changes {
            elements: vec![ix],
            ..Changes::default()
        }
    }
}
