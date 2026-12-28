//! O que o desenho pede ao vault e ao tema, para a aba, a nota e a exportação:
//! as imagens que ele cita, a imagem pintada no formato do GPUI e a frase de um
//! arquivo que não abre.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, RenderImage, SharedString, swap_rgba_pa_to_bgra};
use scriba_core::index::IndexData;
use scriba_core::vault::{Vault, VaultPath};
use scriba_shell::i18n::{t, tf};
use scriba_shell::workspace::panels::PanelContext;

use crate::paint::{Pixels, Theme, linked_files};
use crate::scene::{Error, Problem, Scene};

/// O nome escrito no desenho e onde o arquivo está no disco.
pub(crate) type Files = HashMap<String, PathBuf>;

/// Os arquivos que a cena cita.
pub(crate) fn names(scene: &Scene) -> Vec<String> {
    linked_files(scene).map(str::to_owned).collect()
}

/// Os de `names` que existem no vault. O nome vale de onde quer que o desenho
/// esteja, como num wikilink.
pub(crate) fn find(names: &[String], data: &IndexData, vault: &Vault) -> Files {
    let Ok(root) = VaultPath::new("desenho.excalidraw.md") else {
        return Files::new();
    };
    let found = names.iter().filter_map(|name| {
        let path = data.resolve_any(&root, name)?;
        Some((name.clone(), vault.absolute_path(&path).ok()?))
    });
    found.collect()
}

/// Como [`find`], no vault da janela; sem vault, nada.
pub(crate) fn locate(names: &[String], panel: &PanelContext, cx: &App) -> Files {
    let Some(fs) = panel.vault.read(cx).fs.as_ref() else {
        return Files::new();
    };
    find(names, &panel.index.read(cx).data(), fs.vault())
}

/// Lê um arquivo de [`locate`]. Fora da thread da interface.
pub(crate) fn load(files: &Files) -> impl Fn(&str) -> Option<Vec<u8>> {
    |name| std::fs::read(files.get(name)?).ok()
}

/// Os bytes dos arquivos citados, pelo nome.
pub(crate) type Contents = HashMap<String, Vec<u8>>;

/// Lê todos de uma vez, para o quadro desenhar de novo sem voltar ao disco.
/// Fora da thread da interface.
pub(crate) fn contents(files: &Files) -> Contents {
    let load = load(files);
    let read = files
        .keys()
        .filter_map(|name| Some((name.clone(), load(name)?)));
    read.collect()
}

/// Como [`load`], do que já foi lido.
pub(crate) fn cached(contents: &Contents) -> impl Fn(&str) -> Option<Vec<u8>> {
    |name| contents.get(name).cloned()
}

pub(crate) fn theme(cx: &App) -> Theme {
    if cx.theme().mode.is_dark() {
        Theme::Dark
    } else {
        Theme::Light
    }
}

pub(crate) fn render_image(pixels: Pixels) -> Option<Arc<RenderImage>> {
    let (width, height) = (pixels.width(), pixels.height());
    let mut data = pixels.take();
    let pixels = data.as_chunks_mut::<4>().0;
    pixels
        .iter_mut()
        .for_each(|pixel| swap_rgba_pa_to_bgra(pixel));
    let buffer = image::RgbaImage::from_raw(width, height, data)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// A linha e o motivo de um arquivo que não pôde ser lido.
pub(crate) fn reason(error: Error) -> SharedString {
    let problem = t(match error.problem {
        Problem::TooLarge => "draw.error.too_large",
        Problem::NotJson => "draw.error.not_json",
        Problem::NotADrawing => "draw.error.not_a_drawing",
        Problem::NoDrawingBlock => "draw.error.no_block",
        Problem::BadCompression => "draw.error.bad_compression",
        Problem::TooManyElements => "draw.error.too_many_elements",
        Problem::TooManyPoints => "draw.error.too_many_points",
    });
    let line = error.line.to_string();
    tf(
        "draw.error.detail",
        &[("line", &line), ("reason", &problem)],
    )
}
