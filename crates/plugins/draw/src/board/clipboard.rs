//! Copiar, colar, soltar e escolher imagens. A imagem vai para a pasta de
//! anexos; num `.excalidraw`, que não é nota, fica dentro do arquivo.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use imagesize::blob_size;
use scriba_shell::i18n::t;
use scriba_shell::workspace::image_file;
use serde_json::{Value, json};

use super::Board;
use crate::edit::{Point as ScenePoint, Source};
use crate::files;
use crate::paint::{data_url, decode, image_target};
use crate::scene::MAX_BYTES;

/// Acima disto uma imagem dentro de um `.excalidraw` é avisada.
const HEAVY: usize = 2 * 1024 * 1024;
/// O tamanho de uma imagem que não diz o seu, como um SVG.
const UNSIZED: [f64; 2] = [300., 300.];

actions!(draw_board, [Copy, Paste]);

pub(super) fn bind_keys(cx: &mut App, context: Option<&str>) {
    cx.bind_keys([
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("ctrl-v", Paste, context),
    ]);
}

/// Uma imagem já guardada, ainda sem elemento que a mostre.
struct Kept {
    source: Source,
    bytes: Vec<u8>,
}

/// O tipo da imagem de um `dataURL` e a extensão do arquivo dela.
fn kind(url: &str) -> Option<(&str, &'static str)> {
    let mime = url.strip_prefix("data:")?.split_once(';')?.0;
    let extension = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "svg",
    };
    Some((mime, extension))
}

fn warn(message: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::warning(t(message)), cx);
}

impl Board {
    pub(super) fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        let scene = sheet.editor.scene();
        // O que a nota cita vai junto, para o site e outro desenho.
        let entry = |id: &str| {
            if let Some(entry) = scene.files.get(id) {
                return Some(entry.clone());
            }
            let name = image_target(scene.embedded.get(id)?)?;
            let url = data_url(sheet.contents.get(name)?.clone())?;
            let (mime, _) = kind(&url)?;
            let created = super::gestures::stamp().updated;
            Some(json!({ "id": id, "mimeType": mime, "dataURL": url, "created": created }))
        };
        if let Some(text) = sheet.editor.copy(entry) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let at = self.paste_point();
        if let Some(text) = item.text().filter(|text| !text.is_empty()) {
            return self.paste_text(&text, at, window, cx);
        }
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(image) => match image_file(image) {
                    Ok((bytes, _)) => self.insert_image(bytes, at, window, cx),
                    Err(_) => warn("draw.image.unsupported", window, cx),
                },
                ClipboardEntry::ExternalPaths(paths) => {
                    self.insert_files(paths.paths(), at, window, cx)
                }
                _ => {}
            }
        }
    }

    fn paste_text(
        &mut self,
        text: &str,
        at: ScenePoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut files = Vec::new();
        self.act(window, cx, |editor| {
            let (changes, new) = editor.paste(text, at);
            files = new;
            changes
        });
        for (id, entry) in files {
            let url = entry.get("dataURL").and_then(Value::as_str);
            if let Some(kept) = url
                .and_then(decode)
                .and_then(|bytes| self.keep_image(bytes, window, cx))
            {
                self.link_image(&id, kept, cx);
            }
        }
    }

    pub(super) fn drop_files(
        &mut self,
        files: &ExternalPaths,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.scene_point(window.mouse_position());
        self.insert_files(files.paths(), at, window, cx);
    }

    /// O botão da barra: escolhe o arquivo, que entra no meio da vista.
    pub(super) fn pick_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(t("draw.image.pick")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                this.update_in(cx, |this, window, cx| {
                    let at = this.middle();
                    this.insert_files(&paths, at, window, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn insert_files(
        &mut self,
        paths: &[PathBuf],
        at: ScenePoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            match std::fs::read(path) {
                Ok(bytes) => self.insert_image(bytes, at, window, cx),
                Err(_) => warn("draw.image.unsupported", window, cx),
            }
        }
    }

    fn insert_image(
        &mut self,
        bytes: Vec<u8>,
        at: ScenePoint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Antes de guardar, para não sobrar um anexo sem elemento.
        if self.busy() || !matches!(self.sheet, Some(Ok(_))) {
            return;
        }
        let natural =
            blob_size(&bytes).map_or(UNSIZED, |size| [size.width as f64, size.height as f64]);
        let Some(kept) = self.keep_image(bytes, window, cx) else {
            return;
        };
        let most = self.size()[1] / self.camera.zoom / 2.;
        let mut file = String::new();
        self.act(window, cx, |editor| {
            let (id, changes) = editor.insert_image(at, natural, most.max(1.));
            file = id;
            changes
        });
        self.link_image(&file, kept, cx);
    }

    /// Guarda os bytes: nos anexos, se o desenho é uma nota.
    fn keep_image(
        &mut self,
        bytes: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Kept> {
        let Some(url) = data_url(bytes.clone()) else {
            warn("draw.image.unsupported", window, cx);
            return None;
        };
        let (mime, extension) = kind(&url)?;
        let text = self.note.read(cx).text(cx);
        if text.trim_start().starts_with('{') {
            // Maior que isto o arquivo não abriria mais.
            if text.len() + url.len() > MAX_BYTES {
                warn("draw.error.too_large", window, cx);
                return None;
            }
            if bytes.len() > HEAVY {
                warn("draw.image.large", window, cx);
            }
            let created = super::gestures::stamp().updated;
            let entry = json!({ "mimeType": mime, "dataURL": url, "created": created });
            let source = Source::Inline(entry);
            return Some(Kept { source, bytes });
        }
        let name = format!(
            "{} {}",
            t("draw.tool.image"),
            super::gestures::stamp().updated
        );
        let note = self.note.clone();
        let stored = self.context.workspace.update(cx, |workspace, cx| {
            let stored = workspace.store_file(&note, (&name, extension), &bytes, cx);
            stored
                .map_err(|error| workspace.report(error, window, cx))
                .ok()
        });
        let source = Source::Vault(stored.ok()??.as_str().to_owned());
        Some(Kept { source, bytes })
    }

    /// Liga o `fileId` de um elemento à imagem guardada, que a pintura já acha.
    fn link_image(&mut self, file: &str, mut kept: Kept, cx: &App) {
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        match &mut kept.source {
            Source::Inline(entry) => entry["id"] = file.into(),
            Source::Vault(name) => {
                sheet.names.push(name.clone());
                Arc::make_mut(&mut sheet.contents).insert(name.clone(), kept.bytes);
                sheet.files = files::locate(&sheet.names, &self.context, cx);
            }
        }
        sheet.editor.link_file(file, kept.source);
    }

    fn middle(&self) -> ScenePoint {
        let [width, height] = self.size();
        self.camera.to_scene([width / 2., height / 2.])
    }

    /// Onde o ponteiro está, ou o meio da vista.
    fn paste_point(&self) -> ScenePoint {
        let pointer = self.pointer.filter(|at| self.bounds.contains(at));
        pointer.map_or_else(|| self.middle(), |at| self.scene_point(at))
    }
}
