//! As imagens do desenho, de `files` (`data:`) ou do vault, com recorte e
//! espelho. O SVG de fora passa pelo `usvg` antes, que não executa script; o
//! endereço que vai ao desenho é sempre um `data:` montado aqui.

use std::collections::HashSet;
use std::fmt::Write;
use std::rc::Rc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use imagesize::ImageType;
use serde_json::Value;

use super::colors::color;
use super::shapes;
use super::{Context, Out, bounded, number, raster};
use crate::scene::{Element, Scene};

/// Os nomes que um item de `## Embedded Files` pode dar a um arquivo do vault:
/// o inteiro e o que vem antes de um `#`, que também cabe no nome de uma pasta.
/// Nada da rede, nem equação.
pub(crate) fn targets(listed: &str) -> impl Iterator<Item = &str> {
    let inner = listed.trim().trim_start_matches('!').strip_prefix("[[");
    let link = inner.and_then(|inner| Some(inner.split_once("]]")?.0));
    let link = link.filter(|link| !link.contains("://"));
    let whole = link.map(|link| link.split_once('|').map_or(link, |(name, _)| name));
    let before = whole.and_then(|name| Some(name.split_once('#')?.0));
    let names = whole.into_iter().chain(before).map(str::trim);
    names.filter(|name| !name.is_empty())
}

/// Os arquivos do vault que a cena mostra: os nomes que [`Load`](super::Load)
/// vai receber.
pub fn linked_files(scene: &Scene) -> impl Iterator<Item = &str> {
    let live = scene.elements.iter().filter(|one| !one.is_deleted);
    let used: HashSet<&str> = live.filter_map(Element::file_id).collect();
    let listed = scene.embedded.iter();
    listed
        .filter(move |(id, _)| used.contains(id.as_str()))
        .flat_map(|(_, listed)| targets(listed))
}

fn bytes(context: &Context, id: &str) -> Option<Vec<u8>> {
    let inline = context.scene.files.get(id);
    match inline.and_then(|file| file.get("dataURL")?.as_str()) {
        Some(url) => decode(url),
        None => targets(context.scene.embedded.get(id)?).find_map(context.load),
    }
}

/// O endereço da imagem do elemento, montado uma vez por arquivo. Nada, se ela
/// não abre ou se o desenho já passou do que cabe.
fn address(context: &Context, element: &Element) -> Option<Rc<str>> {
    let id = element.file_id()?;
    let known = context.images.borrow().get(id).cloned();
    let url = known.unwrap_or_else(|| {
        let read = context.has_room(0).then(|| bytes(context, id)).flatten();
        let url = read.and_then(|data| data_url(&data)).map(Rc::<str>::from);
        context.spend(url.as_deref().map_or(0, str::len));
        context
            .images
            .borrow_mut()
            .insert(id.to_owned(), url.clone());
        url
    });
    url.filter(|url| context.has_room(url.len()))
}

/// Os bytes de um `dataURL` em base64.
pub(crate) fn decode(url: &str) -> Option<Vec<u8>> {
    let (head, data) = url.strip_prefix("data:")?.split_once(',')?;
    head.ends_with(";base64")
        .then(|| STANDARD.decode(data).ok())?
}

/// O tipo vem do começo dos bytes, nunca do nome nem do que o arquivo diz.
pub(crate) fn data_url(data: &[u8]) -> Option<String> {
    let mime = match imagesize::image_type(data) {
        Ok(ImageType::Png) => "image/png",
        Ok(ImageType::Jpeg) => "image/jpeg",
        Ok(ImageType::Gif) => "image/gif",
        Ok(ImageType::Webp) => "image/webp",
        _ => {
            let svg = STANDARD.encode(raster::sanitize(data)?);
            return Some(format!("data:image/svg+xml;base64,{svg}"));
        }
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
    let Some(url) = address(context, element) else {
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
