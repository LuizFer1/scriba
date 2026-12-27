//! As imagens de `tests/files/paint` são o que o desenhista pinta. Depois de uma
//! mudança de propósito, `SCRIBA_BLESS=1` as grava de novo; confira cada uma.

use std::path::PathBuf;

use resvg::tiny_skia::{Color, Pixmap, PixmapPaint, Transform};
use serde_json::{Value, json};

use super::colors::color;
use super::*;

mod hostile;

const NO_FILES: Load = &|_| None;

fn scene(elements: Value) -> Scene {
    let file = json!({ "type": "excalidraw", "elements": elements });
    Scene::read(&file.to_string()).unwrap()
}

/// Um elemento na posição dada, com o que `extra` juntar ou trocar.
fn element(kind: &str, [x, y, width, height]: [f64; 4], extra: Value) -> Value {
    let mut element = json!({
        "id": format!("{kind}-{x}-{y}"), "type": kind,
        "x": x, "y": y, "width": width, "height": height,
        "seed": 1000 + x as i64 + y as i64,
    });
    for (key, value) in extra.as_object().into_iter().flatten() {
        element[key] = value.clone();
    }
    element
}

fn all(scene: &Scene) -> Vec<&Element> {
    scene.elements.iter().collect()
}

fn drawing(scene: &Scene, theme: Theme) -> String {
    svg(scene, &all(scene), theme, NO_FILES)
}

/// O desenho no fundo do tema, como o quadro mostra.
fn painted(drawing: &str, theme: Theme) -> Pixels {
    let pixels = raster(drawing, 1., None).unwrap();
    let mut page = Pixmap::new(pixels.width(), pixels.height()).unwrap();
    let shade = if theme == Theme::Dark { 0x12 } else { 0xff };
    page.fill(Color::from_rgba8(shade, shade, shade, 0xff));
    let paint = PixmapPaint::default();
    page.draw_pixmap(0, 0, pixels.as_ref(), &paint, Transform::identity(), None);
    page
}

fn assert_picture(name: &str, drawing: &str, theme: Theme) {
    let painted = painted(drawing, theme);
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/files/paint/{name}.png"));
    if std::env::var_os("SCRIBA_BLESS").is_some() {
        painted.save_png(&path).unwrap();
    }
    let kept = Pixmap::load_png(&path).unwrap();
    assert_eq!(
        (painted.width(), painted.height()),
        (kept.width(), kept.height()),
        "{name}"
    );
    // A tolerância cobre o alisamento das bordas entre sistemas.
    let (ours, theirs) = (
        painted.data().as_chunks::<4>().0,
        kept.data().as_chunks::<4>().0,
    );
    let different = ours
        .iter()
        .zip(theirs)
        .filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 40))
        .count();
    let limit = painted.data().len() / 4 / 500;
    assert!(different <= limit, "{name}: {different} pontos diferentes");
}

fn shapes_sheet() -> Scene {
    let red = "#e03131";
    let fill = |style: &str, color: &str| json!({ "fillStyle": style, "backgroundColor": color });
    let mut rounded = fill("solid", "#b2f2bb");
    rounded["roundness"] = json!({ "type": 3 });
    let mut round_diamond = fill("solid", "#ffec99");
    round_diamond["roundness"] = json!({ "type": 2 });
    let mut wedge = fill("solid", "#ffc9c9");
    wedge["arc"] = json!({ "start": 0.3, "sweep": 4.2 });
    let mut hatched_wedge = fill("hachure", "#a5d8ff");
    hatched_wedge["arc"] = json!({ "start": -1.0, "sweep": 2.0 });
    scene(json!([
        element("rectangle", [0., 0., 130., 80.], fill("hachure", "#a5d8ff")),
        element("rectangle", [150., 0., 130., 80.], rounded),
        element(
            "diamond",
            [300., 0., 130., 80.],
            fill("cross-hatch", "#ffc9c9")
        ),
        element("diamond", [450., 0., 130., 80.], round_diamond),
        element("ellipse", [0., 110., 130., 80.], fill("hachure", "#b2f2bb")),
        element("ellipse", [150., 110., 130., 80.], wedge),
        element("ellipse", [300., 110., 130., 80.], hatched_wedge),
        element(
            "rectangle",
            [450., 110., 130., 80.],
            json!({ "strokeStyle": "dashed", "strokeColor": red })
        ),
        element(
            "ellipse",
            [0., 220., 130., 80.],
            json!({ "strokeStyle": "dotted", "strokeWidth": 4 })
        ),
        element(
            "rectangle",
            [160., 220., 110., 70.],
            json!({ "angle": 0.4, "opacity": 40, "backgroundColor": red,
                    "fillStyle": "solid", "roughness": 2 })
        ),
        element("sticker", [300., 220., 130., 80.], json!({})),
        element(
            "frame",
            [450., 230., 130., 80.],
            json!({ "id": "f", "name": "Moldura" })
        ),
        element(
            "ellipse",
            [520., 260., 120., 90.],
            json!({ "frameId": "f", "backgroundColor": red, "fillStyle": "solid" })
        ),
        element(
            "rectangle",
            [0., 0., 600., 300.],
            json!({ "isDeleted": true,
            "backgroundColor": "#000000" })
        ),
    ]))
}

#[test]
fn shapes_in_both_themes() {
    let sheet = shapes_sheet();
    assert_picture("shapes-light", &drawing(&sheet, Theme::Light), Theme::Light);
    assert_picture("shapes-dark", &drawing(&sheet, Theme::Dark), Theme::Dark);
}

#[test]
fn lines_and_every_arrowhead() {
    let heads = [
        "arrow",
        "bar",
        "circle",
        "circle_outline",
        "triangle",
        "triangle_outline",
        "diamond",
        "diamond_outline",
        "cardinality_one",
        "cardinality_many",
        "cardinality_one_or_many",
        "cardinality_exactly_one",
        "cardinality_zero_or_one",
        "cardinality_zero_or_many",
    ];
    let mut elements: Vec<Value> = heads
        .iter()
        .enumerate()
        .map(|(ix, head)| {
            let at = [(ix % 7) as f64 * 100., (ix / 7) as f64 * 50., 70., 20.];
            let extra = json!({ "points": [[0, 0], [70, 20]],
                "startArrowhead": head, "endArrowhead": head });
            element("arrow", at, extra)
        })
        .collect();
    let zigzag = json!([[0, 60], [50, 0], [100, 60], [150, 0]]);
    elements.extend([
        element("line", [0., 110., 150., 60.], json!({ "points": zigzag })),
        element(
            "line",
            [180., 110., 150., 60.],
            json!({ "points": zigzag, "roundness": { "type": 2 } }),
        ),
        element(
            "line",
            [360., 110., 100., 60.],
            json!({
            "points": [[0, 0], [100, 0], [50, 60], [0, 0]],
            "backgroundColor": "#b2f2bb", "fillStyle": "solid" }),
        ),
        element(
            "arrow",
            [490., 110., 120., 60.],
            json!({ "elbowed": true,
            "points": [[0, 0], [60, 0], [60, 60], [120, 60]] }),
        ),
        element(
            "arrow",
            [0., 200., 150., 40.],
            json!({ "strokeStyle": "dashed",
            "roundness": { "type": 2 }, "points": [[0, 40], [75, 0], [150, 40]] }),
        ),
        element(
            "arrow",
            [180., 200., 150., 40.],
            json!({ "strokeStyle": "dotted",
            "endArrowhead": null, "startArrowhead": "arrow",
            "points": [[0, 20], [150, 20]] }),
        ),
    ]);
    let sheet = scene(Value::Array(elements));
    assert_picture("lines", &drawing(&sheet, Theme::Light), Theme::Light);
}

#[test]
fn freehand_strokes() {
    let wave: Vec<[f64; 2]> = (0..40)
        .map(|i| [f64::from(i) * 4., (f64::from(i) / 5.).sin() * 25. + 25.])
        .collect();
    let pressures: Vec<f64> = (0..40).map(|i| f64::from(i) / 40.).collect();
    let turn = std::f64::consts::TAU / 24.;
    let ring: Vec<[f64; 2]> = (0..=24)
        .map(|i| {
            let angle = f64::from(i) * turn;
            [40. + 40. * angle.cos(), 30. + 30. * angle.sin()]
        })
        .collect();
    let sheet = scene(json!([
        element("freedraw", [0., 0., 156., 50.], json!({ "points": wave })),
        element(
            "freedraw",
            [180., 0., 156., 50.],
            json!({ "points": wave,
            "pressures": pressures, "simulatePressure": false, "strokeWidth": 4 })
        ),
        element(
            "freedraw",
            [0., 80., 156., 50.],
            json!({ "points": wave,
            "strokeOptions": { "variability": "constant" }, "strokeWidth": 4 })
        ),
        element(
            "freedraw",
            [180., 80., 80., 60.],
            json!({ "points": ring,
            "backgroundColor": "#ffec99", "fillStyle": "solid" })
        ),
        element(
            "freedraw",
            [300., 100., 0., 0.],
            json!({ "points": [[0, 0]],
            "strokeWidth": 4 })
        ),
    ]));
    assert_picture("freehand", &drawing(&sheet, Theme::Light), Theme::Light);
}

#[test]
fn recorded_pressures_count_without_the_flag() {
    let stroke = |extra: Value| {
        let mut stroke = element("freedraw", [0., 0., 90., 20.], extra);
        stroke["points"] = json!([[0, 0], [30, 10], [60, 0], [90, 20]]);
        drawing(&scene(json!([stroke])), Theme::Light)
    };
    let pressures = json!([0.1, 0.4, 0.7, 1.0]);
    let recorded = stroke(json!({ "pressures": pressures, "simulatePressure": false }));
    assert_eq!(stroke(json!({ "pressures": pressures })), recorded);
    assert_ne!(stroke(json!({})), recorded);
}

#[test]
fn an_elbow_arrow_skips_a_jog_too_short_to_see() {
    let arrow = |points: Value| {
        let extra = json!({ "elbowed": true, "endArrowhead": null, "points": points });
        let arrow = element("arrow", [0., 0., 120., 0.5], extra);
        drawing(&scene(json!([arrow])), Theme::Light)
    };
    assert_eq!(
        arrow(json!([[0, 0], [60, 0], [60, 0.5], [120, 0.5]])),
        arrow(json!([[0, 0], [120, 0.5]]))
    );
}

#[test]
fn text_with_both_fonts() {
    let text = |at, words: &str, extra: Value| {
        let mut element = element("text", at, extra);
        element["text"] = words.into();
        element
    };
    let sheet = scene(json!([
        text(
            [0., 0., 260., 50.],
            "Revisão do texto\nação e decisão",
            json!({ "fontSize": 20 })
        ),
        text(
            [0., 60., 260., 50.],
            "  no centro\nÀÉÍÓÚ çãõ",
            json!({ "textAlign": "center" })
        ),
        text(
            [0., 120., 260., 25.],
            "<à direita & \"citado\">",
            json!({ "textAlign": "right", "strokeColor": "#1971c2" })
        ),
        text(
            [0., 160., 260., 40.],
            "Virgil, a antiga",
            json!({ "fontFamily": 1, "fontSize": 28 })
        ),
        text([300., 80., 100., 25.], "girado", json!({ "angle": 1.2 })),
    ]));
    assert_picture("text", &drawing(&sheet, Theme::Light), Theme::Light);
}

#[test]
fn the_same_seed_draws_the_same_line() {
    let square = |seed: i64| {
        let extra = json!({ "seed": seed, "backgroundColor": "#ffc9c9", "fillStyle": "hachure" });
        drawing(
            &scene(json!([element("rectangle", [0., 0., 90., 60.], extra)])),
            Theme::Light,
        )
    };
    assert_eq!(square(7), square(7));
    assert_ne!(square(7), square(8));
}

#[test]
fn the_dark_theme_filters_the_colors() {
    for (css, light, dark) in [
        ("#ffffff", "#ffffff", "#121212"),
        ("#1e1e1e", "#1e1e1e", "#d3d3d3"),
        ("red", "#ff0000", "#ff9090"),
        ("#e0313180", "#e0313180", "#ff838380"),
    ] {
        assert_eq!(color(css, Theme::Light).as_deref(), Some(light));
        assert_eq!(color(css, Theme::Dark).as_deref(), Some(dark), "{css}");
    }
    for nothing in ["transparent", "#00000000", "url(#x)", "\"/><script>", ""] {
        assert_eq!(color(nothing, Theme::Light), None, "{nothing}");
    }
}

#[test]
fn every_family_shows_its_text() {
    // Também onde o sistema não tem a fonte pedida.
    for family in 1..=10 {
        let words = json!({ "text": "ação", "fontFamily": family });
        let sheet = scene(json!([element("text", [0., 0., 90., 25.], words)]));
        let pixels = raster(&drawing(&sheet, Theme::Light), 1., None).unwrap();
        let shown = pixels.pixels().iter().any(|pixel| pixel.alpha() > 0);
        assert!(shown, "família {family}");
    }
}

#[test]
fn the_exported_svg_needs_no_font() {
    let sheet = scene(json!([element(
        "text",
        [0., 0., 90., 25.],
        json!({ "text": "ação" })
    )]));
    let elements = all(&sheet);
    let exported = outline_svg(&sheet, &elements, Theme::Light, NO_FILES, "").unwrap();
    assert!(!exported.contains("<text"), "{exported}");
    assert!(exported.contains("<path"), "{exported}");
}

#[test]
fn raster_cuts_the_visible_part_and_caps_the_size() {
    let square = json!({ "backgroundColor": "#000000", "fillStyle": "solid", "roughness": 0 });
    let sheet = scene(json!([element("rectangle", [0., 0., 200., 100.], square)]));
    let drawn = drawing(&sheet, Theme::Light);
    let size = area(&all(&sheet));
    let whole = raster(&drawn, 2., None).unwrap();
    assert_eq!(whole.width(), (size.width * 2.).ceil() as u32);
    // O meio do quadrado, que começa na folga.
    let clip = Rect {
        x: -size.x + 50.,
        y: -size.y + 25.,
        width: 20.,
        height: 10.,
    };
    let part = raster(&drawn, 3., Some(clip)).unwrap();
    assert_eq!((part.width(), part.height()), (60, 30));
    assert!(part.pixels().iter().all(|pixel| pixel.alpha() == 255));
    let large = raster(&drawn, 1000., None).unwrap();
    assert_eq!(large.width(), 4096);
    assert!(large.height() <= 4096);
    assert!(raster(&drawn, 0., None).is_none());
    assert!(raster("isto não é SVG", 1., None).is_none());
}
