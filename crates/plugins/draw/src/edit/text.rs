//! O texto no quadro: o que um duplo clique ou o Enter escrevem, a quebra pela
//! largura da forma e o lugar do texto nela. A cena só muda quando o campo
//! fecha. A quebra e as folgas são as do Excalidraw (MIT).

use std::collections::BTreeSet;
use std::f64::consts::SQRT_2;

use serde_json::{Value, json};

use super::create::blank;
use super::hit::{Quad, within};
use super::{Changes, Editor, Point, State, Tool, select};
use crate::paint::{Font, pieces, points, rotate, spline};
use crate::scene::{Element, Kind, Scene};

/// A folga entre o texto e a borda da forma.
const PADDING: f64 = 5.;
/// A parte da largura de uma seta que o texto dela ocupa, e o mínimo em
/// tamanhos de letra.
const ARROW_SHARE: f64 = 0.7;
const ARROW_LETTERS: f64 = 11.;
/// O lado de uma forma que fica parado quando o texto a faz crescer: o alto,
/// o meio (0) ou o baixo (1).
const TOP: f64 = -1.;
/// O plugin do Obsidian só reconhece ids de 8 letras e números na lista de
/// textos da nota.
pub(super) const ID_LENGTH: usize = 8;
const ID_LETTERS: u64 = 62;

/// Um texto sendo escrito.
#[derive(Clone)]
pub(crate) struct Typing {
    /// O elemento como era, ou como vai nascer.
    element: Element,
    /// O que o campo mostra ao abrir.
    pub original: String,
}

impl Typing {
    /// Um texto solto que vai nascer em `at`.
    pub(super) fn at(editor: &mut Editor, at: Point) -> Self {
        editor.new_text(at, None)
    }

    fn of(element: Element) -> Self {
        let original = normalized(element.source_text().unwrap_or_default());
        Self { element, original }
    }
}

/// O texto como o Excalidraw o guarda.
fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\t', "        ")
}

/// Uma linha quebrada na largura: entre palavras ou depois de um hífen, e no
/// meio só de uma palavra que não cabe sozinha.
fn wrap_line(line: &str, width: f64, font: &Font) -> String {
    if font.width(line) <= width {
        return line.to_owned();
    }
    let fits = |text: &str| font.width(text.trim_end()) <= width;
    let mut lines: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut push = |current: &mut String| {
        let line = std::mem::take(current);
        if !line.trim_end().is_empty() {
            lines.push(line.trim_end().to_owned());
        }
    };
    for word in pieces(line) {
        let longer = format!("{current}{word}");
        if fits(&longer) {
            current = longer;
            continue;
        }
        push(&mut current);
        if fits(word) {
            current = word.to_owned();
            continue;
        }
        let mut used = 0.;
        for letter in word.chars() {
            let wide = font.width(letter.encode_utf8(&mut [0; 4]));
            if !current.is_empty() && used + wide > width && !letter.is_whitespace() {
                push(&mut current);
                used = 0.;
            }
            current.push(letter);
            used += wide;
        }
    }
    push(&mut current);
    lines.join("\n")
}

fn wrap(text: &str, width: f64, font: &Font) -> String {
    let lines = text.split('\n').map(|line| wrap_line(line, width, font));
    lines.collect::<Vec<_>>().join("\n")
}

/// A largura e a altura de um texto já quebrado.
fn measure(text: &str, font: &Font) -> [f64; 2] {
    let widest = text.split('\n').map(|line| font.width(line));
    let lines = text.split('\n').count() as f64;
    [widest.fold(0., f64::max), lines * font.line]
}

/// O que a forma ou seta deixa para o texto: o retângulo dentro dela. Cabe ao
/// menos uma letra na largura, para uma forma estreita não virar uma coluna.
pub(crate) fn room(container: &Element, size: f64) -> [f64; 2] {
    let sides = [container.width.abs(), container.height.abs()];
    let inside = match container.kind {
        Kind::Arrow => {
            let width = (sides[0] * ARROW_SHARE).max(size * ARROW_LETTERS);
            return [width, f64::INFINITY];
        }
        Kind::Ellipse => sides.map(|side| (side / SQRT_2).round()),
        Kind::Diamond => sides.map(|side| (side / 2.).round()),
        _ => sides,
    };
    let [width, height] = inside.map(|side| (side - 2. * PADDING).max(0.));
    [width.max(size), height]
}

/// A altura de uma forma em que cabe um texto de altura `height`.
fn tall_enough(kind: Kind, height: f64) -> f64 {
    let padded = height.ceil() + 2. * PADDING;
    match kind {
        Kind::Ellipse => (padded * SQRT_2).round(),
        Kind::Diamond => padded * 2.,
        _ => padded,
    }
}

/// Aumenta a altura da forma sem tirar do lugar o lado `held` dela.
fn grow(container: &mut Element, height: f64, held: f64) {
    let quad = Quad::of(container);
    let [x, y] = quad.place([0., -held * (height - container.height) / 2.]);
    container.height = height;
    container.x = x - container.width / 2.;
    container.y = y - height / 2.;
}

/// O meio do caminho de uma seta, na cena.
fn halfway(arrow: &Element) -> Point {
    let points = points(arrow);
    let half = points.len() / 2;
    let at = |ix: usize| points.get(ix).copied().unwrap_or_default();
    let local = if points.len() % 2 == 1 {
        at(half)
    } else {
        // O trecho do meio: na curva do rough, o ponto em t = 0,5.
        let curve = spline(&points);
        let controls = half.checked_sub(1).and_then(|ix| curve.get(3 * ix..));
        match controls {
            Some(&[a, b, c, d, ..]) if arrow.roundness.is_some() => {
                [0, 1].map(|axis| (a[axis] + 3. * (b[axis] + c[axis]) + d[axis]) / 8.)
            }
            _ => {
                let [a, b] = [at(half.saturating_sub(1)), at(half)];
                [0, 1].map(|axis| (a[axis] + b[axis]) / 2.)
            }
        }
    };
    let center = Quad::of(arrow).center;
    rotate(
        [arrow.x + local[0], arrow.y + local[1]],
        center,
        arrow.angle,
    )
}

/// De que lado o texto encosta: -1, 0 ou 1.
pub(crate) fn side(text: &Element, field: &str) -> f64 {
    match text.raw.get(field).and_then(Value::as_str) {
        Some("center" | "middle") => 0.,
        Some("right" | "bottom") => 1.,
        _ => -1.,
    }
}

/// Grava no elemento o que o usuário escreveu.
fn set_written(text: &mut Element, written: &str) {
    text.raw.insert("originalText".into(), written.into());
    // `rawText` é do plugin do Obsidian: só quem já tem continua com ele.
    if text.raw.contains_key("rawText") {
        text.raw.insert("rawText".into(), written.into());
    }
}

/// Um texto solto cresce do alto e do lado em que encosta.
fn compose_free(text: &mut Element, written: &str) {
    let font = Font::of(text);
    let automatic = text.raw.get("autoResize") != Some(&Value::Bool(false));
    let wrapped = if automatic {
        written.to_owned()
    } else {
        wrap(written, text.width, &font)
    };
    let [mut width, height] = measure(&wrapped, &font);
    if !automatic {
        width = text.width;
    }
    let side = side(text, "textAlign");
    let before = Quad::of(text);
    let anchor = before.place([side * before.half[0], -before.half[1]]);
    let turned = Quad {
        center: [0., 0.],
        half: [width / 2., height / 2.],
        angle: before.angle,
    };
    let away = turned.place([side * width / 2., -height / 2.]);
    text.x = anchor[0] - away[0] - width / 2.;
    text.y = anchor[1] - away[1] - height / 2.;
    (text.width, text.height) = (width, height);
    text.raw.insert("text".into(), wrapped.into());
}

/// Um texto numa forma quebra na largura dela e fica no lugar que o
/// alinhamento diz; numa seta, no meio do caminho.
fn compose_inside(text: &mut Element, container: &mut Element, written: &str, held: f64) {
    let font = Font::of(text);
    let wrapped = wrap(written, room(container, font.size)[0], &font);
    let [width, height] = measure(&wrapped, &font);
    let arrow = container.kind == Kind::Arrow;
    if !arrow && height > room(container, font.size)[1] {
        grow(container, tall_enough(container.kind, height), held);
    }
    let [x, y] = if arrow {
        halfway(container)
    } else {
        let [wide, high] = room(container, font.size);
        Quad::of(container).place([
            side(text, "textAlign") * (wide - width) / 2.,
            side(text, "verticalAlign") * (high - height) / 2.,
        ])
    };
    (text.x, text.y) = (x - width / 2., y - height / 2.);
    (text.width, text.height) = (width, height);
    text.angle = if arrow { 0. } else { container.angle };
    text.raw.insert("text".into(), wrapped.into());
}

/// Compõe de novo o texto `ix`, com a letra e o alinhamento que ele passou a
/// ter. Devolve os elementos mudados.
pub(super) fn recompose(elements: &mut [Element], ix: usize) -> Vec<usize> {
    let Some(mut text) = elements.get(ix).cloned() else {
        return Vec::new();
    };
    let around = text.container_id().and_then(|id| place_of(elements, id));
    if let Some(around) = around {
        refit(elements, std::iter::once(ix), |_| TOP);
        return vec![around, ix];
    }
    let written = ["originalText", "text"]
        .iter()
        .find_map(|key| text.raw.get(*key)?.as_str());
    let written = written.unwrap_or_default().to_owned();
    compose_free(&mut text, &written);
    if let Some(slot) = elements.get_mut(ix) {
        *slot = text;
    }
    vec![ix]
}

fn compose(text: &mut Element, container: Option<&mut Element>, written: &str) {
    match container {
        Some(container) => compose_inside(text, container, written, TOP),
        None => compose_free(text, written),
    }
    set_written(text, written);
}

/// Onde está o elemento `id`, se não foi apagado.
fn place_of(elements: &[Element], id: &str) -> Option<usize> {
    let mut all = elements.iter();
    all.position(|one| one.id == id && !one.is_deleted)
}

/// Leva à cena o que o campo tem. Devolve os elementos mudados.
fn put(scene: &mut Scene, typing: &Typing, value: &str) -> BTreeSet<usize> {
    let value = normalized(value);
    // Sem mudança, o texto fica como veio, com a quebra e as medidas dele.
    if value == typing.original {
        return BTreeSet::new();
    }
    let id = typing.element.id.as_str();
    let elements = &mut scene.elements;
    let found = place_of(elements, id);
    let around = typing
        .element
        .container_id()
        .and_then(|id| place_of(elements, id));
    let mut container = around.and_then(|ix| elements.get(ix).cloned());
    let changed = |ix: usize| [Some(ix), around].into_iter().flatten().collect();
    if value.trim().is_empty() {
        let Some(text) = found.and_then(|ix| elements.get_mut(ix)) else {
            return BTreeSet::new();
        };
        text.is_deleted = true;
        if let Some(shape) = around.and_then(|ix| elements.get_mut(ix)) {
            let other = |bound: &Value| bound.get("id").and_then(Value::as_str) != Some(id);
            shape.bound_elements.retain(other);
        }
        return found.map(changed).unwrap_or_default();
    }
    let mut text = found
        .and_then(|ix| elements.get(ix))
        .unwrap_or(&typing.element)
        .clone();
    if container.is_none() && text.container_id().is_some() {
        // A forma sumiu enquanto se escrevia: o texto fica solto.
        text.raw.insert("containerId".into(), Value::Null);
    }
    compose(&mut text, container.as_mut(), &value);
    if let (Some(ix), Some(mut shape)) = (around, container) {
        let listed = |bound: &Value| bound.get("id").and_then(Value::as_str) == Some(id);
        if !shape.bound_elements.iter().any(listed) {
            shape
                .bound_elements
                .push(json!({ "type": "text", "id": id }));
        }
        if let Some(slot) = elements.get_mut(ix) {
            *slot = shape;
        }
    }
    let ix = found.unwrap_or(elements.len());
    match elements.get_mut(ix) {
        Some(slot) => *slot = text,
        None => elements.push(text),
    }
    changed(ix)
}

/// Depois de redimensionar, o texto de cada forma do gesto quebra de novo e
/// volta para o lugar; `held` diz o lado parado de cada forma. Só o texto na
/// tela muda: o escrito fica, que no Obsidian tem a marcação em `rawText`.
pub(super) fn refit(
    elements: &mut [Element],
    gesture: impl Iterator<Item = usize>,
    held: impl Fn(&Element) -> f64,
) {
    for ix in gesture {
        let Some(mut text) = elements
            .get(ix)
            .filter(|one| one.kind == Kind::Text)
            .cloned()
        else {
            continue;
        };
        let written = ["originalText", "text"]
            .iter()
            .find_map(|key| text.raw.get(*key)?.as_str());
        let written = written.unwrap_or_default().to_owned();
        let around = text.container_id().and_then(|id| place_of(elements, id));
        let Some((at, mut shape)) = around.and_then(|at| Some((at, elements.get(at)?.clone())))
        else {
            continue;
        };
        if written.is_empty() {
            continue;
        }
        // Sem ele, a quebra nova passaria por escrita.
        let original = text.raw.entry("originalText");
        original.or_insert_with(|| written.clone().into());
        let held = held(&shape);
        compose_inside(&mut text, &mut shape, &written, held);
        for (slot, new) in [(at, shape), (ix, text)] {
            if let Some(element) = elements.get_mut(slot) {
                *element = new;
            }
        }
    }
}

fn holds_text(element: &Element) -> bool {
    matches!(
        element.kind,
        Kind::Rectangle | Kind::Diamond | Kind::Ellipse | Kind::Arrow
    )
}

fn writable(element: &Element) -> bool {
    select::pickable(element) && (element.kind == Kind::Text || holds_text(element))
}

impl Editor {
    pub fn typing(&self) -> Option<&Typing> {
        self.typing.as_ref()
    }

    /// O texto que o campo cobre, pelo lugar na cena.
    pub fn hidden(&self) -> Option<usize> {
        place_of(&self.scene.elements, &self.typing.as_ref()?.element.id)
    }

    /// O texto como ficaria com `value`, e a forma ou seta em que está.
    pub fn preview(&self, value: &str) -> Option<(Element, Option<Element>)> {
        let typing = self.typing.as_ref()?;
        let elements = &self.scene.elements;
        let found = place_of(elements, &typing.element.id).and_then(|ix| elements.get(ix));
        let mut text = found.unwrap_or(&typing.element).clone();
        let around = text.container_id().and_then(|id| place_of(elements, id));
        let mut container = around.and_then(|ix| elements.get(ix).cloned());
        let value = normalized(value);
        if value != typing.original || typing.original.is_empty() {
            compose(&mut text, container.as_mut(), &value);
        }
        Some((text, container))
    }

    /// A cena com o que o campo tem, sem fechá-lo.
    pub fn scene_with(&self, value: &str) -> Scene {
        let mut scene = self.scene.clone();
        if let Some(typing) = &self.typing {
            put(&mut scene, typing, value);
        }
        scene
    }

    /// Fecha o campo e grava; um texto vazio é apagado.
    pub fn commit(&mut self, value: &str) -> Changes {
        let Some(typing) = self.typing.take() else {
            return Changes::default();
        };
        let elements = put(&mut self.scene, &typing, value);
        if !self.keeps_tool {
            self.tool = Tool::Select;
            let text = &typing.element;
            let chosen = text.container_id().unwrap_or(&text.id);
            self.selected = place_of(&self.scene.elements, chosen).into_iter().collect();
        }
        // Mesmo sem mudança aqui: o campo pode ter ido para o texto aberto.
        self.recorded(Changes {
            elements: elements.into_iter().collect(),
            done: true,
            ..Changes::default()
        })
    }

    /// Um texto colado vira um elemento solto.
    pub(super) fn paste_text(&mut self, typing: Typing, value: &str) -> Changes {
        let elements: Vec<usize> = put(&mut self.scene, &typing, value).into_iter().collect();
        self.tool = Tool::Select;
        self.selected = elements.iter().copied().collect();
        Changes {
            done: !elements.is_empty(),
            elements,
            ..Changes::default()
        }
    }

    /// Um texto novo: em `at`, ou dentro de `container`.
    fn new_text(&mut self, at: Point, container: Option<usize>) -> Typing {
        let id = self.fresh_id(ID_LENGTH, ID_LETTERS);
        let seed = self.fresh_seed();
        let mut text = blank("text", id, at, self.clock, seed);
        self.styled(&mut text);
        // O clique cai no meio da primeira linha.
        text.height = Font::of(&text).line;
        text.y -= text.height / 2.;
        if let Some(around) = container.and_then(|ix| self.scene.elements.get(ix)) {
            text.group_ids.clone_from(&around.group_ids);
            for (field, value) in [
                ("containerId", json!(around.id)),
                ("frameId", json!(around.raw.get("frameId"))),
                ("textAlign", json!("center")),
                ("verticalAlign", json!("middle")),
            ] {
                text.raw.insert(field.into(), value);
            }
        }
        Typing::of(text)
    }

    /// O texto do elemento `ix`: ele, o que está escrito nele ou um novo.
    fn text_of(&mut self, ix: usize) -> Option<Typing> {
        let element = self.scene.elements.get(ix).filter(|one| writable(one))?;
        if element.kind == Kind::Text {
            return Some(Typing::of(element.clone()));
        }
        let written = self.scene.elements.iter().find(|one| {
            one.kind == Kind::Text
                && !one.is_deleted
                && one.container_id() == Some(element.id.as_str())
        });
        match written {
            Some(text) => Some(Typing::of(text.clone())),
            None => Some(self.new_text([0., 0.], Some(ix))),
        }
    }

    /// O que escrever em `at`: o elemento ali, a forma em volta, mesmo sem
    /// fundo, ou um texto novo.
    fn text_at(&mut self, at: Point, zoom: f64) -> Option<Typing> {
        let taken = select::topmost(&self.scene, at, zoom)
            .filter(|&ix| self.scene.elements.get(ix).is_some_and(writable));
        let around = || {
            let mut all = self.scene.elements.iter();
            all.rposition(|one| {
                select::pickable(one)
                    && holds_text(one)
                    && one.kind != Kind::Arrow
                    && within(one, at)
            })
        };
        match taken.or_else(around) {
            Some(ix) => self.text_of(ix),
            None => Some(self.new_text(at, None)),
        }
    }

    /// O campo abre quando o botão solta: antes disso o clique ainda daria o
    /// foco ao quadro.
    pub(super) fn write_on_release(&mut self, at: Point, zoom: f64) {
        // Um duplo clique numa alça é só da alça.
        if matches!(&self.state, State::Drag(drag) if drag.grip != super::Grip::Move) {
            return;
        }
        if let Some(typing) = self.text_at(at, zoom) {
            self.state = State::Write(Box::new(typing));
        }
    }

    pub(super) fn open_field(&mut self, typing: Typing) {
        self.selected.clear();
        self.typing = Some(typing);
    }

    /// Enter: termina a linha ponto a ponto ou escreve no escolhido.
    pub(super) fn enter(&mut self) -> Changes {
        if self.by_points() {
            return self.finish();
        }
        let single = self.selected.first().filter(|_| self.selected.len() == 1);
        if let Some(&ix) = single
            && !self.busy()
            && let Some(typing) = self.text_of(ix)
        {
            self.open_field(typing);
        }
        Changes::default()
    }
}
