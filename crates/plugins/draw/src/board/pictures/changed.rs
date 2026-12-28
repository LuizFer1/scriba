//! O que um gesto faz às imagens. Na thread da interface só a geometria muda, e
//! a imagem antiga vai junto, deslocada ou esticada; o que mudou de desenho é
//! refeito junto com a pintura, fora dela.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui_kit::RenderImage;
use serde_json::Value;

use super::{Job, Layer};
use crate::edit::Changes;
use crate::paint::{Load, Rect, Theme, area, parse, svg};
use crate::scene::{Element, Kind, Scene};

/// A opacidade do que vai ser apagado.
const FADED: f64 = 0.2;
/// O desenho de uma camada nova até a primeira pintura.
const EMPTY: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>";

/// `part`, que está em `from`, no mesmo lugar relativo de `to`.
pub(super) fn stretched(part: Rect, from: Rect, to: Rect) -> Rect {
    let (x, y) = (to.width / from.width, to.height / from.height);
    Rect {
        x: to.x + (part.x - from.x) * x,
        y: to.y + (part.y - from.y) * y,
        width: part.width * x,
        height: part.height * y,
    }
}

fn frame_of(element: &Element) -> Option<&str> {
    element.raw.get("frameId").and_then(Value::as_str)
}

/// Põe as camadas na ordem nova da cena, que é a da pintura.
fn reorder(layers: &mut [Layer], order: &[usize]) {
    let places = order.iter().enumerate();
    let places: HashMap<usize, usize> = places.map(|(now, &was)| (was, now)).collect();
    for layer in layers.iter_mut() {
        // Sem lugar novo, o elemento saiu da cena.
        layer.element = places.get(&layer.element).copied().unwrap_or(usize::MAX);
    }
    layers.sort_by_key(|layer| layer.element);
}

/// Tira as camadas do que saiu da cena e devolve as imagens delas, ou nada se
/// todas ficaram.
fn drop_gone(layers: &mut Vec<Layer>, scene: &Scene) -> Option<Vec<Arc<RenderImage>>> {
    let lives = |layer: &Layer| {
        let element = scene.elements.get(layer.element);
        element.is_some_and(|one| !one.is_deleted)
    };
    if layers.iter().all(lives) {
        return None;
    }
    let all = std::mem::take(layers).into_iter();
    let (kept, gone): (Vec<_>, Vec<_>) = all.partition(lives);
    *layers = kept;
    let pictures = gone.into_iter().filter_map(|layer| layer.picture);
    Some(pictures.filter_map(|picture| picture.image).collect())
}

/// Dá uma camada, ainda por desenhar, a cada elemento que não tinha.
fn add_new(layers: &mut Vec<Layer>, scene: &Scene, elements: &[usize]) {
    for &ix in elements {
        let place = layers.binary_search_by_key(&ix, |layer| layer.element);
        let element = scene.elements.get(ix).filter(|one| !one.is_deleted);
        if let Some(element) = element
            && let Err(place) = place
            && let Some(tree) = parse(EMPTY)
        {
            let layer = Layer {
                element: ix,
                area: area(&[element]),
                tree: Arc::new(tree),
                picture: None,
                version: 0,
                stale: true,
            };
            layers.insert(place, layer);
        }
    }
}

/// Leva a cada camada o que mudou no elemento dela. O que só andou leva a
/// imagem pronta; o resto fica por desenhar, como o que está numa moldura
/// mudada ou anda dentro de uma parada, por causa do recorte dela.
fn follow(layers: &mut [Layer], scene: &Scene, changes: &Changes) {
    let changed = changes.elements.iter();
    let changed = changed.filter_map(|&ix| scene.elements.get(ix));
    let frames: HashSet<&str> = changed
        .filter(|one| one.kind == Kind::Frame)
        .map(|one| one.id.as_str())
        .collect();
    for layer in layers {
        let Some(element) = scene.elements.get(layer.element) else {
            continue;
        };
        let frame = frame_of(element);
        let clipped = frame.is_some_and(|id| frames.contains(id));
        let own = changes.elements.binary_search(&layer.element).is_ok();
        if !own && !clipped {
            continue;
        }
        // A moldura que anda junto leva o recorte.
        let reshaped = changes.reshaped.binary_search(&layer.element).is_ok();
        let together = own && !reshaped && (frame.is_none() || clipped);
        let to = match changes.shift.filter(|_| together) {
            Some([x, y]) => Rect {
                x: layer.area.x + x,
                y: layer.area.y + y,
                ..layer.area
            },
            None => {
                layer.stale = true;
                area(&[element])
            }
        };
        if let Some(picture) = &mut layer.picture {
            picture.covers = stretched(picture.covers, layer.area, to);
        }
        layer.area = to;
        layer.version += 1;
    }
}

/// Leva às camadas o que um gesto mudou. Se os lugares delas mudaram, devolve
/// as imagens das que saíram, e a pintura em curso já não serve.
pub(in crate::board) fn change(
    layers: &mut Vec<Layer>,
    scene: &Scene,
    changes: &Changes,
) -> Option<Vec<Arc<RenderImage>>> {
    if let Some(order) = &changes.order {
        reorder(layers, order);
    }
    let gone = drop_gone(layers, scene);
    add_new(layers, scene, &changes.elements);
    follow(layers, scene, changes);
    gone.or_else(|| changes.order.as_ref().map(|_| Vec::new()))
}

/// Apaga um pouco, para a pintura, o que a borracha vai levar.
pub(in crate::board) fn fade(jobs: &mut [Job], doomed: &HashSet<&str>) {
    for element in jobs.iter_mut().filter_map(|job| job.redraw.as_mut()) {
        if doomed.contains(element.id.as_str()) {
            element.opacity *= FADED;
        }
    }
}

/// Junta aos pedidos das camadas por desenhar o elemento como está agora, e
/// devolve a parte da cena que o desenho deles consulta: o fundo, as molduras e
/// as imagens citadas. Copiar a cena inteira custaria demais a cada pintura.
pub(in crate::board) fn copy(scene: &Scene, layers: &[Layer], jobs: &mut [Job]) -> Scene {
    let mut around = Scene {
        app_state: scene.app_state.clone(),
        ..Scene::default()
    };
    let mut needed = false;
    let mut arrows = HashSet::new();
    for job in jobs {
        let stale = layers.get(job.index).filter(|layer| layer.stale);
        let Some(element) = stale.and_then(|layer| scene.elements.get(layer.element)) else {
            continue;
        };
        if let Some(id) = element.raw.get("fileId").and_then(Value::as_str) {
            if let Some(file) = scene.files.get(id) {
                around.files.insert(id.to_owned(), file.clone());
            }
            if let Some(listed) = scene.embedded.get(id) {
                around.embedded.insert(id.to_owned(), listed.clone());
            }
        }
        if element.kind == Kind::Arrow {
            arrows.insert(element.id.as_str());
        }
        job.redraw = Some(element.clone());
        needed = true;
    }
    if needed {
        // As molduras recortam; o texto de uma seta interrompe a linha dela.
        let consulted = scene.elements.iter().filter(|one| {
            let label = one.container_id().is_some_and(|id| arrows.contains(id));
            one.kind == Kind::Frame || label
        });
        around.elements = consulted.cloned().collect();
    }
    around
}

/// Desenha de novo o que um gesto mudou, antes de pintar. O que não puder ser
/// lido é pintado como era. Fora da thread da interface.
pub(in crate::board) fn redraw(jobs: &mut [Job], around: &Scene, theme: Theme, load: Load) {
    for job in jobs {
        if let Some(element) = job.redraw.take()
            && let Some(tree) = parse(&svg(around, &[&element], theme, load))
        {
            job.tree = Arc::new(tree);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::super::{images, paint_now, put, read, run, wanted};
    use super::*;

    const VIEW: Rect = Rect {
        x: -100.,
        y: -100.,
        width: 400.,
        height: 400.,
    };

    fn scene(elements: &str) -> Scene {
        Scene::read(&format!("{{\"elements\": [{elements}]}}")).unwrap()
    }

    fn painted(scene: &Scene, load: Load) -> Vec<Layer> {
        let mut layers = read(scene, Theme::Light, load);
        paint_now(&mut layers, VIEW, 1.);
        layers
    }

    fn pictures(layers: &[Layer]) -> Vec<(Arc<RenderImage>, Rect)> {
        let found = images(layers).map(|(image, covers)| (image.clone(), covers));
        found.collect()
    }

    /// A pintura que o quadro faz fora da thread da interface.
    fn repaint(layers: &mut [Layer], scene: &Scene, load: Load) {
        let mut jobs = wanted(layers, VIEW, 1.);
        let around = copy(scene, layers, &mut jobs);
        redraw(&mut jobs, &around, Theme::Light, load);
        put(layers, run(jobs), VIEW);
    }

    fn changes(elements: Vec<usize>, shift: Option<[f64; 2]>) -> Changes {
        Changes {
            elements,
            shift,
            ..Changes::default()
        }
    }

    const FRAMED: &str = r#"
        {"id": "f", "type": "frame", "width": 100, "height": 100},
        {"id": "a", "type": "rectangle", "width": 20, "height": 20, "frameId": "f"},
        {"id": "b", "type": "rectangle", "width": 20, "height": 20}
    "#;

    #[test]
    fn what_a_resized_frame_clips_is_drawn_again_and_keeps_its_picture_until_then() {
        let mut scene = scene(FRAMED);
        let mut layers = painted(&scene, &|_| None);
        let before = pictures(&layers);
        scene.elements[0].width = 200.;
        change(&mut layers, &scene, &changes(vec![0], None));
        let stretched = pictures(&layers);
        assert!(
            before
                .iter()
                .zip(&stretched)
                .all(|(a, b)| Arc::ptr_eq(&a.0, &b.0))
        );
        assert!(stretched[0].1.width > before[0].1.width);
        assert_eq!(wanted(&layers, VIEW, 1.).len(), 2);

        repaint(&mut layers, &scene, &|_| None);
        let after = pictures(&layers);
        assert!(!Arc::ptr_eq(&after[0].0, &before[0].0));
        assert!(!Arc::ptr_eq(&after[1].0, &before[1].0));
        assert!(Arc::ptr_eq(&after[2].0, &before[2].0));
        assert!(wanted(&layers, VIEW, 1.).is_empty());
    }

    #[test]
    fn what_only_moved_keeps_its_picture_also_inside_a_frame_that_moved() {
        let mut scene = scene(FRAMED);
        let mut layers = painted(&scene, &|_| None);
        let before = pictures(&layers);
        for element in &mut scene.elements[..2] {
            element.x += 5.;
        }
        change(&mut layers, &scene, &changes(vec![0, 1], Some([5., 0.])));
        for (ix, (image, covers)) in pictures(&layers).into_iter().enumerate() {
            assert!(Arc::ptr_eq(&image, &before[ix].0));
            let moved = if ix < 2 { 5. } else { 0. };
            assert_eq!(covers.x, before[ix].1.x + moved);
        }
        assert!(wanted(&layers, VIEW, 1.).is_empty());

        // Sozinho dentro da moldura, o recorte muda.
        change(&mut layers, &scene, &changes(vec![1], Some([1., 0.])));
        assert_eq!(wanted(&layers, VIEW, 1.).len(), 1);
    }

    #[test]
    fn an_arrow_that_follows_a_moved_shape_is_drawn_again() {
        let mut scene = scene(
            r#"{"id": "a", "type": "rectangle", "width": 20, "height": 20},
            {"id": "s", "type": "arrow", "x": 30, "width": 40, "points": [[0, 0], [40, 0]]}"#,
        );
        let mut layers = painted(&scene, &|_| None);
        let before = pictures(&layers);
        scene.elements[0].x += 5.;
        scene.elements[1].x += 5.;
        scene.elements[1].width = 35.;
        let moved = Changes {
            reshaped: vec![1],
            ..changes(vec![0, 1], Some([5., 0.]))
        };
        change(&mut layers, &scene, &moved);
        let after = pictures(&layers);
        assert!(Arc::ptr_eq(&after[0].0, &before[0].0));
        assert_eq!(after[0].1.x, before[0].1.x + 5.);
        let jobs = wanted(&layers, VIEW, 1.);
        assert_eq!(jobs.iter().map(|one| one.index).collect::<Vec<_>>(), [1]);
    }

    #[test]
    fn what_the_eraser_marked_is_drawn_faded_until_it_is_unmarked() {
        let scene = scene(r#"{"id": "a", "type": "rectangle", "width": 20, "height": 20}"#);
        let mut layers = painted(&scene, &|_| None);
        for (doomed, opacity) in [(HashSet::from(["a"]), 20.), (HashSet::new(), 100.)] {
            change(&mut layers, &scene, &changes(vec![0], None));
            let mut jobs = wanted(&layers, VIEW, 1.);
            copy(&scene, &layers, &mut jobs);
            fade(&mut jobs, &doomed);
            let asked = jobs[0].redraw.as_ref().unwrap();
            assert_eq!(asked.opacity, opacity);
        }
    }

    #[test]
    fn a_gesture_reads_no_file_and_the_painting_after_it_does() {
        let mut scene =
            scene(r#"{"id": "i", "type": "image", "width": 40, "height": 40, "fileId": "x"}"#);
        scene.embedded.insert("x".into(), "[[foto.svg]]".into());
        let reads = Cell::new(0);
        let load = |_: &str| {
            reads.set(reads.get() + 1);
            Some(b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1\" height=\"1\"/>".to_vec())
        };
        let mut layers = painted(&scene, &load);
        let first = pictures(&layers)[0].0.clone();
        assert_eq!(reads.get(), 1);

        // O que o gesto e o pedido da pintura fazem na thread da interface.
        scene.elements[0].width = 80.;
        change(&mut layers, &scene, &changes(vec![0], None));
        let mut jobs = wanted(&layers, VIEW, 1.);
        let around = copy(&scene, &layers, &mut jobs);
        assert_eq!(reads.get(), 1);
        assert!(Arc::ptr_eq(&first, &pictures(&layers)[0].0));

        redraw(&mut jobs, &around, Theme::Light, &load);
        put(&mut layers, run(jobs), VIEW);
        assert_eq!(reads.get(), 2);
        assert!(!Arc::ptr_eq(&first, &pictures(&layers)[0].0));
    }

    #[test]
    fn a_picture_that_arrives_after_another_change_goes_where_the_element_is_now() {
        let mut scene = scene(r#"{"id": "a", "type": "rectangle", "width": 20, "height": 20}"#);
        let mut layers = painted(&scene, &|_| None);
        scene.elements[0].width = 60.;
        change(&mut layers, &scene, &changes(vec![0], None));
        let mut jobs = wanted(&layers, VIEW, 1.);
        let around = copy(&scene, &layers, &mut jobs);
        redraw(&mut jobs, &around, Theme::Light, &|_| None);
        let late = run(jobs);

        scene.elements[0].x = 30.;
        change(&mut layers, &scene, &changes(vec![0], Some([30., 0.])));
        let old = pictures(&layers)[0].0.clone();
        put(&mut layers, late, VIEW);
        let (image, covers) = pictures(&layers).remove(0);
        assert!(!Arc::ptr_eq(&old, &image));
        assert!((covers.x - area(&[&scene.elements[0]]).x).abs() < 1e-9);
        // Ainda falta desenhar a última mudança.
        assert_eq!(wanted(&layers, VIEW, 1.).len(), 1);
    }
}
