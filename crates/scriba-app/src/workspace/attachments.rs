//! Anexos: colar uma imagem grava o arquivo na pasta de anexos e embute na nota.

use std::io::Cursor;

use gpui_kit::*;
use scriba_core::links::LinkStyle;
use scriba_core::vault::{VaultPath, attachment_path};

use super::Workspace;
use super::daily::{format_date, now};
use super::fs::FsError;
use super::linking::link_to;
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

impl Workspace {
    /// Grava a imagem colada na nota `id` e embute na seleção.
    pub(crate) fn paste_image(
        &mut self,
        id: u64,
        image: &Image,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match self.store_image(id, image, cx) {
            Ok((view, embed)) => view.update(cx, |view, cx| view.insert(&embed, window, cx)),
            Err(error) => self.report(error, window, cx),
        }
    }

    /// Cria o arquivo, atualiza a árvore e o índice; devolve a nota e o embed.
    fn store_image(
        &mut self,
        id: u64,
        image: &Image,
        cx: &mut Context<Self>,
    ) -> Result<(Entity<super::note_view::NoteView>, String), FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let (view, note) = self
            .note_mut(id)
            .map(|open| (open.view.clone(), open.path.clone()))
            .ok_or(FsError::NotFound)?;
        let config = self.store.read(cx).config().clone();
        let (bytes, extension) = file_of(image)?;
        let base = format!(
            "{} {}",
            t("paste.image_prefix"),
            format_date("YYYYMMDDHHmmss", now())
        );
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
        let folder = place(&base)?.parent();
        let name = fs.free_name(folder.as_ref(), &base, &format!(".{extension}"));
        let path: VaultPath = fs.create_file(&place(&name)?, &bytes)?;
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
