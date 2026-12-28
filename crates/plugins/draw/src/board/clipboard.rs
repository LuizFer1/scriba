//! Copiar, colar, soltar e escolher imagens. A imagem vai para a pasta de
//! anexos; num `.excalidraw`, que não é nota, fica dentro do arquivo.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use imagesize::blob_size;
use scriba_shell::i18n::{file_size, t, tf};
use scriba_shell::workspace::{image_file, is_image_file};
use serde_json::{Value, json};

use super::Board;
use crate::edit::{Command, Point as ScenePoint, Source};
use crate::export::file_entry;
use crate::files;
use crate::paint::{data_url, decode, image_targets, parse};
use crate::scene::MAX_BYTES;

/// Acima disto uma imagem dentro de um `.excalidraw` é avisada.
const HEAVY: usize = 2 * 1024 * 1024;
/// O tamanho de uma imagem que não diz o seu.
const UNSIZED: [f64; 2] = [300., 300.];

actions!(draw_board, [Copy, Cut, Paste]);

pub(super) fn bind_keys(cx: &mut App, context: Option<&str>) {
    cx.bind_keys([
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("ctrl-x", Cut, context),
        KeyBinding::new("ctrl-v", Paste, context),
    ]);
}

/// Uma imagem já guardada, ainda sem elemento que a mostre.
struct Kept {
    source: Source,
    bytes: Vec<u8>,
}

/// O tamanho que a imagem diz: num SVG, quem o lê é o `usvg`.
fn natural_size(bytes: &[u8]) -> [f64; 2] {
    if let Ok(size) = blob_size(bytes) {
        return [size.width as f64, size.height as f64];
    }
    let tree = std::str::from_utf8(bytes).ok().and_then(parse);
    tree.map_or(UNSIZED, |tree| {
        let size = tree.size();
        [size.width(), size.height()].map(f64::from)
    })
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

/// Os bytes de um arquivo colado ou solto. A extensão e o tamanho são vistos
/// antes: um vídeo de vários GB não chega a ser lido.
fn read_image(path: &Path) -> Result<Vec<u8>, &'static str> {
    const UNSUPPORTED: &str = "draw.image.unsupported";
    let bmp = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bmp"));
    if bmp || !is_image_file(path) {
        return Err(UNSUPPORTED);
    }
    let size = std::fs::metadata(path).map_err(|_| UNSUPPORTED)?.len();
    if size > MAX_BYTES as u64 {
        return Err("draw.image.too_large");
    }
    std::fs::read(path).map_err(|_| UNSUPPORTED)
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
            let mut names = image_targets(scene.embedded.get(id)?);
            let bytes = names.find_map(|name| sheet.contents.get(name))?;
            file_entry(id, bytes, super::gestures::stamp().updated)
        };
        if let Some(text) = sheet.editor.copy(entry) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub(super) fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        self.copy(&Copy, window, cx);
        self.act(window, cx, |editor| editor.run(Command::Delete));
    }

    pub(super) fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        let at = self.paste_point(window);
        // Os arquivos copiados vêm antes: `item.text()` daria os caminhos deles.
        let mut paths = Vec::new();
        let mut text = String::new();
        for entry in item.entries() {
            match entry {
                ClipboardEntry::ExternalPaths(copied) => paths.extend_from_slice(copied.paths()),
                ClipboardEntry::String(copied) => text.push_str(copied.text()),
                _ => {}
            }
        }
        if !paths.is_empty() {
            return self.insert_files(&paths, at, window, cx);
        }
        if !text.is_empty() {
            return self.paste_text(&text, at, window, cx);
        }
        for entry in item.entries() {
            if let ClipboardEntry::Image(image) = entry {
                match image_file(image) {
                    Ok((bytes, _)) => self.insert_image(bytes, at, window, cx),
                    Err(_) => warn("draw.image.unsupported", window, cx),
                }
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
                self.link_image(&id, kept, window, cx);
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
        // Um aviso só, por mais arquivos que fiquem de fora.
        let mut refused = None;
        for path in paths {
            match read_image(path) {
                Ok(bytes) => self.insert_image(bytes, at, window, cx),
                Err(why) => refused = refused.or(Some(why)),
            }
        }
        if let Some(why) = refused {
            warn(why, window, cx);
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
        let Some(kept) = self.keep_image(bytes, window, cx) else {
            return;
        };
        let natural = natural_size(&kept.bytes);
        let most = self.size()[1] / self.camera.zoom / 2.;
        let mut file = String::new();
        self.act(window, cx, |editor| {
            let (id, changes) = editor.insert_image(at, natural, most.max(1.));
            file = id;
            changes
        });
        self.link_image(&file, kept, window, cx);
    }

    /// Guarda os bytes: nos anexos, se o desenho é uma nota.
    fn keep_image(
        &mut self,
        bytes: Vec<u8>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Kept> {
        let Some(url) = data_url(&bytes) else {
            warn("draw.image.unsupported", window, cx);
            return None;
        };
        let (mime, extension) = kind(&url)?;
        // O SVG é guardado limpo: outro programa pode abri-lo.
        let bytes = if extension == "svg" {
            decode(&url)?
        } else {
            bytes
        };
        // O texto medido tem de ter as imagens que já entraram.
        self.save(window, cx);
        let text = self.note.read(cx).text(cx);
        if text.trim_start().starts_with('{') {
            // Maior que isto o arquivo não abriria mais.
            if text.len() + url.len() > MAX_BYTES {
                warn("draw.error.too_large", window, cx);
                return None;
            }
            if bytes.len() > HEAVY {
                let sizes = [
                    ("size", &*file_size(bytes.len())),
                    ("before", &*file_size(text.len())),
                    ("after", &*file_size(text.len() + url.len())),
                ];
                let message = tf("draw.image.large", &sizes);
                window.push_notification(Notification::warning(message), cx);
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
    fn link_image(
        &mut self,
        file: &str,
        mut kept: Kept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        match &mut kept.source {
            Source::Inline(entry) => {
                if let Some(entry) = entry.as_object_mut() {
                    entry.insert("id".into(), file.into());
                }
            }
            Source::Vault(name) => {
                sheet.names.push(name.clone());
                let bytes = Arc::new(kept.bytes);
                Arc::make_mut(&mut sheet.contents).insert(name.clone(), bytes);
                sheet.files = files::locate(&sheet.names, &self.context, cx);
            }
            Source::Listed(_) => {}
        }
        sheet.editor.link_file(file, kept.source);
        self.schedule(window, cx);
    }

    fn middle(&self) -> ScenePoint {
        let [width, height] = self.size();
        self.camera.to_scene([width / 2., height / 2.])
    }

    /// Onde o ponteiro está, ou o meio da vista.
    fn paste_point(&self, window: &Window) -> ScenePoint {
        let pointer = window.mouse_position();
        if self.bounds.contains(&pointer) {
            self.scene_point(pointer)
        } else {
            self.middle()
        }
    }
}
