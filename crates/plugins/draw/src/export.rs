//! O desenho como arquivo: PNG, SVG ou `.excalidraw`. Sem janela e sem GPUI.

use std::collections::HashSet;

use serde_json::{Value, json};

use crate::paint::{Load, Theme, color, data_url, image_targets, outline_svg, parse, render_whole};
use crate::scene::{Element, Scene};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Format {
    Png,
    Svg,
    Excalidraw,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Svg => "svg",
            Self::Excalidraw => "excalidraw",
        }
    }
}

/// As escolhas do diálogo. No `.excalidraw` só vale `only`.
#[derive(Debug, Clone)]
pub(crate) struct Options {
    /// Os ids a exportar; sem isso, o desenho inteiro.
    pub only: Option<HashSet<String>>,
    pub background: bool,
    pub theme: Theme,
    /// Pixels do PNG por unidade do desenho.
    pub scale: u8,
}

/// A entrada de `files` do `.excalidraw` para os bytes de uma imagem.
pub(crate) fn file_entry(id: &str, bytes: &[u8], created: u64) -> Option<Value> {
    let url = data_url(bytes)?;
    let mime = url.strip_prefix("data:")?.split_once(';')?.0;
    Some(json!({ "id": id, "mimeType": mime, "dataURL": url, "created": created }))
}

/// Os bytes do arquivo; nada, se não há o que exportar ou se não virou imagem.
pub(crate) fn export(
    scene: &Scene,
    format: Format,
    options: &Options,
    load: Load,
    created: u64,
) -> Option<Vec<u8>> {
    match format {
        Format::Png => {
            let svg = svg(scene, options, load)?;
            let pixels = render_whole(&parse(&svg)?, options.scale.into())?;
            pixels.encode_png().ok()
        }
        Format::Svg => Some(svg(scene, options, load)?.into_bytes()),
        Format::Excalidraw => excalidraw(scene, options.only.as_ref(), load, created),
    }
}

fn wanted<'a>(scene: &'a Scene, only: Option<&HashSet<String>>) -> Vec<&'a Element> {
    let elements = scene.elements.iter().filter(|one| !one.is_deleted);
    elements
        .filter(|one| only.is_none_or(|only| only.contains(&one.id)))
        .collect()
}

/// O SVG em contornos, com o fundo do quadro se pedido.
pub(crate) fn svg(scene: &Scene, options: &Options, load: Load) -> Option<String> {
    let elements = wanted(scene, options.only.as_ref());
    if elements.is_empty() {
        return None;
    }
    let mut svg = outline_svg(scene, &elements, options.theme, load, "draw-")?;
    let css = scene.app_state.get("viewBackgroundColor");
    let css = css.and_then(Value::as_str).unwrap_or("#ffffff");
    // Um fundo transparente não tem cor.
    let fill = options
        .background
        .then(|| color(css, options.theme))
        .flatten();
    if let Some(fill) = fill {
        let root = svg.find("<svg")?;
        let inside = root + svg.get(root..)?.find('>')? + 1;
        let rect = format!("<rect width=\"100%\" height=\"100%\" fill=\"{fill}\"/>");
        svg.insert_str(inside, &rect);
    }
    Some(svg)
}

/// O JSON que o excalidraw.com abre, com as imagens do vault dentro dele.
fn excalidraw(
    scene: &Scene,
    only: Option<&HashSet<String>>,
    load: Load,
    created: u64,
) -> Option<Vec<u8>> {
    // O arquivo sai do vault: o que foi apagado não vai junto.
    let elements = wanted(scene, only);
    if elements.is_empty() {
        return None;
    }
    let ids: HashSet<&str> = elements.iter().map(|one| one.id.as_str()).collect();
    let used: HashSet<&str> = elements.iter().filter_map(|one| one.file_id()).collect();
    let mut files = scene.files.clone();
    for (id, listed) in &scene.embedded {
        if !used.contains(id.as_str()) {
            continue;
        }
        let bytes = image_targets(listed).find_map(load);
        if let Some(entry) = bytes.and_then(|bytes| file_entry(id, &bytes, created)) {
            files.insert(id.clone(), entry);
        }
    }
    files.retain(|id, _| used.contains(id.as_str()));
    let elements: Vec<Value> = elements
        .iter()
        .map(|one| {
            let mut map = one.merged();
            // A moldura que ficou de fora não é citada.
            let frame = map.get("frameId").and_then(Value::as_str);
            if frame.is_some_and(|frame| !ids.contains(frame)) {
                map.insert("frameId".into(), Value::Null);
            }
            map.into()
        })
        .collect();
    let mut document = scene.rest.clone();
    for (key, value) in [("type", json!("excalidraw")), ("version", json!(2))] {
        document.entry(key).or_insert(value);
    }
    document.insert("elements".into(), elements.into());
    document.insert("appState".into(), scene.app_state.clone().into());
    document.insert("files".into(), files.into());
    serde_json::to_vec_pretty(&document).ok()
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;

    use super::{Format, Options, export, svg};
    use crate::paint::{Theme, decode, fits, parse, render_whole};
    use crate::scene::Scene;

    /// Um PNG de 1x1 pixel.
    const PNG: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAAElFTkSuQmCC";

    fn options() -> Options {
        Options {
            only: None,
            background: true,
            theme: Theme::Light,
            scale: 2,
        }
    }

    fn nothing(_: &str) -> Option<Vec<u8>> {
        None
    }

    #[test]
    fn the_svg_has_no_script_and_no_outside_address() {
        let hostile = "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9' \
            onload='alert(1)'><script>alert(2)</script>\
            <image href='https://mal.example/x.png' width='9' height='9'/>\
            <a href='javascript:alert(3)'><rect width='9' height='9'/></a></svg>";
        let url = format!("data:image/svg+xml;base64,{}", STANDARD.encode(hostile));
        let text = serde_json::json!({
            "type": "excalidraw",
            "elements": [{"id": "a", "type": "image", "fileId": "f", "width": 9, "height": 9,
                "link": "javascript:alert(4)"}],
            "files": {"f": {"dataURL": url}},
        });
        let scene = Scene::read(&text.to_string()).unwrap();
        let out = svg(&scene, &options(), &nothing).unwrap();
        let mut inner = out.clone();
        // O SVG de dentro vai em `data:`, e também é olhado.
        for data in out.split("data:image/svg+xml;base64,").skip(1) {
            let data = data.split('"').next().unwrap().trim();
            inner += &String::from_utf8(STANDARD.decode(data).unwrap()).unwrap();
        }
        for bad in ["<script", "onload", "javascript:", "mal.example", "alert"] {
            assert!(!inner.contains(bad), "{bad}");
        }
        assert!(out.contains("fill=\"#ffffff\""));
        let bare = Options {
            background: false,
            ..options()
        };
        assert!(!svg(&scene, &bare, &nothing).unwrap().contains("100%"));
    }

    #[test]
    fn the_excalidraw_of_a_note_reads_back_as_the_same_scene() {
        let note = include_str!("../tests/files/plain.excalidraw.md");
        let mut scene = Scene::read(note).unwrap();
        let image = serde_json::json!({"id": "pic", "type": "image", "fileId": "f",
            "width": 9, "height": 9});
        let image = image.as_object().cloned().unwrap();
        scene.elements.push(crate::scene::Element::new(image));
        scene.embedded.insert("f".into(), "[[foto.png]]".into());
        let bytes = STANDARD.decode(PNG).unwrap();
        let load = |name: &str| (name == "foto.png").then(|| bytes.clone());

        let out = export(&scene, Format::Excalidraw, &options(), &load, 7).unwrap();
        let back = Scene::read(std::str::from_utf8(&out).unwrap()).unwrap();
        assert_eq!(back.elements, scene.elements);
        assert_eq!(back.app_state, scene.app_state);
        assert!(back.embedded.is_empty());
        let url = back.files["f"]["dataURL"].as_str().unwrap();
        assert_eq!(decode(url), Some(bytes.clone()));

        let only = Options {
            only: Some(HashSet::from(["pic".to_owned()])),
            ..options()
        };
        let out = export(&scene, Format::Excalidraw, &only, &load, 7).unwrap();
        let back = Scene::read(std::str::from_utf8(&out).unwrap()).unwrap();
        assert_eq!(back.elements.len(), 1);
        assert_eq!(back.files.len(), 1);
    }

    #[test]
    fn what_is_exported_has_the_same_margin_on_every_side() {
        let text = r#"{"elements": [
            {"id": "a", "type": "rectangle", "x": 300, "y": -50, "width": 200, "height": 100},
            {"id": "b", "type": "arrow", "x": 320, "y": -20, "roundness": {"type": 2},
                "points": [[0, 0], [90, 30], [160, 0]]},
            {"id": "c", "type": "text", "x": 330, "y": 20, "text": "dentro", "fontSize": 20}]}"#;
        let scene = Scene::read(text).unwrap();
        let bare = Options {
            background: false,
            ..options()
        };
        let drawn = svg(&scene, &bare, &nothing).unwrap();
        let pixels = render_whole(&parse(&drawn).unwrap(), 1.).unwrap();
        let (width, height) = (pixels.width(), pixels.height());
        let inked = |x, y| pixels.pixel(x, y).is_some_and(|one| one.alpha() > 0);
        let columns: Vec<u32> = (0..width)
            .filter(|x| (0..height).any(|y| inked(*x, y)))
            .collect();
        let rows: Vec<u32> = (0..height)
            .filter(|y| (0..width).any(|x| inked(x, *y)))
            .collect();
        let sides = [
            columns[0],
            rows[0],
            width - 1 - columns[columns.len() - 1],
            height - 1 - rows[rows.len() - 1],
        ];
        // O contorno arredondado do traço e o pixel quebrado.
        assert!(
            sides.iter().all(|side| (9..=13).contains(side)),
            "{sides:?}"
        );
    }

    #[test]
    fn a_wide_drawing_keeps_the_asked_scale_or_gives_nothing() {
        let text =
            r#"{"elements": [{"id": "a", "type": "rectangle", "width": 2500, "height": 20}]}"#;
        let mut scene = Scene::read(text).unwrap();
        let width = |scene: &Scene, scale| {
            let options = Options { scale, ..options() };
            let png = export(scene, Format::Png, &options, &nothing, 0)?;
            Some(imagesize::blob_size(&png).unwrap().width)
        };
        assert!(width(&scene, 3).unwrap() >= 7500);
        assert!(width(&scene, 3) > width(&scene, 2));
        assert!(!fits(20_000., 20_000., 1.));
        let huge = serde_json::json!({"id": "b", "type": "rectangle",
            "width": 20_000, "height": 20_000});
        let huge = huge.as_object().cloned().unwrap();
        scene.elements.push(crate::scene::Element::new(huge));
        assert_eq!(width(&scene, 1), None);
    }

    #[test]
    fn a_very_wide_png_is_painted_up_to_the_right_edge() {
        let text = r##"{"elements": [{"id": "a", "type": "rectangle", "width": 10000,
            "height": 20, "fillStyle": "solid", "backgroundColor": "#ff0000"}]}"##;
        let scene = Scene::read(text).unwrap();
        let bare = Options {
            background: false,
            scale: 1,
            ..options()
        };
        let drawn = svg(&scene, &bare, &nothing).unwrap();
        let pixels = render_whole(&parse(&drawn).unwrap(), 1.).unwrap();
        let (width, height) = (pixels.width(), pixels.height());
        assert!(width >= 10000, "{width}");
        let near_the_end = pixels.pixel(width - 100, height / 2).unwrap();
        assert!(near_the_end.alpha() > 0);
    }

    #[test]
    fn the_excalidraw_leaves_out_the_deleted_and_the_missing_frame() {
        let text = r#"{"type": "excalidraw", "files": {"f": {}}, "elements": [
            {"id": "frame", "type": "frame", "width": 90, "height": 90},
            {"id": "a", "type": "rectangle", "width": 9, "height": 9, "frameId": "frame"},
            {"id": "gone", "type": "image", "fileId": "f", "isDeleted": true}]}"#;
        let scene = Scene::read(text).unwrap();
        let read = |only: Option<HashSet<String>>| {
            let options = Options { only, ..options() };
            let out = export(&scene, Format::Excalidraw, &options, &nothing, 0).unwrap();
            serde_json::from_slice::<serde_json::Value>(&out).unwrap()
        };
        let whole = read(None);
        assert_eq!(whole["elements"].as_array().unwrap().len(), 2);
        assert_eq!(whole["elements"][1]["frameId"], "frame");
        assert_eq!(whole["files"], serde_json::json!({}));
        let part = read(Some(HashSet::from(["a".to_owned()])));
        assert_eq!(part["elements"][0]["frameId"], serde_json::Value::Null);
    }

    #[test]
    fn the_png_has_the_asked_scale_and_an_empty_drawing_gives_nothing() {
        let text = r#"{"elements": [{"id": "a", "type": "rectangle", "width": 40, "height": 20}]}"#;
        let scene = Scene::read(text).unwrap();
        let width = |scale| {
            let options = Options { scale, ..options() };
            let png = export(&scene, Format::Png, &options, &nothing, 0).unwrap();
            imagesize::blob_size(&png).unwrap().width
        };
        assert!(width(3) >= width(1) * 3 - 2);
        let empty = Scene::read(r#"{"elements": []}"#).unwrap();
        for format in [Format::Png, Format::Svg, Format::Excalidraw] {
            assert_eq!(export(&empty, format, &options(), &nothing, 0), None);
        }
    }
}
