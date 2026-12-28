//! O que o desenho pede ao vault e ao tema, para a aba, a nota e a exportação:
//! as imagens que ele cita, a imagem pintada no formato do GPUI e a frase de um
//! arquivo que não abre.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, RenderImage, SharedString, swap_rgba_pa_to_bgra};
use scriba_core::index::IndexData;
use scriba_core::vault::{Vault, VaultPath};
use scriba_shell::i18n::{t, tf};
use scriba_shell::workspace::panels::PanelContext;

use crate::paint::{Pixels, Theme, linked_files};
use crate::scene::{Error, MAX_BYTES, Problem, Scene};

/// O que as imagens de um desenho somam na memória.
const MAX_TOTAL: usize = 512 * 1024 * 1024;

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

/// Uma imagem do vault. O tamanho é visto antes: um vídeo de vários GB não chega
/// a ser lido.
fn read(path: &Path) -> Option<Vec<u8>> {
    let size = std::fs::metadata(path).ok()?.len();
    (size <= MAX_BYTES as u64).then(|| std::fs::read(path).ok())?
}

/// Lê um arquivo de [`locate`]. Fora da thread da interface.
pub(crate) fn load(files: &Files) -> impl Fn(&str) -> Option<Vec<u8>> {
    |name| read(files.get(name)?)
}

/// Os bytes dos arquivos citados, pelo nome.
pub(crate) type Contents = HashMap<String, Arc<Vec<u8>>>;

/// Lê todos de uma vez, para o quadro desenhar de novo sem voltar ao disco.
/// Fora da thread da interface.
pub(crate) fn contents(files: &Files) -> Contents {
    let mut left = MAX_TOTAL;
    // O mesmo arquivo com dois nomes é lido uma vez.
    let mut known: HashMap<&Path, Option<Arc<Vec<u8>>>> = HashMap::new();
    let mut contents = Contents::new();
    for (name, path) in files {
        let bytes = known.entry(path).or_insert_with(|| {
            let bytes = read(path)?;
            left = left.checked_sub(bytes.len())?;
            Some(Arc::new(bytes))
        });
        contents.extend(bytes.clone().map(|bytes| (name.clone(), bytes)));
    }
    contents
}

/// Como [`load`], do que já foi lido.
pub(crate) fn cached(contents: &Contents) -> impl Fn(&str) -> Option<Vec<u8>> {
    |name| Some(contents.get(name)?.to_vec())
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

/// O motivo de um arquivo não poder ser lido.
pub(crate) fn problem(problem: Problem) -> SharedString {
    t(match problem {
        Problem::TooLarge => "draw.error.too_large",
        Problem::NotJson => "draw.error.not_json",
        Problem::NotADrawing => "draw.error.not_a_drawing",
        Problem::NoDrawingBlock => "draw.error.no_block",
        Problem::BadCompression => "draw.error.bad_compression",
        Problem::TooManyElements => "draw.error.too_many_elements",
        Problem::TooManyPoints => "draw.error.too_many_points",
    })
}

/// A linha e o motivo de um arquivo que não pôde ser lido.
pub(crate) fn reason(error: Error) -> SharedString {
    let problem = problem(error.problem);
    let line = error.line.to_string();
    tf(
        "draw.error.detail",
        &[("line", &line), ("reason", &problem)],
    )
}
