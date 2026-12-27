//! Uma imagem por elemento: quem precisa de uma nova, a pintura e a memória.
//! Só o que está à vista, com meia janela de folga, tem imagem; um elemento
//! maior que a janela vira imagem só nessa parte, com menos folga quando o lado
//! ou a memória não dão. Sem janela.

use std::collections::HashSet;
use std::sync::Arc;

use gpui_kit::RenderImage;
use serde_json::Value;

use crate::edit::Changes;
use crate::files::render_image;
use crate::paint::{Load, MAX_SIDE, Rect, Theme, Tree, area, layers, parse, render, svg};
use crate::scene::{Kind, Scene};

/// O que as imagens fora da vista podem ocupar junto com as de dentro.
const KEPT_BYTES: usize = 128 * 1024 * 1024;
/// O que as imagens dos elementos grandes ocupam no máximo: além disto saem com
/// menos resolução, para cem traços sobrepostos não pedirem gigabytes.
const LARGE_BYTES: usize = 4 * KEPT_BYTES;

/// Um elemento da cena, pronto para pintar.
pub(super) struct Layer {
    /// O lugar do elemento na cena.
    element: usize,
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
    /// A parte da resolução pedida que a imagem tem, até 1.
    sharpness: f64,
}

/// Das cenas às camadas, na ordem de desenho. Fora da thread da interface.
pub(super) fn read(scene: &Scene, theme: Theme, load: Load) -> Vec<Layer> {
    let elements = scene.elements.iter().enumerate();
    let live = elements.filter(|(_, one)| !one.is_deleted);
    let drawn = live.zip(layers(scene, theme, load));
    let parsed = drawn.filter_map(|((element, _), (area, svg))| {
        Some(Layer {
            element,
            area,
            tree: Arc::new(parse(&svg)?),
            picture: None,
        })
    });
    parsed.collect()
}

/// Leva às camadas o que um gesto mudou e devolve as imagens que saíram. O que
/// só andou leva a imagem junto; o resto é desenhado de novo, como o que está
/// numa moldura mudada ou anda dentro de uma, por causa do recorte dela.
pub(super) fn change(
    layers: &mut [Layer],
    scene: &Scene,
    changes: &Changes,
    theme: Theme,
    load: Load,
) -> Vec<Arc<RenderImage>> {
    let changed = changes.elements.iter();
    let changed = changed.filter_map(|&ix| scene.elements.get(ix));
    let frames: HashSet<&str> = changed
        .filter(|one| one.kind == Kind::Frame)
        .map(|one| one.id.as_str())
        .collect();
    let mut gone = Vec::new();
    for layer in layers {
        let Some(element) = scene.elements.get(layer.element) else {
            continue;
        };
        let frame = element.raw.get("frameId").and_then(Value::as_str);
        let clipped = frame.is_some_and(|id| frames.contains(id));
        if !clipped && changes.elements.binary_search(&layer.element).is_err() {
            continue;
        }
        if let Some([x, y]) = changes.shift.filter(|_| frame.is_none()) {
            layer.area.x += x;
            layer.area.y += y;
            if let Some(picture) = &mut layer.picture {
                picture.covers.x += x;
                picture.covers.y += y;
            }
        } else if let Some(tree) = parse(&svg(scene, &[element], theme, load)) {
            gone.extend(layer.picture.take().and_then(|picture| picture.image));
            layer.tree = Arc::new(tree);
            layer.area = area(&[element]);
        }
    }
    gone
}

/// Pinta na hora o que um gesto deixou sem imagem, para não piscar, e devolve
/// as imagens que saíram.
pub(super) fn repaint(layers: &mut [Layer], view: Rect, scale: f64) -> Vec<Arc<RenderImage>> {
    let mut jobs = wanted(layers, view, scale);
    jobs.retain(|job| {
        let layer = layers.get(job.index);
        layer.is_some_and(|layer| layer.picture.is_none())
    });
    let painted = run(jobs);
    put(layers, painted, view)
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

/// `view` com `x` de folga em cada lado e `y` em cima e embaixo.
fn widened(view: Rect, x: f64, y: f64) -> Rect {
    Rect {
        x: view.x - x,
        y: view.y - y,
        width: view.width + 2. * x,
        height: view.height + 2. * y,
    }
}

/// A vista com meia janela de folga de cada lado.
fn around(view: Rect) -> Rect {
    widened(view, view.width / 2., view.height / 2.)
}

/// Maior que a vista, ou que a maior imagem em `scale`: ganha imagem só da parte
/// perto da vista.
fn large(area: Rect, view: Rect, scale: f64) -> bool {
    let side = MAX_SIDE / scale;
    area.width > view.width.min(side) || area.height > view.height.min(side)
}

/// Os bytes das imagens dos elementos grandes, cada uma da parte dele em
/// `window`.
fn large_bytes(layers: &[Layer], view: Rect, window: Rect, scale: f64) -> f64 {
    let large = layers.iter().filter(|layer| large(layer.area, view, scale));
    let parts = large.filter_map(|layer| overlap(layer.area, window));
    let side = |length: f64| (length * scale).min(MAX_SIDE);
    parts
        .map(|part| side(part.width) * side(part.height) * 4.)
        .sum()
}

/// A janela de que os elementos grandes ganham imagem, e a parte da resolução
/// que elas têm. A folga é de até meia vista, sem passar de [`MAX_SIDE`] pixels
/// nem cortar a vista; ela encolhe até caber em [`KEPT_BYTES`], e só então, além
/// de [`LARGE_BYTES`], a resolução.
fn budget(layers: &[Layer], view: Rect, scale: f64) -> (Rect, f64) {
    let slack = |share: f64, length: f64| {
        let room = (MAX_SIDE / scale - length) / 2.;
        (share * length / 2.).min(room).max(0.)
    };
    let shares = [1., 0.5, 0.25].into_iter();
    let mut windows =
        shares.map(|share| widened(view, slack(share, view.width), slack(share, view.height)));
    let fits = |window: &Rect| large_bytes(layers, view, *window, scale) <= KEPT_BYTES as f64;
    let window = windows.find(fits).unwrap_or(view);
    let over = large_bytes(layers, view, window, scale) / LARGE_BYTES as f64;
    (window, over.max(1.).sqrt().recip())
}

/// O que precisa de imagem nova para `view` em `scale` pixels por unidade.
pub(super) fn wanted(layers: &[Layer], view: Rect, scale: f64) -> Vec<Job> {
    let near = around(view);
    let (window, reduced) = budget(layers, view, scale);
    let jobs = layers.iter().enumerate().filter_map(|(index, layer)| {
        let (region, sharpness) = if large(layer.area, view, scale) {
            (overlap(layer.area, window)?, reduced)
        } else {
            overlap(layer.area, near)?;
            (layer.area, 1.)
        };
        let seen = overlap(layer.area, view);
        let fresh = layer.picture.as_ref().is_some_and(|picture| {
            picture.scale == scale && seen.is_none_or(|seen| contains(picture.covers, seen))
        });
        (!fresh).then(|| Job {
            index,
            area: layer.area,
            tree: layer.tree.clone(),
            region,
            scale,
            sharpness,
        })
    });
    jobs.collect()
}

fn paint(job: &Job) -> Picture {
    let region = job.region;
    // Só uma vista maior que `MAX_SIDE` pixels ainda pede menos zoom aqui.
    let zoom = job
        .scale
        .min(MAX_SIDE / region.width)
        .min(MAX_SIDE / region.height)
        * job.sharpness;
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

/// Pinta na hora o que falta para `view`. Fora da thread da interface.
pub(super) fn paint_now(layers: &mut [Layer], view: Rect, scale: f64) {
    let painted = run(wanted(layers, view, scale));
    put(layers, painted, view);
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
            element: 0,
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
    fn a_large_element_keeps_the_asked_scale_on_a_wide_view() {
        let view = rect(1000., 0., 3500., 2000.);
        let mut layers = [layer(rect(0., 100., 30_000., 10.))];
        let painted = run(wanted(&layers, view, 1.));
        put(&mut layers, painted, view);
        let (image, covers) = images(&layers).next().unwrap();
        let sharpness = f64::from(image.size(0).width.0) / covers.width;
        assert!((sharpness - 1.).abs() < 1e-3, "{sharpness}");
        assert!(
            contains(covers, rect(1000., 100., 3500., 10.)),
            "{covers:?}"
        );
        assert!(wanted(&layers, view, 1.).is_empty());
    }

    /// Só os pedidos: pintar tudo isto gastaria gigabytes.
    #[test]
    fn many_large_elements_get_less_slack_and_then_less_resolution() {
        let view = rect(0., 0., 1000., 1000.);
        let bytes = |jobs: &[Job]| -> f64 {
            let side = |job: &Job, length: f64| length * job.scale * job.sharpness;
            let one = |job| side(job, job.region.width) * side(job, job.region.height) * 4.;
            jobs.iter().map(one).sum()
        };
        let stack = |count| -> Vec<Layer> {
            let one = || layer(rect(-5000., -5000., 11_000., 11_000.));
            std::iter::repeat_with(one).take(count).collect()
        };
        let few = wanted(&stack(10), view, 1.);
        assert_eq!(few[0].region, rect(-250., -250., 1500., 1500.));
        assert_eq!(few[0].sharpness, 1.);
        assert!(bytes(&few) <= KEPT_BYTES as f64);

        let many = wanted(&stack(300), view, 1.);
        assert_eq!(many[0].region, view);
        assert!(many[0].sharpness < 1.);
        assert!(bytes(&many) <= LARGE_BYTES as f64 * 1.001);
    }

    #[test]
    fn what_a_resized_frame_clips_is_drawn_again_and_what_moved_keeps_its_picture() {
        let text = r#"{"elements": [
            {"id": "f", "type": "frame", "width": 100, "height": 100},
            {"id": "a", "type": "rectangle", "width": 20, "height": 20, "frameId": "f"},
            {"id": "b", "type": "rectangle", "width": 20, "height": 20}
        ]}"#;
        let scene = Scene::read(text).unwrap();
        let view = rect(-100., -100., 400., 400.);
        let mut layers = read(&scene, Theme::Light, &|_| None);
        paint_now(&mut layers, view, 1.);
        let changes = |elements, shift| Changes {
            elements,
            shift,
            done: false,
        };
        let resized = changes(vec![0], None);
        let gone = change(&mut layers, &scene, &resized, Theme::Light, &|_| None);
        assert_eq!(gone.len(), 2);
        assert!(repaint(&mut layers, view, 1.).is_empty());
        assert_eq!(images(&layers).count(), 3);

        let before = images(&layers).last().unwrap().1;
        let moved = changes(vec![2], Some([5., 0.]));
        assert!(change(&mut layers, &scene, &moved, Theme::Light, &|_| None).is_empty());
        assert_eq!(images(&layers).last().unwrap().1.x, before.x + 5.);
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
