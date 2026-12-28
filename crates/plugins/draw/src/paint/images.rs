//! As imagens do desenho, de `files` (`data:`) ou do vault, com recorte e
//! espelho. O SVG de fora passa pelo `usvg` antes, que não executa script; o
//! endereço que vai ao desenho é sempre um `data:` montado aqui.

use std::fmt::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use imagesize::ImageType;
use serde_json::Value;

use super::colors::color;
use super::shapes;
use super::{Context, Out, bounded, number, raster, text_field};
use crate::scene::{Element, Scene};

/// O alvo de um item de `## Embedded Files` que é um arquivo do vault: nada da
/// rede, nem equação.
pub(crate) fn target(listed: &str) -> Option<&str> {
    let inner = listed.trim().trim_start_matches('!').strip_prefix("[[")?;
    let name = inner.split_once("]]")?.0;
    let name = name.split(['|', '#']).next()?.trim();
    (!name.is_empty() && !name.contains("://")).then_some(name)
}

/// Os arquivos do vault que a cena mostra: os nomes que [`Load`](super::Load)
/// vai receber.
pub fn linked_files(scene: &Scene) -> impl Iterator<Item = &str> {
    scene.embedded.values().filter_map(|listed| target(listed))
}

fn bytes(context: &Context, element: &Element) -> Option<Vec<u8>> {
    let id = text_field(element, "fileId")?;
    let inline = context.scene.files.get(id);
    match inline.and_then(|file| file.get("dataURL")?.as_str()) {
        Some(url) => decode(url),
        None => (context.load)(target(context.scene.embedded.get(id)?)?),
    }
}

/// Os bytes de um `dataURL` em base64.
pub(crate) fn decode(url: &str) -> Option<Vec<u8>> {
    let (head, data) = url.strip_prefix("data:")?.split_once(',')?;
    head.ends_with(";base64")
        .then(|| STANDARD.decode(data).ok())?
}

/// O tipo vem do começo dos bytes, nunca do nome nem do que o arquivo diz.
pub(crate) fn data_url(data: Vec<u8>) -> Option<String> {
    let (mime, data) = match imagesize::image_type(&data) {
        Ok(ImageType::Png) => ("image/png", data),
        Ok(ImageType::Jpeg) => ("image/jpeg", data),
        Ok(ImageType::Gif) => ("image/gif", data),
        Ok(ImageType::Webp) => ("image/webp", data),
        _ => ("image/svg+xml", raster::sanitize(&data)?.into_bytes()),
    };
    Some(format!("data:{mime};base64,{}", STANDARD.encode(data)))
}

/// A imagem, inteira ou só o recorte, ocupando a caixa do elemento.
fn picture(element: &Element, url: &str, [width, height]: [f64; 2], out: &mut String) {
    let crop = element.raw.get("crop").and_then(|crop| {
        let read = |key: &str| number(crop.get(key));
        Some([
            read("x")?,
            read("y")?,
            read("width")?,
            read("height")?,
            read("naturalWidth")?,
            read("naturalHeight")?,
        ])
    });
    match crop {
        Some([x, y, w, h, natural_width, natural_height]) if w > 0. && h > 0. => {
            let _ = write!(
                out,
                "<svg width=\"{width}\" height=\"{height}\" viewBox=\"{x} {y} {w} {h}\" \
                 preserveAspectRatio=\"none\"><image width=\"{natural_width}\" \
                 height=\"{natural_height}\" preserveAspectRatio=\"none\" href=\"{url}\"/></svg>"
            );
        }
        _ => {
            let _ = write!(
                out,
                "<image width=\"{width}\" height=\"{height}\" preserveAspectRatio=\"none\" \
                 href=\"{url}\"/>"
            );
        }
    }
}

/// O espelho (`scale`) em torno do meio da caixa.
fn mirror(element: &Element, [width, height]: [f64; 2]) -> Option<String> {
    let scale = element.raw.get("scale").and_then(Value::as_array)?;
    let sign = |ix: usize| {
        let negative = number(scale.get(ix)).is_some_and(|one| one < 0.);
        if negative { -1. } else { 1. }
    };
    let (x, y): (f64, f64) = (sign(0), sign(1));
    let (dx, dy) = (width * (1. - x) / 2., height * (1. - y) / 2.);
    Some(format!("matrix({x} 0 0 {y} {dx} {dy})"))
}

pub(super) fn draw(context: &Context, element: &Element, out: &mut Out) {
    let size = [bounded(element.width).abs(), bounded(element.height).abs()];
    let [width, height] = size;
    let Some(url) = bytes(context, element).and_then(data_url) else {
        let gray = color("#e7e7e7", context.theme).unwrap_or_default();
        let _ = write!(
            out.body,
            "<rect width=\"{width}\" height=\"{height}\" fill=\"{gray}\"/>"
        );
        return;
    };
    let radius = shapes::corner_radius(width.min(height), element);
    if radius > 0. {
        let id = format!("corner{}-{}", element.seed, out.id);
        let _ = write!(
            out.defs,
            "<clipPath id=\"{id}\"><rect width=\"{width}\" height=\"{height}\" \
             rx=\"{radius}\"/></clipPath>"
        );
        let _ = write!(out.body, "<g clip-path=\"url(#{id})\">");
    }
    let transform = mirror(element, size).unwrap_or_else(|| "matrix(1 0 0 1 0 0)".into());
    let _ = write!(out.body, "<g transform=\"{transform}\">");
    picture(element, &url, size, &mut out.body);
    out.body.push_str("</g>");
    if radius > 0. {
        out.body.push_str("</g>");
    }
}
