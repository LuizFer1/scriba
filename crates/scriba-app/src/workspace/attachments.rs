//! Anexos: colar uma imagem grava o arquivo na pasta de anexos e embute na nota.

use std::io::Cursor;
use std::path::Path;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::dates::format_date;
use scriba_core::links::LinkStyle;
use scriba_core::vault::{AttachmentLocation, VaultPath, attachment_path};

use super::Workspace;
use super::daily::now;
use super::fs::FsError;
use super::linking::link_to;
use super::note_view::{Dropped, NoteView};
use crate::editor::EditorMode;
use crate::i18n::t;

/// Os bytes a gravar e a extensão. PNG e os demais formatos entram como
/// vieram; só o BMP do Windows vira PNG, que o editor sabe mostrar.
fn file_of(image: &Image) -> Result<(Vec<u8>, &'static str), FsError> {
    let extension = match image.format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Ico => "ico",
        ImageFormat::Pnm => "pnm",
        ImageFormat::Bmp => return Ok((bmp_to_png(&image.bytes)?, "png")),
    };
    Ok((image.bytes.clone(), extension))
}

fn bmp_to_png(bytes: &[u8]) -> Result<Vec<u8>, FsError> {
    let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Bmp)
        .map_err(|_| FsError::Io)?;
    let mut png = Cursor::new(Vec::new());
    decoded
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| FsError::Io)?;
    Ok(png.into_inner())
}

const IMAGES: [&str; 7] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"];

fn is_image(extension: Option<&str>) -> bool {
    extension.is_some_and(|ext| IMAGES.iter().any(|image| ext.eq_ignore_ascii_case(image)))
}

fn is_image_file(file: &Path) -> bool {
    is_image(file.extension().and_then(|ext| ext.to_str()))
}

impl Workspace {
    /// Grava a imagem colada na nota `id` e embute na seleção.
    pub(crate) fn paste_image(
        &mut self,
        id: u64,
        image: &Image,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stored = file_of(image).and_then(|(bytes, extension)| {
            let base = format!(
                "{} {}",
                t("paste.image_prefix"),
                format_date("YYYYMMDDHHmmss", now())
            );
            self.store_attachment(id, &base, extension, &bytes, cx)
        });
        match stored {
            Ok((view, embed)) => view.update(cx, |view, cx| view.insert(&embed, window, cx)),
            Err(error) => self.report(error, window, cx),
        }
    }

    /// Solta um item na nota `id`, na posição `at`: link, embed ou imagem copiada.
    /// Só o primeiro arquivo externo conta. No modo Leitura não faz nada, nem
    /// grava o anexo.
    pub fn drop_on_note(
        &mut self,
        id: u64,
        at: usize,
        item: &Dropped,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let reading = self
            .note_mut(id)
            .is_some_and(|open| open.view.read(cx).editor().read(cx).mode() == EditorMode::Reading);
        if reading {
            return;
        }
        let result = match item {
            Dropped::Entry { path, is_dir } => self.link_dropped(id, path, *is_dir, cx),
            Dropped::External(paths) => match paths.first().filter(|file| is_image_file(file)) {
                Some(file) => self.copy_dropped(id, file, cx).map(Some),
                None => {
                    let message = t("drop.only_images");
                    window.push_notification(Notification::warning(message), cx);
                    return;
                }
            },
        };
        match result {
            Ok(Some((view, text))) => view.update(cx, |view, cx| {
                view.editor()
                    .update(cx, |editor, cx| editor.select(at..at, cx));
                view.insert(&text, window, cx)
            }),
            Ok(None) => {}
            Err(error) => self.report(error, window, cx),
        }
    }

    /// O link (ou o embed, para imagens) do item da árvore; pastas não entram.
    fn link_dropped(
        &mut self,
        id: u64,
        path: &VaultPath,
        is_dir: bool,
        cx: &mut Context<Self>,
    ) -> Result<Option<(Entity<NoteView>, String)>, FsError> {
        let (view, note) = self
            .note_mut(id)
            .map(|open| (open.view.clone(), open.path.clone()))
            .ok_or(FsError::NotFound)?;
        if is_dir {
            return Ok(None);
        }
        let config = self.store.read(cx).config().clone();
        let data = self.index.read(cx).data();
        let link = link_to(&data, &config, &note, path, None, None);
        let embed = if is_image(path.extension()) { "!" } else { "" };
        Ok(Some((view, format!("{embed}{link}"))))
    }

    /// Copia a imagem de fora do vault para os anexos, com o nome original.
    fn copy_dropped(
        &mut self,
        id: u64,
        file: &Path,
        cx: &mut Context<Self>,
    ) -> Result<(Entity<NoteView>, String), FsError> {
        let (stem, extension) = (file.file_stem(), file.extension());
        let (Some(stem), Some(extension)) = (
            stem.and_then(|s| s.to_str()),
            extension.and_then(|e| e.to_str()),
        ) else {
            return Err(FsError::NameInvalid);
        };
        let bytes = std::fs::read(file).map_err(|_| FsError::Io)?;
        self.store_attachment(id, stem, extension, &bytes, cx)
    }

    /// Cria o arquivo na pasta de anexos de `id`, atualiza a árvore e o
    /// índice; devolve a nota e o embed.
    fn store_attachment(
        &mut self,
        id: u64,
        base: &str,
        extension: &str,
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<(Entity<NoteView>, String), FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let (view, note) = self
            .note_mut(id)
            .map(|open| (open.view.clone(), open.path.clone()))
            .ok_or(FsError::NotFound)?;
        let mut config = self.store.read(cx).config().clone();
        if self.vault.read(cx).mode.is_standalone() {
            // Só há a pasta da nota.
            config.attachment_location = AttachmentLocation::VaultRoot;
        }
        let place = |name: &str| {
            let file = format!("{name}.{extension}");
            attachment_path(
                &note,
                &file,
                config.attachment_location,
                &config.attachment_folder,
            )
            .ok_or(FsError::NameInvalid)
        };
        let folder = place(base)?.parent();
        let name = fs.free_name(folder.as_ref(), base, &format!(".{extension}"));
        let path: VaultPath = fs.create_file(&place(&name)?, bytes)?;
        self.refresh_tree(cx);
        self.index
            .update(cx, |index, cx| index.note_saved(&path, "", cx));
        let data = self.index.read(cx).data();
        // Sem texto alternativo: `![](caminho)`; o wikilink não leva alias.
        let alias = (config.link_style == LinkStyle::Markdown).then_some("");
        let link = link_to(&data, &config, &note, &path, None, alias);
        Ok((view, format!("!{link}")))
    }
}
