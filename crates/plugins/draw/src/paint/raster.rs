//! O SVG vira imagem, pelo `resvg`, ou vira um SVG só com contornos. A leitura é
//! a de [`scriba_shell::svg`], que não abre arquivo nenhum nem a rede.

use resvg::tiny_skia::{Pixmap, Transform};
pub use resvg::usvg::Tree;
use resvg::usvg::WriteOptions;
use scriba_shell::svg::{MAX_PIXELS, largest_pattern, read, read_own, write};

use super::{Load, Rect, Theme, fonts, svg};
use crate::scene::{Element, Scene};

/// A imagem pintada, com o canal alfa pré-multiplicado.
pub type Pixels = Pixmap;

/// O lado maior de uma imagem pintada, em pixels.
pub const MAX_SIDE: f64 = 4096.;
/// A folga em volta de um desenho numa nota ou exportado, como no Excalidraw.
const PADDING: f64 = 10.;

/// Um SVG de fora reescrito pelo `usvg`: ficam os desenhos; script, evento e
/// endereço externo não passam.
pub(super) fn sanitize(data: &[u8]) -> Option<String> {
    let tree = read(data, fonts::database())?;
    Some(write(&tree, &WriteOptions::default()))
}

/// O `svg` lido, para pintar mais de uma vez. A primeira chamada lê as fontes
/// do sistema: fora da thread da interface.
pub fn parse(svg: &str) -> Option<Tree> {
    read_own(svg, fonts::database())
}

/// O desenho `svg` no `zoom`, como em [`render`].
pub fn raster(svg: &str, zoom: f64, clip: Option<Rect>) -> Option<Pixels> {
    render(&parse(svg)?, zoom, clip)
}

/// O que o desenho ocupa de verdade, com a folga, em unidades dele a partir do
/// canto: a `area` é medida por alto, para nada ser cortado.
pub fn trimmed(tree: &Tree) -> Rect {
    let (ink, size) = (tree.root().abs_layer_bounding_box(), tree.size());
    let x = (f64::from(ink.left()) - PADDING).max(0.);
    let y = (f64::from(ink.top()) - PADDING).max(0.);
    let right = (f64::from(ink.right()) + PADDING).min(size.width().into());
    let bottom = (f64::from(ink.bottom()) + PADDING).min(size.height().into());
    Rect {
        x,
        y,
        width: (right - x).max(1.),
        height: (bottom - y).max(1.),
    }
}

/// O maior zoom em que os padrões do desenho cabem na memória.
pub fn most_zoom(tree: &Tree) -> f64 {
    (MAX_PIXELS as f64 / largest_pattern(tree)).sqrt()
}

/// O desenho no `zoom`, inteiro ou só o `clip`, em unidades dele a partir do
/// canto. Passando de 4096 px num lado, ou de [`most_zoom`], o zoom diminui até
/// caber.
pub fn render(tree: &Tree, zoom: f64, clip: Option<Rect>) -> Option<Pixels> {
    let size = tree.size();
    let view = clip.unwrap_or(Rect {
        x: 0.,
        y: 0.,
        width: size.width().into(),
        height: size.height().into(),
    });
    let zoom = zoom
        .min(MAX_SIDE / view.width)
        .min(MAX_SIDE / view.height)
        .min(most_zoom(tree));
    paint(tree, view, zoom, MAX_SIDE)
}

/// Se um desenho deste tamanho sai inteiro no `zoom` pedido por
/// [`render_whole`].
pub fn fits(width: f64, height: f64, zoom: f64) -> bool {
    (width * zoom).ceil() * (height * zoom).ceil() <= MAX_PIXELS as f64
}

/// O desenho inteiro no `zoom` pedido, sem o teto de lado da tela: é o que se
/// exporta. Nada, se passar do total de pixels.
pub fn render_whole(tree: &Tree, zoom: f64) -> Option<Pixels> {
    let size = tree.size();
    let view = Rect {
        x: 0.,
        y: 0.,
        width: size.width().into(),
        height: size.height().into(),
    };
    (fits(view.width, view.height, zoom) && zoom <= most_zoom(tree))
        .then(|| paint(tree, view, zoom, f64::INFINITY))
        .flatten()
}

fn paint(tree: &Tree, view: Rect, zoom: f64, max_side: f64) -> Option<Pixels> {
    if !(zoom > 0. && zoom.is_finite()) {
        return None;
    }
    // Um resto de conta não vale um pixel a mais: a imagem seria esticada.
    let side = |length: f64| (length * zoom - 1e-3).ceil().clamp(1., max_side) as u32;
    let mut pixels = Pixmap::new(side(view.width), side(view.height))?;
    let transform = Transform::from_row(
        zoom as f32,
        0.,
        0.,
        zoom as f32,
        (-view.x * zoom) as f32,
        (-view.y * zoom) as f32,
    );
    resvg::render(tree, transform, &mut pixels.as_mut());
    Some(pixels)
}

/// O `svg` dos elementos com o texto virado em contorno: abre igual sem as
/// fontes, no tamanho de [`trimmed`]. É o que se exporta. `id_prefix` começa todo `id`, para dois desenhos
/// na mesma página não dividirem um recorte. A primeira chamada lê as fontes do
/// sistema: fora da thread da interface.
pub fn outline_svg(
    scene: &Scene,
    elements: &[&Element],
    theme: Theme,
    load: Load,
    id_prefix: &str,
) -> Option<String> {
    let drawing = svg(scene, elements, theme, load);
    let tree = parse(&drawing)?;
    let options = WriteOptions {
        id_prefix: Some(id_prefix.to_owned()),
        ..WriteOptions::default()
    };
    let whole = write(&tree, &options);
    let (_, body) = whole.split_once('>')?;
    let body = body.trim_end().strip_suffix("</svg>")?;
    let view = trimmed(&tree);
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
         width=\"{}\" height=\"{}\"><g transform=\"translate({} {})\">{body}</g></svg>",
        view.width, view.height, -view.x, -view.y
    ))
}
