//! As imagens do desenho e o que um arquivo de fora não pode fazer.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use resvg::tiny_skia::IntSize;

use super::*;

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
    // Na exportação, o prefixo separa os recortes de um desenho dos de outro.
    let exported = outline_svg(&sheet, &all(&sheet), Theme::Light, &load, "one-").unwrap();
    let ids = exported.matches(" id=\"").count();
    assert!(ids > 0, "{exported}");
    assert_eq!(exported.matches(" id=\"one-").count(), ids, "{exported}");
    assert_eq!(
        exported.matches("url(#").count(),
        exported.matches("url(#one-").count()
    );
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
    let exported = outline_svg(&sheet, &elements, Theme::Light, NO_FILES, "").unwrap();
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

/// Um SVG de 5 × 5 com um retângulo `#12ab34`, em gzip (`.svgz`).
const SVGZ: &str = "H4sIAAAAAAACA22MSQ6AIAwAv0LqneJ2McBfXJCS4BJtrM9X794mmcnY84rqXvJ6OiDmvUMUES213o6IlTEG3wKUpInJQQuKQorEH3p7hJF/lZpTzg6KsuqHugH09tv4ByxQo2VuAAAA";

#[test]
fn a_compressed_svg_inside_an_image_is_not_unpacked() {
    // O `usvg` descompacta sem teto: poucos bytes pediriam gigabytes.
    for mime in ["image/svg+xml", "text/plain"] {
        let outer = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'>\
             <image href='data:{mime};base64,{SVGZ}' width='5' height='5'/>\
             <rect width='10' height='10' fill='#ff0000'/></svg>"
        );
        let mut sheet = scene(json!([picture([0., 0., 40., 40.], "zip", json!({}))]));
        let file = json!({ "dataURL": data_url("image/svg+xml", outer.as_bytes()) });
        sheet.files.insert("zip".into(), file);
        let elements = all(&sheet);
        let drawn = svg(&sheet, &elements, Theme::Light, NO_FILES);
        let exported = outline_svg(&sheet, &elements, Theme::Light, NO_FILES, "").unwrap();
        for result in [&drawn, &exported] {
            let whole = unpacked(result);
            assert!(whole.contains("#ff0000"), "{mime}: {whole}");
            assert!(!whole.contains("#12ab34"), "{mime}: {whole}");
        }
    }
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

#[test]
fn without_room_for_more_images_the_rest_is_still_drawn() {
    let mut sheet = scene(json!([
        picture([0., 0., 80., 80.], "a", json!({})),
        element("rectangle", [100., 0., 80., 80.], json!({})),
    ]));
    let file = json!({ "dataURL": data_url("image/png", &four_colors()) });
    sheet.files.insert("a".into(), file);
    let shapes = |context: &Context| {
        let drawn = document(context, &all(&sheet));
        (drawn.matches("<image").count(), drawn.contains("<path"))
    };
    let context = Context::new(&sheet, Theme::Light, NO_FILES);
    assert_eq!(shapes(&context), (1, true));
    context.for_images.take(MAX_OWN_BYTES);
    assert_eq!(shapes(&context), (0, true));
    context.for_strokes.take(MAX_OWN_BYTES);
    assert_eq!(shapes(&context), (0, false));
}
