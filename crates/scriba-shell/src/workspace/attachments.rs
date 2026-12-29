//! Anexos: colar uma imagem grava o arquivo na pasta de anexos e embute na
//! nota. O que só fica pronto depois, como uma gravação, também passa por aqui.

use std::io::Cursor;
use std::ops::Range;
use std::path::Path;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::dates::format_date;
use scriba_core::index::IndexData;
use scriba_core::links::{LinkStyle, extract};
use scriba_core::preview::free_line;
use scriba_core::vault::{AttachmentLocation, VaultPath, attachment_path};

use super::Workspace;
use super::clock::now;
use super::fs::{FsError, VaultFs};
use super::linking::link_to;
use super::note_view::{Dropped, NoteView};
use super::panels::VaultMode;
use super::store::{VaultConfig, saved_config};
use super::tabs::Tab;
use crate::editor::{Anchor, EditorMode, MarkdownEditor};
use crate::i18n::t;

/// Os bytes a gravar e a extensão. PNG e os demais formatos entram como
/// vieram; só o BMP do Windows vira PNG, que o editor sabe mostrar.
pub fn image_file(image: &Image) -> Result<(Vec<u8>, &'static str), FsError> {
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

/// Se a extensão é a de uma imagem, sem ler o arquivo.
pub fn is_image_file(file: &Path) -> bool {
    is_image(file.extension().and_then(|ext| ext.to_str()))
}

/// Onde entra o que fica pronto depois de pedido: a nota pode ter mudado, sido
/// fechada ou ter ficado em outro vault.
pub struct Place<'a> {
    pub vault: &'a Path,
    pub mode: VaultMode,
    pub note: &'a VaultPath,
    /// A posição, no editor daquela nota; `None` se ele já não existe.
    pub anchor: Option<&'a Anchor>,
}

/// Um anexo que fica pronto depois de pedido. Sem a posição, vai para o fim.
pub struct Deferred<'a> {
    pub place: Place<'a>,
    /// Sem a extensão. É também o nome da nota criada se a outra sumiu.
    pub name: &'a str,
    pub extension: &'a str,
    pub bytes: &'a [u8],
}

/// Onde o que ficou pronto entrou.
pub struct Attached {
    pub note: VaultPath,
    /// Uma posição logo depois dele, para mostrar.
    pub after: usize,
}

/// Cria o arquivo na pasta de anexos da `note`, sem sobrescrever.
fn create_attachment(
    fs: &VaultFs,
    config: &VaultConfig,
    mode: VaultMode,
    note: &VaultPath,
    (base, extension): (&str, &str),
    bytes: &[u8],
) -> Result<VaultPath, FsError> {
    // No modo avulso só há a pasta da nota.
    let location = if mode.is_standalone() {
        AttachmentLocation::VaultRoot
    } else {
        config.attachment_location
    };
    let place = |name: &str| {
        let file = format!("{name}.{extension}");
        attachment_path(note, &file, location, &config.attachment_folder)
            .ok_or(FsError::NameInvalid)
    };
    let folder = place(base)?.parent();
    let name = fs.free_name(folder.as_ref(), base, &format!(".{extension}"));
    fs.create_file(&place(&name)?, bytes)
}

/// Apaga o anexo que acabou de ser criado e nenhuma nota recebeu.
fn undo_attachment(fs: &VaultFs, path: &VaultPath) {
    if let Ok(file) = fs.absolute(path) {
        let _ = std::fs::remove_file(file);
    }
}

/// O texto que embute em `note` o arquivo `path`.
fn embed_of(data: &IndexData, config: &VaultConfig, note: &VaultPath, path: &VaultPath) -> String {
    // Sem texto alternativo: `![](caminho)`; o wikilink não leva alias.
    let alias = (config.link_style == LinkStyle::Markdown).then_some("");
    format!("!{}", link_to(data, config, note, path, None, alias))
}

/// Onde a linha posta por [`with_line`] deixou o que interessa.
#[derive(Default)]
struct Placed {
    text: String,
    /// Onde ela entrou no texto de antes, e com quantos bytes.
    at: usize,
    added: usize,
    /// Uma posição depois da linha em que dá para pôr o cursor sem abrir o
    /// texto cru dela.
    after: usize,
    /// Para onde vai quem estava com o cursor em `at`.
    cursor: usize,
}

impl Placed {
    /// A seleção que era `selected` no texto de antes. A que só encosta no
    /// ponto não passa a cobrir a linha nova.
    fn selection(&self, selected: Range<usize>) -> Range<usize> {
        if selected == (self.at..self.at) {
            return self.cursor..self.cursor;
        }
        let shifted = |position, past| position + if past { self.added } else { 0 };
        shifted(selected.start, selected.start >= self.at)
            ..shifted(selected.end, selected.end > self.at)
    }
}

/// `text` com `line`, de uma linha ou mais, em `at` (sem posição, no fim),
/// sozinha num parágrafo: só assim um embed é desenhado.
fn with_line(text: &str, at: Option<usize>, line: &str) -> Placed {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let line = &line.replace('\n', eol);
    let mut at = at.unwrap_or(text.len()).min(text.len());
    while !text.is_char_boundary(at) || (text[..at].ends_with('\r') && text[at..].starts_with('\n'))
    {
        at -= 1;
    }
    at = free_line(text, at);
    let (before, rest) = text.split_at(at);
    let blank = eol.repeat(2);
    let (lead, tail) = match before.strip_suffix('\n') {
        // No começo de uma linha, o que estava nela desce inteiro.
        Some(above) => {
            let last = above.rsplit('\n').next().unwrap_or_default();
            let lead = if last.trim().is_empty() { "" } else { eol };
            (lead, blank.as_str())
        }
        None if before.is_empty() => ("", blank.as_str()),
        None => (blank.as_str(), after_line(rest, eol)),
    };
    let end = at + lead.len() + line.len();
    let after = end + tail.len().max(eol.len());
    let starts_line = before.is_empty() || before.ends_with('\n');
    Placed {
        text: format!("{before}{lead}{line}{tail}{rest}"),
        at,
        added: lead.len() + line.len() + tail.len(),
        after,
        cursor: if starts_line { after } else { at },
    }
}

/// O que falta entre uma linha posta no fim de outra e o `rest`.
fn after_line<'a>(rest: &str, eol: &'a str) -> &'a str {
    let Some(below) = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
    else {
        return eol;
    };
    // A linha de baixo já em branco separa sozinha.
    if below
        .lines()
        .next()
        .is_none_or(|next| next.trim().is_empty())
    {
        ""
    } else {
        eol
    }
}

/// Onde acaba a linha em que `text` embute `file`; de várias, a mais perto de
/// `near`. Do caminho, vale o que o link diz: a nota pode ser de um vault que
/// não está aberto, sem índice.
fn line_embedding(text: &str, file: &VaultPath, near: Option<usize>) -> Option<usize> {
    let path = file.as_str().to_lowercase();
    let named = |target: &str| {
        let target = target.trim().replace('\\', "/").to_lowercase();
        let folder = path.strip_suffix(target.trim_start_matches(['.', '/']));
        folder.is_some_and(|folder| folder.is_empty() || folder.ends_with('/'))
    };
    let links = extract(text).links;
    let embeds = links.iter().filter(|one| one.embed && named(&one.target));
    let lines = embeds.map(|one| {
        let rest = &text[one.range.end..];
        let end = one.range.end + rest.find(['\r', '\n']).unwrap_or(rest.len());
        (one.range.start, end)
    });
    let gap = |(start, end): &(usize, usize)| {
        let away = |near: usize| start.saturating_sub(near).max(near.saturating_sub(*end));
        near.map_or(0, away)
    };
    lines.min_by_key(gap).map(|(_, end)| end)
}

/// Uma nota só para o anexo, ao lado de onde estaria a que sumiu.
fn note_of_its_own(fs: &VaultFs, item: &Deferred, embed: &str) -> Result<Attached, FsError> {
    let folder = item.place.note.parent();
    let name = fs.free_name(folder.as_ref(), item.name, ".md");
    let path = fs.note_path(folder.as_ref(), &name)?;
    let placed = with_line("", None, embed);
    let note = fs.create_note_at(&path, &placed.text)?;
    let after = placed.after;
    Ok(Attached { note, after })
}

/// Como [`Workspace::attach`], direto no disco, para um vault que não está
/// aberto.
pub fn attach_to_disk(item: &Deferred) -> Result<Attached, FsError> {
    let Place { mode, note, .. } = item.place;
    let fs = VaultFs::open_as(item.place.vault, mode)?;
    let config = saved_config(fs.root());
    let file = (item.name, item.extension);
    let path = create_attachment(&fs, &config, mode, note, file, item.bytes)?;
    // Sem o índice daquele vault, o link sai com o caminho inteiro.
    let embed = embed_of(&IndexData::default(), &config, note, &path);
    let attached = match put_on_disk(&fs, note, &embed, |_| None) {
        Err(FsError::NotFound | FsError::NotUtf8) => note_of_its_own(&fs, item, &embed),
        written => written,
    };
    attached.inspect_err(|_| undo_attachment(&fs, &path))
}

/// Como [`Workspace::insert_below`], direto no disco, para um vault que não
/// está aberto.
pub fn insert_below_on_disk(
    place: &Place,
    file: &VaultPath,
    text: &str,
) -> Result<Attached, FsError> {
    let fs = VaultFs::open_as(place.vault, place.mode)?;
    let below = |note: &str| line_embedding(note, file, None);
    below(&fs.read(place.note)?.content).ok_or(FsError::NotFound)?;
    put_on_disk(&fs, place.note, text, below)
}

/// Põe `line` na `note` onde `at` diz; sem posição, no fim.
fn put_on_disk(
    fs: &VaultFs,
    note: &VaultPath,
    line: &str,
    at: impl Fn(&str) -> Option<usize>,
) -> Result<Attached, FsError> {
    let found = fs.read(note)?;
    let placed = with_line(&found.content, at(&found.content), line);
    fs.write(note, &placed.text, &found.stamp)?;
    Ok(Attached {
        note: note.clone(),
        after: placed.after,
    })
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
        let stored = image_file(image).and_then(|(bytes, extension)| {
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

    /// O anexo que ficou pronto: entra onde a posição está agora, numa edição
    /// que o Ctrl+Z desfaz sem apagar o arquivo; com a nota fechada ou
    /// recarregada, no fim dela; sem a nota, numa nova.
    pub fn attach(
        &mut self,
        item: &Deferred,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Attached, FsError> {
        let Some(fs) = self.fs(cx).filter(|fs| fs.root() == item.place.vault) else {
            return attach_to_disk(item);
        };
        let note = self.note_now(&item.place, window, cx);
        let config = self.store.read(cx).config().clone();
        let file = (item.name, item.extension);
        let path = create_attachment(&fs, &config, item.place.mode, &note, file, item.bytes)?;
        self.attachment_created(&path, cx);
        let embed = embed_of(&self.index.read(cx).data(), &config, &note, &path);
        match self.put_line(note, item.place.anchor, &embed, |_, at| at, window, cx) {
            Err(FsError::NotFound | FsError::Conflict | FsError::NotUtf8) => {
                let made = note_of_its_own(&fs, item, &embed)
                    .inspect_err(|_| undo_attachment(&fs, &path))?;
                self.index
                    .update(cx, |index, cx| index.note_saved(&made.note, &embed, cx));
                self.refresh_tree(cx);
                Ok(made)
            }
            Err(error) => {
                undo_attachment(&fs, &path);
                self.refresh_tree(cx);
                Err(error)
            }
            attached => attached,
        }
    }

    /// Põe `text` logo abaixo da linha que embute `file` na nota: de várias, a
    /// mais perto da posição ou, com a nota fechada ou recarregada, a primeira.
    /// É uma edição só, que o Ctrl+Z desfaz. Se a nota sumiu, ou nela não há
    /// mais o `file`, nada muda: ele pode ter ido para outra.
    pub fn insert_below(
        &mut self,
        place: &Place,
        file: &VaultPath,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Attached, FsError> {
        if self.fs(cx).is_none_or(|fs| fs.root() != place.vault) {
            return insert_below_on_disk(place, file, text);
        }
        let note = self.note_now(place, window, cx);
        let below = |note: &str, at| line_embedding(note, file, at);
        below(&self.read_note(&note, cx)?, None).ok_or(FsError::NotFound)?;
        self.put_line(note, place.anchor, text, below, window, cx)
    }

    /// Mostra `file`, embutido na nota de `place`.
    pub fn show_embed(
        &mut self,
        place: &Place,
        file: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.fs(cx).is_none_or(|fs| fs.root() != place.vault) {
            let note = Some(place.note.clone());
            return self.switch_vault(place.vault.to_owned(), place.mode, note, window, cx);
        }
        let anchored = place.anchor.and_then(|anchor| self.anchored(anchor, cx));
        let (note, at) = match anchored {
            Some((note, _, at)) => (note, Some(at)),
            None => (place.note.clone(), None),
        };
        self.open_at(&note, None, window, cx);
        let Some(open) = self.active_note().filter(|open| open.path == note) else {
            return;
        };
        let text = open.document.text();
        let Some(at) = self.embed_end(file, place.anchor, cx).or(at) else {
            return;
        };
        // Na linha dele, o cursor mostraria o `![[…]]` no lugar do que ele
        // desenha: fica na de baixo ou, se não há, na de cima.
        let below = text
            .get(at..)
            .and_then(|rest| Some(at + rest.find('\n')? + 1));
        let beside = below.or_else(|| text.get(..at)?.rfind('\n')).unwrap_or(at);
        let editor = open.view.read(cx).editor().clone();
        self.reveal_in_active(at..at, window, cx);
        editor.update(cx, |editor, cx| editor.select(beside..beside, cx));
    }

    /// Onde acaba, na nota em foco, a linha que embute `file`; de várias, a mais
    /// perto de `anchor`.
    pub fn embed_end(&self, file: &VaultPath, anchor: Option<&Anchor>, cx: &App) -> Option<usize> {
        let open = self.active_note()?;
        let near = anchor.and_then(|anchor| open.view.read(cx).editor().read(cx).anchored(anchor));
        line_embedding(open.document.text(), file, near)
    }

    /// A nota de `place` como ela está agora, já sabendo o que mudou no disco.
    fn note_now(
        &mut self,
        place: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> VaultPath {
        // A posição vale mais que o caminho: a nota pode ter sido renomeada.
        let anchored = place.anchor.and_then(|anchor| self.anchored(anchor, cx));
        let note = anchored.map_or_else(|| place.note.clone(), |(note, ..)| note);
        // A aba pode ainda não saber que o arquivo mudou ou sumiu.
        if let Some(id) = self.tab_showing(&note) {
            self.check_disk(id, window, cx);
        }
        note
    }

    /// Põe `line` na `note` onde `place` diz, sabendo onde `anchor` está, se ela
    /// ainda vale; sem posição, no fim. [`FsError::Conflict`] também se a nota mudou por fora bem na hora.
    fn put_line(
        &mut self,
        note: VaultPath,
        anchor: Option<&Anchor>,
        line: &str,
        place: impl Fn(&str, Option<usize>) -> Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Attached, FsError> {
        let anchored = anchor.and_then(|anchor| self.anchored(anchor, cx));
        let at = anchored.as_ref().map(|(.., at)| *at);
        let selected = anchored.map(|(_, editor, _)| {
            let selection = editor.read(cx).selection();
            (editor, selection)
        });
        let mut placed = Placed::default();
        let insert = |text: &str| {
            placed = with_line(text, place(text, at), line);
            std::mem::take(&mut placed.text)
        };
        let edited = match self.edit_note(&note, insert, window, cx) {
            // Uma gravação que falha deixa a mudança no editor: ela entrou.
            edited @ (Ok(()) | Err(FsError::Io)) => edited,
            Err(error) => return Err(error),
        };
        let text = self.read_note(&note, cx)?;
        // Linha a linha: a nota pode terminar as dela de outro jeito.
        if !line.lines().all(|line| text.contains(line)) {
            return Err(edited.err().unwrap_or(FsError::Conflict));
        }
        // A troca de linhas não sabe para onde vai quem seguiu escrevendo na
        // linha que foi partida.
        if let Some((editor, selection)) = selected
            && anchor.is_some_and(|anchor| editor.read(cx).anchored(anchor).is_some())
        {
            let selection = placed.selection(selection);
            editor.update(cx, |editor, cx| editor.select(selection, cx));
        }
        Ok(Attached {
            note,
            after: placed.after,
        })
    }

    /// A aba cujo editor tomou `anchor`: a nota, o editor e a posição agora.
    fn anchored(
        &self,
        anchor: &Anchor,
        cx: &App,
    ) -> Option<(VaultPath, Entity<MarkdownEditor>, usize)> {
        self.panes.iter().filter_map(Tab::note).find_map(|note| {
            let editor = note.view.read(cx).editor().clone();
            let at = editor.read(cx).anchored(anchor)?;
            Some((note.path.clone(), editor, at))
        })
    }

    fn attachment_created(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        self.refresh_tree(cx);
        self.index
            .update(cx, |index, cx| index.note_saved(path, "", cx));
    }

    /// Grava `bytes` na pasta de anexos da nota de `view`, para uma vista que
    /// guarda o anexo sem um embed no texto.
    pub fn store_file(
        &mut self,
        view: &Entity<NoteView>,
        file: (&str, &str),
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<VaultPath, FsError> {
        let note = self.panes.iter().filter_map(Tab::note);
        let note = note
            .filter(|one| one.view == *view)
            .map(|one| one.path.clone())
            .next()
            .ok_or(FsError::NotFound)?;
        self.create_for(&note, file, bytes, cx)
    }

    fn create_for(
        &mut self,
        note: &VaultPath,
        file: (&str, &str),
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) -> Result<VaultPath, FsError> {
        let fs = self.fs(cx).ok_or(FsError::NotFound)?;
        let config = self.store.read(cx).config().clone();
        let mode = self.vault.read(cx).mode;
        let path = create_attachment(&fs, &config, mode, note, file, bytes)?;
        self.attachment_created(&path, cx);
        Ok(path)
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
        let (view, note) = self
            .note_mut(id)
            .map(|open| (open.view.clone(), open.path.clone()))
            .ok_or(FsError::NotFound)?;
        let path = self.create_for(&note, (base, extension), bytes, cx)?;
        let config = self.store.read(cx).config().clone();
        let embed = embed_of(&self.index.read(cx).data(), &config, &note, &path);
        Ok((view, embed))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Deferred, FsError, Place, VaultMode, VaultPath, attach_to_disk, insert_below_on_disk,
        with_line,
    };

    /// O texto, e o que vem depois do cursor de quem estava em `at`.
    fn put(text: &str, at: usize) -> (String, String) {
        let placed = with_line(text, Some(at), "![[a]]");
        let rest = placed.text[placed.cursor..].to_owned();
        (placed.text, rest)
    }

    fn is(text: &str, rest: &str) -> (String, String) {
        (text.to_owned(), rest.to_owned())
    }

    #[test]
    fn the_embed_is_a_paragraph_of_its_own() {
        // No fim de uma linha o cursor fica onde estava.
        assert_eq!(put("um", 2), is("um\n\n![[a]]\n", "\n\n![[a]]\n"));
        let kept = "um\n\n![[a]]\n\ndois";
        assert_eq!(put("um\n\ndois", 2), is(kept, &kept[2..]));
        assert_eq!(put("um\ndois", 2), is(kept, &kept[2..]));
        // No meio de uma frase, a linha entra depois dela.
        assert_eq!(put("um dois", 2).0, "um dois\n\n![[a]]\n");
        // No começo de uma linha ele desce com o que estava nela.
        assert_eq!(put("", 0), is("![[a]]\n\n", ""));
        assert_eq!(put("um\n", 3), is("um\n\n![[a]]\n\n", ""));
        assert_eq!(put("um\ndois", 3), is(kept, "dois"));
        assert_eq!(
            put("um\n\n\n\ndois", 4),
            is("um\n\n![[a]]\n\n\n\ndois", "\n\ndois")
        );
    }

    #[test]
    fn a_block_is_not_split() {
        let placed = |text: &str, at| with_line(text, Some(at), "![[a]]").text;
        let note = "---\nestado: aberto\n---\n# Nota\n";
        let kept = "---\nestado: aberto\n---\n\n![[a]]\n\n# Nota\n";
        for at in [0, 10, "---\nestado: aberto\n---".len()] {
            assert_eq!(placed(note, at), kept, "{at}");
        }
        let code = "um\n\n```rust\nlet a = 1;\n```\n\nfim\n";
        let kept = "um\n\n```rust\nlet a = 1;\n```\n\n![[a]]\n\nfim\n";
        assert_eq!(placed(code, code.find("let").unwrap() + 3), kept);
        let table = "| a |\n|---|\n| b |\n";
        assert_eq!(placed(table, 9), "| a |\n|---|\n| b |\n\n![[a]]\n");
        // Antes do bloco, a linha entra antes dele.
        assert_eq!(placed("```\nx\n```\n", 0), "![[a]]\n\n```\nx\n```\n");
    }

    #[test]
    fn a_note_that_cannot_be_written_leaves_no_attachment() {
        let dir = tempfile::tempdir().unwrap();
        // Uma pasta no lugar da nota: não dá para ler nem escrever.
        std::fs::create_dir(dir.path().join("a.md")).unwrap();
        let note = VaultPath::new("a.md").unwrap();
        let item = Deferred {
            place: closed(dir.path(), &note),
            name: "som",
            extension: "flac",
            bytes: b"som",
        };
        assert!(attach_to_disk(&item).is_err());
        assert!(!dir.path().join("som.flac").exists());
    }

    /// A `note` de um vault que não está aberto.
    fn closed<'a>(vault: &'a std::path::Path, note: &'a VaultPath) -> Place<'a> {
        Place {
            vault,
            mode: VaultMode::Normal,
            note,
            anchor: None,
        }
    }

    #[test]
    fn a_text_goes_below_the_line_that_embeds_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let (note, sound) = ("a.md", "sons/A b.flac");
        let [note, sound] = [note, sound].map(|path| VaultPath::new(path).unwrap());
        let put = |text: &str| {
            std::fs::write(dir.path().join("a.md"), text).unwrap();
            insert_below_on_disk(&closed(dir.path(), &note), &sound, "um\n\ndois").unwrap();
            std::fs::read_to_string(dir.path().join("a.md")).unwrap()
        };
        assert_eq!(
            put("# N\n\nver [[a b.flac]]\n\n![[a b.flac|Ata]]\n\nfim\n"),
            "# N\n\nver [[a b.flac]]\n\n![[a b.flac|Ata]]\n\num\n\ndois\n\nfim\n"
        );
        assert_eq!(
            put("![](sons/A%20b.flac)\r\nfim\r\n"),
            "![](sons/A%20b.flac)\r\n\r\num\r\n\r\ndois\r\n\r\nfim\r\n"
        );
        // Sem o embed, pode ser outra nota no mesmo caminho.
        std::fs::write(dir.path().join("a.md"), "fim").unwrap();
        let other = insert_below_on_disk(&closed(dir.path(), &note), &sound, "um");
        assert!(matches!(other, Err(FsError::NotFound)));
        assert_eq!(std::fs::read(dir.path().join("a.md")).unwrap(), b"fim");

        std::fs::remove_file(dir.path().join("a.md")).unwrap();
        let gone = insert_below_on_disk(&closed(dir.path(), &note), &sound, "um");
        assert!(matches!(gone, Err(FsError::NotFound)));
        assert!(!dir.path().join("a.md").exists());
    }

    #[test]
    fn the_selection_stays_on_its_text() {
        let placed = with_line("um\ne meio", Some(2), "![[a]]");
        assert_eq!(placed.text, "um\n\n![[a]]\n\ne meio");
        let added = "\n\n![[a]]\n".len();
        assert_eq!(placed.selection(2..2), 2..2);
        assert_eq!(placed.selection(9..9), 9 + added..9 + added);
        assert_eq!(placed.selection(0..2), 0..2);
        assert_eq!(placed.selection(2..4), 2 + added..4 + added);
        assert_eq!(placed.selection(1..4), 1..4 + added);
    }

    #[test]
    fn line_endings_are_kept_and_no_character_is_split() {
        let placed = with_line("um\r\nfim", Some(3), "![[a]]");
        assert_eq!(placed.text, "um\r\n\r\n![[a]]\r\n\r\nfim");
        assert_eq!(&placed.text[placed.after..], "\r\nfim");
        assert_eq!(with_line("é", Some(1), "![[a]]").text, "![[a]]\n\né");
        assert_eq!(with_line("um", None, "![[a]]").text, "um\n\n![[a]]\n");
    }
}
