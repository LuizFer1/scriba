//! O SVG vira imagem, pelo `resvg`, ou vira um SVG só com contornos. Aqui o
//! `usvg` não lê arquivo nenhum nem a rede: só o que vem em `data:`.

use resvg::tiny_skia::{Pixmap, Transform};
pub use resvg::usvg::Tree;
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, WriteOptions};

use super::{Load, Rect, Theme, fonts, svg};
use crate::scene::{Element, Scene};

/// A imagem pintada, com o canal alfa pré-multiplicado.
pub type Pixels = Pixmap;

/// O lado maior de uma imagem pintada, em pixels.
pub const MAX_SIDE: f64 = 4096.;
/// Uma imagem maior que isto não é aberta: poucos bytes podem pedir gigabytes.
const MAX_IMAGE_PIXELS: usize = 64_000_000;

/// `.svgz`: o `usvg` o descompacta sem teto, e poucos bytes pedem gigabytes.
fn compressed(data: &[u8]) -> bool {
    data.starts_with(&[0x1f, 0x8b])
}

fn options() -> Options<'static> {
    let decode = ImageHrefResolver::default_data_resolver();
    Options {
        fontdb: fonts::database(),
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, options| {
                let size = imagesize::blob_size(&data);
                let huge = size
                    .is_ok_and(|size| size.width.saturating_mul(size.height) > MAX_IMAGE_PIXELS);
                if huge || compressed(&data) {
                    return None::<ImageKind>;
                }
                decode(mime, data, options)
            }),
            resolve_string: Box::new(|_, _| None),
        },
        ..Options::default()
    }
}

/// Um SVG de fora reescrito pelo `usvg`: ficam os desenhos; script, evento e
/// endereço externo não passam.
pub(super) fn sanitize(data: &[u8]) -> Option<String> {
    if compressed(data) {
        return None;
    }
    let tree = Tree::from_data(data, &options()).ok()?;
    Some(tree.to_string(&WriteOptions::default()))
}

/// O `svg` lido, para pintar mais de uma vez. A primeira chamada lê as fontes
/// do sistema: fora da thread da interface.
pub fn parse(svg: &str) -> Option<Tree> {
    Tree::from_str(svg, &options()).ok()
}

/// O desenho `svg` no `zoom`, como em [`render`].
pub fn raster(svg: &str, zoom: f64, clip: Option<Rect>) -> Option<Pixels> {
    render(&parse(svg)?, zoom, clip)
}

/// O desenho no `zoom`, inteiro ou só o `clip`, em unidades dele a partir do
/// canto. Passando de 4096 px num lado, o zoom diminui até caber.
pub fn render(tree: &Tree, zoom: f64, clip: Option<Rect>) -> Option<Pixels> {
    let size = tree.size();
    let view = clip.unwrap_or(Rect {
        x: 0.,
        y: 0.,
        width: size.width().into(),
        height: size.height().into(),
    });
    let zoom = zoom.min(MAX_SIDE / view.width).min(MAX_SIDE / view.height);
    paint(tree, view, zoom, MAX_SIDE)
}

/// Se um desenho deste tamanho sai inteiro no `zoom` pedido por
/// [`render_whole`].
pub fn fits(width: f64, height: f64, zoom: f64) -> bool {
    (width * zoom).ceil() * (height * zoom).ceil() <= MAX_IMAGE_PIXELS as f64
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
    fits(view.width, view.height, zoom)
        .then(|| paint(tree, view, zoom, f64::INFINITY))
        .flatten()
}

fn paint(tree: &Tree, view: Rect, zoom: f64, max_side: f64) -> Option<Pixels> {
    if !(zoom > 0. && zoom.is_finite()) {
        return None;
    }
    let side = |length: f64| (length * zoom).ceil().clamp(1., max_side) as u32;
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
/// fontes. É o que se exporta. `id_prefix` começa todo `id`, para dois desenhos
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
    let tree = Tree::from_str(&drawing, &options()).ok()?;
    let write = WriteOptions {
        id_prefix: Some(id_prefix.to_owned()),
        ..WriteOptions::default()
    };
    Some(tree.to_string(&write))
}
