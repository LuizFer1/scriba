//! O SVG vira imagem, pelo `resvg`, ou vira um SVG só com contornos. Aqui o
//! `usvg` não lê arquivo nenhum nem a rede: só o que vem em `data:`.

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{ImageHrefResolver, ImageKind, Options, Tree, WriteOptions};

use super::{Load, Rect, Theme, fonts, svg};
use crate::scene::{Element, Scene};

/// A imagem pintada, com o canal alfa pré-multiplicado.
pub type Pixels = Pixmap;

const MAX_SIDE: f64 = 4096.;
/// Uma imagem maior que isto não é aberta: poucos bytes podem pedir gigabytes.
const MAX_IMAGE_PIXELS: usize = 64_000_000;

fn options() -> Options<'static> {
    let decode = ImageHrefResolver::default_data_resolver();
    Options {
        fontdb: fonts::database(),
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, options| {
                let size = imagesize::blob_size(&data);
                let huge = size
                    .is_ok_and(|size| size.width.saturating_mul(size.height) > MAX_IMAGE_PIXELS);
                if huge {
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
    // Só XML: um `.svgz` pode crescer sem limite ao abrir.
    let start = data.iter().find(|byte| !byte.is_ascii_whitespace());
    if !matches!(start, Some(b'<' | 0xef)) {
        return None;
    }
    let tree = Tree::from_data(data, &options()).ok()?;
    Some(tree.to_string(&WriteOptions::default()))
}

/// O desenho `svg` no `zoom`, inteiro ou só o `clip`, em unidades dele a partir
/// do canto. Passando de 4096 px num lado, o zoom diminui até caber.
pub fn raster(svg: &str, zoom: f64, clip: Option<Rect>) -> Option<Pixels> {
    let tree = Tree::from_str(svg, &options()).ok()?;
    let size = tree.size();
    let view = clip.unwrap_or(Rect {
        x: 0.,
        y: 0.,
        width: size.width().into(),
        height: size.height().into(),
    });
    let zoom = zoom.min(MAX_SIDE / view.width).min(MAX_SIDE / view.height);
    if !(zoom > 0. && zoom.is_finite()) {
        return None;
    }
    let side = |length: f64| (length * zoom).ceil().clamp(1., MAX_SIDE) as u32;
    let mut pixels = Pixmap::new(side(view.width), side(view.height))?;
    let transform = Transform::from_row(
        zoom as f32,
        0.,
        0.,
        zoom as f32,
        (-view.x * zoom) as f32,
        (-view.y * zoom) as f32,
    );
    resvg::render(&tree, transform, &mut pixels.as_mut());
    Some(pixels)
}

/// O `svg` dos elementos com o texto virado em contorno: abre igual sem as
/// fontes. É o que se exporta.
pub fn outline_svg(
    scene: &Scene,
    elements: &[&Element],
    theme: Theme,
    load: Load,
) -> Option<String> {
    let drawing = svg(scene, elements, theme, load);
    let tree = Tree::from_str(&drawing, &options()).ok()?;
    Some(tree.to_string(&WriteOptions::default()))
}
