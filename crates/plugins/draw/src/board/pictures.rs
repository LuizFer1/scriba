//! Uma imagem por elemento: quem precisa de uma nova, a pintura e a memória.
//! Só o que está à vista, com meia janela de folga, tem imagem; um elemento
//! maior que a janela vira imagem só nessa parte. Sem janela.

use std::sync::Arc;

use gpui_kit::RenderImage;

use crate::files::render_image;
use crate::paint::{MAX_SIDE, Rect, Theme, Tree, layers, parse, render};
use crate::scene::Scene;

/// O que as imagens fora da vista podem ocupar junto com as de dentro.
const KEPT_BYTES: usize = 128 * 1024 * 1024;

/// Um elemento da cena, pronto para pintar.
pub(super) struct Layer {
    /// Onde a imagem dele vai, na cena.
    area: Rect,
    tree: Arc<Tree>,
    picture: Option<Picture>,
}

/// O que foi pintado de um elemento. Sem `image`, a pintura falhou, e não é
/// tentada de novo nessa escala.
pub(super) struct Picture {
    pub image: Option<Arc<RenderImage>>,
    /// A parte da cena que a imagem cobre.
    pub covers: Rect,
    /// Os pixels por unidade da cena pedidos.
    scale: f64,
}

/// Um elemento a pintar.
pub(super) struct Job {
    index: usize,
    area: Rect,
    tree: Arc<Tree>,
    region: Rect,
    scale: f64,
}

/// Das cenas às camadas, na ordem de desenho. Fora da thread da interface.
pub(super) fn read(scene: &Scene, theme: Theme, load: crate::paint::Load) -> Vec<Layer> {
    let drawn = layers(scene, theme, load).into_iter();
    let parsed = drawn.filter_map(|(area, svg)| {
        Some(Layer {
            area,
            tree: Arc::new(parse(&svg)?),
            picture: None,
        })
    });
    parsed.collect()
}

fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let width = (a.x + a.width).min(b.x + b.width) - x;
    let height = (a.y + a.height).min(b.y + b.height) - y;
    (width > 0. && height > 0.).then_some(Rect {
        x,
        y,
        width,
        height,
    })
}

fn contains(outer: Rect, inner: Rect) -> bool {
    const SLACK: f64 = 1e-6;
    outer.x <= inner.x + SLACK
        && outer.y <= inner.y + SLACK
        && outer.x + outer.width + SLACK >= inner.x + inner.width
        && outer.y + outer.height + SLACK >= inner.y + inner.height
}

/// A vista com meia janela de folga de cada lado.
fn around(view: Rect) -> Rect {
    Rect {
        x: view.x - view.width / 2.,
        y: view.y - view.height / 2.,
        width: view.width * 2.,
        height: view.height * 2.,
    }
}

/// O que precisa de imagem nova para `view` em `scale` pixels por unidade.
pub(super) fn wanted(layers: &[Layer], view: Rect, scale: f64) -> Vec<Job> {
    let near = around(view);
    let jobs = layers.iter().enumerate().filter_map(|(index, layer)| {
        let near = overlap(layer.area, near)?;
        let seen = overlap(layer.area, view);
        let fresh = layer.picture.as_ref().is_some_and(|picture| {
            picture.scale == scale && seen.is_none_or(|seen| contains(picture.covers, seen))
        });
        let large = layer.area.width > view.width || layer.area.height > view.height;
        (!fresh).then(|| Job {
            index,
            area: layer.area,
            tree: layer.tree.clone(),
            region: if large { near } else { layer.area },
            scale,
        })
    });
    jobs.collect()
}

fn paint(job: &Job) -> Picture {
    let region = job.region;
    let zoom = job
        .scale
        .min(MAX_SIDE / region.width)
        .min(MAX_SIDE / region.height);
    let clip = Rect {
        x: region.x - job.area.x,
        y: region.y - job.area.y,
        ..region
    };
    let pixels = render(&job.tree, zoom, Some(clip));
    let covers = pixels.as_ref().map_or(region, |pixels| Rect {
        width: f64::from(pixels.width()) / zoom,
        height: f64::from(pixels.height()) / zoom,
        ..region
    });
    Picture {
        image: pixels.and_then(render_image),
        covers,
        scale: job.scale,
    }
}

/// Pinta os pedidos. Fora da thread da interface.
pub(super) fn run(jobs: Vec<Job>) -> Vec<(usize, Picture)> {
    jobs.iter().map(|job| (job.index, paint(job))).collect()
}

fn bytes(image: &RenderImage) -> usize {
    let size = image.size(0);
    size.width.0 as usize * size.height.0 as usize * 4
}

/// Põe as imagens novas, todas de uma vez, e devolve as que saíram: as trocadas
/// e, passando de [`KEPT_BYTES`], as que estão longe de `view`.
pub(super) fn put(
    layers: &mut [Layer],
    painted: Vec<(usize, Picture)>,
    view: Rect,
) -> Vec<Arc<RenderImage>> {
    let mut gone = Vec::new();
    for (index, picture) in painted {
        if let Some(layer) = layers.get_mut(index) {
            let old = layer.picture.replace(picture);
            gone.extend(old.and_then(|old| old.image));
        }
    }
    let mut total: usize = images(layers).map(|(image, _)| bytes(image)).sum();
    let near = around(view);
    for layer in layers {
        if total <= KEPT_BYTES {
            break;
        }
        if overlap(layer.area, near).is_none()
            && let Some(image) = layer.picture.take().and_then(|picture| picture.image)
        {
            total -= bytes(&image);
            gone.push(image);
        }
    }
    gone
}

/// As imagens prontas e a parte da cena de cada uma, na ordem de desenho.
pub(super) fn images(layers: &[Layer]) -> impl Iterator<Item = (&Arc<RenderImage>, Rect)> {
    layers.iter().filter_map(|layer| {
        let picture = layer.picture.as_ref()?;
        Some((picture.image.as_ref()?, picture.covers))
    })
}

/// A área de todas as camadas; sem nenhuma, um ponto na origem.
pub(super) fn bounds(layers: &[Layer]) -> Rect {
    let all = layers.iter().map(|layer| layer.area).reduce(|a, b| {
        let (x, y) = (a.x.min(b.x), a.y.min(b.y));
        Rect {
            x,
            y,
            width: (a.x + a.width).max(b.x + b.width) - x,
            height: (a.y + a.height).max(b.y + b.height) - y,
        }
    });
    all.unwrap_or(Rect {
        x: -0.5,
        y: -0.5,
        width: 1.,
        height: 1.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    fn layer(area: Rect) -> Layer {
        let svg = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>";
        Layer {
            area,
            tree: Arc::new(parse(svg).unwrap()),
            picture: None,
        }
    }

    #[test]
    fn only_what_is_near_the_view_is_painted() {
        let view = rect(0., 0., 100., 100.);
        let layers = [
            layer(rect(10., 10., 20., 20.)),
            layer(rect(130., 0., 20., 20.)),
            layer(rect(500., 0., 20., 20.)),
            layer(rect(-1000., 40., 3000., 10.)),
        ];
        let jobs = wanted(&layers, view, 1.);
        let found: Vec<usize> = jobs.iter().map(|job| job.index).collect();
        assert_eq!(found, [0, 1, 3]);
        // O maior que a janela, só na parte perto dela.
        assert_eq!(jobs[2].region, rect(-50., 40., 200., 10.));
    }

    #[test]
    fn a_painted_element_waits_until_the_zoom_or_the_part_in_view_changes() {
        let mut layers = [layer(rect(0., 0., 1000., 10.))];
        let view = rect(0., 0., 100., 100.);
        let painted = run(wanted(&layers, view, 1.));
        assert!(put(&mut layers, painted, view).is_empty());
        assert!(wanted(&layers, view, 1.).is_empty());
        assert_eq!(wanted(&layers, view, 2.).len(), 1);
        assert_eq!(wanted(&layers, rect(400., 0., 100., 100.), 1.).len(), 1);
    }

    #[test]
    fn images_out_of_view_are_dropped_past_the_budget() {
        let view = rect(0., 0., 4000., 4000.);
        let mut layers = [
            layer(rect(0., 0., 4000., 4000.)),
            layer(rect(100_000., 0., 4000., 4000.)),
            layer(rect(200_000., 0., 4000., 4000.)),
        ];
        let far = rect(200_000., 0., 4000., 4000.);
        for seen in [view, rect(100_000., 0., 4000., 4000.)] {
            let painted = run(wanted(&layers, seen, 1.));
            put(&mut layers, painted, seen);
        }
        assert_eq!(images(&layers).count(), 2);
        let painted = run(wanted(&layers, far, 1.));
        let gone = put(&mut layers, painted, far);
        assert!(!gone.is_empty());
        let kept: usize = images(&layers).map(|(image, _)| bytes(image)).sum();
        assert!(kept <= KEPT_BYTES, "{kept}");
    }
}
