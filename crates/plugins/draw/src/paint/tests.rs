//! As imagens de `tests/files/paint` são o que o desenhista pinta. Depois de uma
//! mudança de propósito, `SCRIBA_BLESS=1` as grava de novo; confira cada uma.

use std::path::PathBuf;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use resvg::tiny_skia::{Color, IntSize, Pixmap, PixmapPaint, Transform};
use serde_json::{Value, json};

use super::colors::color;
use super::*;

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

/// Quatro quadrados de cor, para o recorte e o espelho aparecerem.
fn four_colors() -> Vec<u8> {
    let colors: [[u8; 4]; 4] = [
        [224, 49, 49, 255],
        [47, 158, 68, 255],
        [25, 113, 194, 255],
        [240, 140, 0, 255],
    ];
    let data = (0..40 * 40)
        .flat_map(|i| colors[usize::from(i / 40 >= 20) * 2 + usize::from(i % 40 >= 20)])
        .collect();
    let size = IntSize::from_wh(40, 40).unwrap();
    Pixmap::from_vec(data, size).unwrap().encode_png().unwrap()
}

fn data_url(mime: &str, data: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(data))
}

fn picture(at: [f64; 4], file: &str, extra: Value) -> Value {
    let mut element = element("image", at, extra);
    element["fileId"] = file.into();
    element
}

#[test]
fn images_from_the_file_and_from_the_vault() {
    let png = four_colors();
    let crop = json!({ "x": 0, "y": 0, "width": 20, "height": 20,
        "naturalWidth": 40, "naturalHeight": 40 });
    let mut sheet = scene(json!([
        picture([0., 0., 80., 80.], "a", json!({})),
        picture([100., 0., 80., 80.], "a", json!({ "crop": crop })),
        picture([200., 0., 80., 80.], "a", json!({ "scale": [-1, 1] })),
        picture(
            [300., 0., 80., 80.],
            "a",
            json!({ "roundness": { "type": 3 } })
        ),
        picture([0., 100., 80., 80.], "vault", json!({})),
        picture([100., 100., 80., 80.], "gone", json!({})),
        picture([200., 100., 80., 80.], "web", json!({})),
    ]));
    let file = json!({ "dataURL": data_url("image/png", &png) });
    sheet.files.insert("a".into(), file);
    for (id, listed) in [
        ("vault", "[[anexos/cores.png|80]]"),
        ("web", "[[https://example.com/a.png]]"),
    ] {
        sheet.embedded.insert(id.into(), listed.into());
    }
    let asked = std::cell::RefCell::new(Vec::new());
    let load = |name: &str| {
        asked.borrow_mut().push(name.to_owned());
        (name == "anexos/cores.png").then(|| png.clone())
    };
    let drawn = svg(&sheet, &all(&sheet), Theme::Light, &load);
    assert_eq!(*asked.borrow(), ["anexos/cores.png"]);
    assert_picture("images", &drawn, Theme::Light);
}

/// O SVG e tudo o que vai dentro dele em `data:`, já decodificado.
fn unpacked(svg: &str) -> String {
    let mut out = svg.to_owned();
    for data in svg.split(";base64,").skip(1) {
        // O `usvg` escreve um espaço depois da vírgula.
        let data = data.split('"').next().unwrap().trim();
        let inner = String::from_utf8_lossy(&STANDARD.decode(data).unwrap()).into_owned();
        out.push_str(&unpacked(&inner));
    }
    out
}

#[test]
fn a_hostile_svg_image_leaves_only_its_drawing() {
    let inner = "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(2)</script></svg>";
    let hostile = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10' onload='alert(1)'>\
         <script>alert(1)</script>\
         <foreignObject><iframe src='https://evil.example'/></foreignObject>\
         <image href='https://evil.example/a.png' width='5' height='5'/>\
         <image href='/etc/passwd' width='5' height='5'/>\
         <image href='{}' width='5' height='5'/>\
         <a href='javascript:alert(3)'><rect width='10' height='10' fill='#ff0000' \
         onclick='alert(4)'/></a></svg>",
        data_url("image/svg+xml", inner.as_bytes())
    );
    let mut sheet = scene(json!([picture([0., 0., 40., 40.], "bad", json!({}))]));
    let file = json!({ "dataURL": data_url("image/svg+xml", hostile.as_bytes()) });
    sheet.files.insert("bad".into(), file);
    let elements = all(&sheet);
    let drawn = svg(&sheet, &elements, Theme::Light, NO_FILES);
    let exported = outline_svg(&sheet, &elements, Theme::Light, NO_FILES).unwrap();
    for result in [&drawn, &exported] {
        let whole = unpacked(result);
        for bad in [
            "<script",
            "alert",
            "onload",
            "onclick",
            "javascript",
            "foreignObject",
            "iframe",
            "evil.example",
            "passwd",
        ] {
            assert!(!whole.contains(bad), "{bad} em {whole}");
        }
    }
    // O desenho em si continua lá.
    let pixels = raster(&drawn, 1., None).unwrap();
    let center = pixels
        .pixel(pixels.width() / 2, pixels.height() / 2)
        .unwrap();
    assert_eq!(
        (center.red(), center.green(), center.alpha()),
        (255, 0, 255)
    );
}

#[test]
fn a_huge_image_is_not_opened() {
    // Só o cabeçalho de um PNG de 100 000 × 100 000.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    png.extend(100_000u32.to_be_bytes());
    png.extend(100_000u32.to_be_bytes());
    png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
    let mut sheet = scene(json!([picture([0., 0., 40., 40.], "big", json!({}))]));
    let file = json!({ "dataURL": data_url("image/png", &png) });
    sheet.files.insert("big".into(), file);
    assert!(raster(&drawing(&sheet, Theme::Light), 1., None).is_some());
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
        ("#e0313180", "#e0313180", "#ff808080"),
    ] {
        assert_eq!(color(css, Theme::Light).as_deref(), Some(light));
        let filtered = color(css, Theme::Dark).unwrap();
        assert_eq!(filtered.len(), dark.len(), "{css}: {filtered}");
        if css != "#e0313180" {
            assert_eq!(filtered, dark, "{css}");
        }
    }
    for nothing in ["transparent", "#00000000", "url(#x)", "\"/><script>", ""] {
        assert_eq!(color(nothing, Theme::Light), None, "{nothing}");
    }
}

#[test]
fn text_from_the_file_never_becomes_markup() {
    let attack = "\"/><script>alert(1)</script>\u{0}\u{b}";
    let sheet = scene(json!([
        element(
            "text",
            [0., 0., 90., 25.],
            json!({ "text": attack, "strokeColor": "#000000" })
        ),
        element(
            attack,
            [0., 40., 90., 25.],
            json!({ "strokeColor": attack })
        ),
        element("frame", [0., 80., 90., 25.], json!({ "name": attack })),
        element(
            "ellipse",
            [0., 120., 90., 25.],
            json!({ "strokeColor": attack, "backgroundColor": attack, "fillStyle": attack })
        ),
    ]));
    let drawn = drawing(&sheet, Theme::Light);
    assert!(!drawn.contains("<script"), "{drawn}");
    assert!(raster(&drawn, 1., None).is_some(), "{drawn}");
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
    let exported = outline_svg(&sheet, &elements, Theme::Light, NO_FILES).unwrap();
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

/// Números sorteados sempre iguais.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        (self.0 >> 33) % sides
    }

    fn pick(&mut self, values: &[Value]) -> Value {
        values[self.roll(values.len() as u64) as usize].clone()
    }
}

#[test]
fn absurd_values_do_not_bring_the_program_down() {
    let numbers = [
        json!(0),
        json!(-50),
        json!(0.001),
        json!(40),
        json!(1e300),
        json!("x"),
        json!(null),
    ];
    let kinds = [
        "rectangle",
        "diamond",
        "ellipse",
        "line",
        "arrow",
        "freedraw",
        "text",
        "image",
        "frame",
        "?",
    ]
    .map(Value::from);
    let points = [
        json!([]),
        json!([[0, 0]]),
        json!([[0, 0], [0, 0], [0, 0]]),
        json!([[0, 0], [30, 5]]),
        json!([[1e300, -1e300], ["a"], [1], [0, 0], [2, 2]]),
        json!("points"),
    ];
    let heads = [
        json!(null),
        json!("arrow"),
        json!("diamond"),
        json!("circle"),
        json!(3),
    ];
    let mut dice = Dice(11);
    for _ in 0..300 {
        let kind = dice.pick(&kinds);
        let mut extra = json!({ "backgroundColor": "#ff0000", "text": "a\nb" });
        for key in [
            "x",
            "y",
            "width",
            "height",
            "angle",
            "strokeWidth",
            "roughness",
            "opacity",
            "seed",
            "fontSize",
            "lineHeight",
        ] {
            extra[key] = dice.pick(&numbers);
        }
        extra["points"] = dice.pick(&points);
        extra["pressures"] = dice.pick(&points);
        extra["startArrowhead"] = dice.pick(&heads);
        extra["endArrowhead"] = dice.pick(&heads);
        extra["fillStyle"] = dice.pick(&["solid", "hachure"].map(Value::from));
        extra["roundness"] = dice.pick(&[json!(null), json!({ "type": 3, "value": 1e300 })]);
        extra["elbowed"] = dice.pick(&[json!(true), json!(false)]);
        extra["simulatePressure"] = dice.pick(&[json!(true), json!(false)]);
        extra["arc"] = dice.pick(&[json!(null), json!({ "start": -1e300, "sweep": 0 })]);
        let element = element(kind.as_str().unwrap(), [0., 0., 0., 0.], extra);
        let sheet = scene(json!([element.clone()]));
        let drawn = drawing(&sheet, Theme::Dark);
        assert!(raster(&drawn, 0.001, None).is_some(), "{element}");
    }
    assert!(raster(&drawing(&scene(json!([])), Theme::Light), 1., None).is_some());
}
