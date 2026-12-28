//! A cena vira SVG e o SVG vira imagem: o mesmo caminho para a aba, para a
//! nota, para o PNG e para o HTML exportado. Sem janela e sem GPUI. As opções de
//! cada forma são as do Excalidraw (`shape.ts` e `bounds.ts`, MIT, Copyright
//! (c) 2020 Excalidraw).

mod arrowheads;
mod colors;
mod fonts;
mod freehand;
mod images;
mod lines;
mod raster;
mod rough;
mod shapes;
mod text;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::rc::Rc;

use scriba_shell::svg::MAX_OWN_BYTES;
use serde_json::Value;

use crate::scene::{Element, Kind, Scene};

pub(crate) use colors::color;
pub(crate) use fonts::bundled as bundled_fonts;
pub(crate) use fonts::line_height;
pub use images::linked_files;
pub(crate) use images::{data_url, decode, targets as image_targets};
pub(crate) use lines::is_loop;
pub(crate) use raster::most_zoom;
pub use raster::{
    MAX_SIDE, Pixels, Tree, fits, outline_svg, parse, raster, render, render_whole, trimmed,
};
use rough::Point;
pub(crate) use rough::{flatten, segment_distance_sq, spline};
pub(crate) use shapes::corner_radius;
#[cfg(test)]
pub(crate) use text::MEASURED;
pub(crate) use text::{Font, pieces};

/// Além disto um número do arquivo não é desenho, e prenderia o programa.
const LIMIT: f64 = 1e6;

/// O tema escuro muda só o que se vê; o arquivo guarda as cores originais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// Os bytes da imagem que `## Embedded Files` aponta (`imagem.png`). Quem chama
/// acha o arquivo no vault e não sai dele.
pub type Load<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

/// O que o desenho de cada elemento precisa saber.
struct Context<'a> {
    scene: &'a Scene,
    theme: Theme,
    load: Load<'a>,
    /// As molduras por id, que recortam o que está nelas.
    frames: HashMap<&'a str, &'a Element>,
    /// Os textos escritos em formas e setas, pelo id de quem os tem.
    labels: HashMap<&'a str, &'a Element>,
    /// Os endereços das imagens já lidas, por `fileId`.
    images: RefCell<HashMap<String, Option<Rc<str>>>>,
    /// O que as imagens e o resto do SVG ainda podem somar: a mesma imagem pode
    /// estar em milhares de elementos, e sem lugar para ela os traços ficam.
    for_images: Room,
    for_strokes: Room,
}

/// Os bytes que ainda cabem.
struct Room(Cell<usize>);

impl Default for Room {
    fn default() -> Self {
        Self(Cell::new(MAX_OWN_BYTES))
    }
}

impl Room {
    fn any(&self) -> bool {
        self.0.get() > 0
    }

    /// Gasta `bytes`; se não cabem, mais nada cabe.
    fn take(&self, bytes: usize) -> bool {
        let left = self.0.get().checked_sub(bytes);
        self.0.set(left.unwrap_or_default());
        left.is_some()
    }
}

impl<'a> Context<'a> {
    fn new(scene: &'a Scene, theme: Theme, load: Load<'a>) -> Self {
        let frames = scene
            .elements
            .iter()
            .filter(|one| one.kind == Kind::Frame && !one.is_deleted)
            .map(|one| (one.id.as_str(), one))
            .collect();
        let labels = scene
            .elements
            .iter()
            .filter(|one| one.kind == Kind::Text && !one.is_deleted)
            .filter_map(|one| Some((one.container_id()?, one)))
            .collect();
        Self {
            scene,
            theme,
            load,
            frames,
            labels,
            images: RefCell::default(),
            for_images: Room::default(),
            for_strokes: Room::default(),
        }
    }
}

/// O SVG em montagem. `id` separa os recortes de cada elemento.
#[derive(Default)]
struct Out {
    body: String,
    defs: String,
    id: usize,
}

pub(crate) fn bounded(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(-LIMIT, LIMIT)
    } else {
        0.
    }
}

/// Um número próprio do tipo, que fica no JSON do elemento.
fn number(value: Option<&Value>) -> Option<f64> {
    value?.as_f64().map(bounded)
}

fn text_field<'a>(element: &'a Element, key: &str) -> Option<&'a str> {
    element.raw.get(key)?.as_str()
}

/// Os pontos de uma linha ou de um traço, a partir de `x`, `y`. Nunca vazio.
pub(crate) fn points(element: &Element) -> Vec<Point> {
    let list = element.raw.get("points").and_then(Value::as_array);
    let mut points: Vec<Point> = list
        .into_iter()
        .flatten()
        .filter_map(|point| Some([number(point.get(0))?, number(point.get(1))?]))
        .collect();
    if points.is_empty() {
        points.push([0., 0.]);
    }
    points
}

pub(crate) fn has_points(element: &Element) -> bool {
    matches!(element.kind, Kind::Line | Kind::Arrow | Kind::Freedraw)
}

/// Os cantos do elemento antes do giro, a partir de `x`, `y`.
pub(crate) fn extent(element: &Element) -> [Point; 2] {
    let corners = if has_points(element) {
        points(element)
    } else {
        vec![[0., 0.], [bounded(element.width), bounded(element.height)]]
    };
    let start = [[f64::MAX; 2], [f64::MIN; 2]];
    corners.iter().fold(start, |[low, high], point| {
        [
            [low[0].min(point[0]), low[1].min(point[1])],
            [high[0].max(point[0]), high[1].max(point[1])],
        ]
    })
}

/// O centro em torno do qual o elemento gira, a partir de `x`, `y`.
fn center(element: &Element) -> Point {
    let [low, high] = extent(element);
    [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.]
}

/// Quanto o desenho passa dos cantos: traço, tremido, pontas de seta, nomes.
pub(crate) fn margin(element: &Element) -> f64 {
    let ink = 8. + 5. * shapes::stroke_width(element) + 4. * shapes::roughness(element);
    let beyond = match element.kind {
        Kind::Arrow => 50.,
        Kind::Text => number(element.raw.get("fontSize")).unwrap_or(20.).abs(),
        Kind::Frame => 24.,
        _ => 0.,
    };
    // Uma curva passa dos pontos em até um terço do maior trecho.
    let bulge = if has_points(element) && element.roundness.is_some() {
        let points = points(element);
        let pairs = points.iter().zip(points.iter().skip(1));
        pairs
            .map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]))
            .fold(0., f64::max)
            / 3.
    } else {
        0.
    };
    ink + beyond + bulge
}

pub(crate) fn rotate([x, y]: Point, center: Point, angle: f64) -> Point {
    let (sin, cos) = angle.sin_cos();
    let (dx, dy) = (x - center[0], y - center[1]);
    [
        center[0] + dx * cos - dy * sin,
        center[1] + dx * sin + dy * cos,
    ]
}

fn live<'a>(elements: &'a [&Element]) -> impl Iterator<Item = &'a Element> {
    elements.iter().copied().filter(|one| !one.is_deleted)
}

/// O retângulo da cena que o `svg` desses elementos cobre, com a folga. É onde
/// a imagem deles vai.
pub fn area(elements: &[&Element]) -> Rect {
    let mut low = [f64::MAX; 2];
    let mut high = [f64::MIN; 2];
    let frames = live(elements).filter(|one| one.kind == Kind::Frame);
    let frames: HashSet<&str> = frames.map(|one| one.id.as_str()).collect();
    // O que está numa moldura é recortado nela: quem conta é a moldura.
    let framed = |one: &Element| {
        let frame = text_field(one, "frameId");
        one.kind != Kind::Frame && frame.is_some_and(|id| frames.contains(id))
    };
    for element in live(elements).filter(|one| !framed(one)) {
        let [min, max] = extent(element);
        let spare = margin(element);
        let center = center(element);
        let angle = bounded(element.angle);
        for x in [min[0] - spare, max[0] + spare] {
            for y in [min[1] - spare, max[1] + spare] {
                let [x, y] = rotate([x, y], center, angle);
                let at = [x + bounded(element.x), y + bounded(element.y)];
                low = [low[0].min(at[0]), low[1].min(at[1])];
                high = [high[0].max(at[0]), high[1].max(at[1])];
            }
        }
    }
    if low[0] > high[0] {
        (low, high) = ([0., 0.], [1., 1.]);
    }
    Rect {
        x: low[0],
        y: low[1],
        width: high[0] - low[0],
        height: high[1] - low[1],
    }
}

/// O giro de um elemento, para o `transform` dele ou do recorte de moldura.
fn turn(element: &Element, center: Point) -> String {
    let angle = bounded(element.angle);
    if angle == 0. {
        return String::new();
    }
    format!(
        " rotate({} {} {})",
        angle.to_degrees(),
        center[0],
        center[1]
    )
}

fn draw(context: &Context, element: &Element, out: &mut Out) {
    match element.kind {
        Kind::Rectangle => shapes::rectangle(context, element, out),
        Kind::Diamond => shapes::diamond(context, element, out),
        Kind::Ellipse => shapes::ellipse(context, element, out),
        Kind::Line | Kind::Arrow => lines::draw(context, element, out),
        Kind::Freedraw => freehand::draw(context, element, out),
        Kind::Text => text::draw(context, element, out),
        Kind::Image => images::draw(context, element, out),
        Kind::Frame => shapes::frame(context, element, out),
        Kind::Unknown => shapes::unknown(context, element, out),
    }
}

/// O recorte da moldura em que o elemento está.
fn frame_clip(element: &Element, frame: &Element, id: usize) -> String {
    let (x, y) = (bounded(frame.x), bounded(frame.y));
    let [cx, cy] = center(frame);
    let (width, height) = (bounded(frame.width).abs(), bounded(frame.height).abs());
    let turn = turn(frame, [x + cx, y + cy]);
    format!(
        "<clipPath id=\"frame{}-{id}\"><rect x=\"{x}\" y=\"{y}\" width=\"{width}\" \
         height=\"{height}\" transform=\"{}\"/></clipPath>",
        element.seed,
        turn.trim_start()
    )
}

/// Os elementos pedidos, na ordem dada, num SVG que cobre a `area` deles. Os
/// apagados ficam de fora; o fundo do quadro é de quem mostra. Com uma imagem
/// SVG, a primeira chamada lê as fontes do sistema: fora da thread da interface.
pub fn svg(scene: &Scene, elements: &[&Element], theme: Theme, load: Load) -> String {
    document(&Context::new(scene, theme, load), elements)
}

/// Um `svg` para cada elemento que não foi apagado, na ordem da cena, com a
/// `area` dele. Fora da thread da interface, como o `svg`.
pub fn layers<'a>(
    scene: &'a Scene,
    theme: Theme,
    load: Load<'a>,
) -> impl Iterator<Item = (Rect, String)> {
    let context = Context::new(scene, theme, load);
    let elements = scene.elements.iter().filter(|one| !one.is_deleted);
    elements.map(move |one| (area(&[one]), document(&context, &[one])))
}

fn document(context: &Context, elements: &[&Element]) -> String {
    let mut out = Out::default();
    for (id, element) in live(elements).enumerate() {
        // O que passa do que cabe na memória fica de fora.
        if !context.for_strokes.any() {
            break;
        }
        let before = out.body.len() + out.defs.len();
        out.id = id;
        let frame = text_field(element, "frameId").and_then(|id| context.frames.get(id));
        if let Some(frame) = frame {
            out.defs.push_str(&frame_clip(element, frame, id));
            let _ = write!(
                out.body,
                "<g clip-path=\"url(#frame{}-{id})\">",
                element.seed
            );
        }
        let (x, y) = (bounded(element.x), bounded(element.y));
        let opacity = bounded(element.opacity).clamp(0., 100.) / 100.;
        let _ = write!(
            out.body,
            "<g transform=\"translate({x} {y}){}\" opacity=\"{opacity}\">",
            turn(element, center(element))
        );
        draw(context, element, &mut out);
        out.body.push_str("</g>");
        if frame.is_some() {
            out.body.push_str("</g>");
        }
        if element.kind != Kind::Image {
            let grown = out.body.len() + out.defs.len() - before;
            context.for_strokes.take(grown);
        }
    }
    let Rect {
        x,
        y,
        width,
        height,
    } = area(elements);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"{x} {y} {width} {height}\"><defs>{}</defs>{}</svg>",
        out.defs, out.body
    )
}

#[cfg(test)]
mod tests;
