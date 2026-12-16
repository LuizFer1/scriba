//! A vista de uma nota numa aba: o editor de [`crate::editor`] e o que a janela
//! precisa saber dele. É a única costura entre as duas partes.

use std::ops::Range;

use gpui_kit::*;

use super::file_tree::DraggedEntry;
use super::inline_title::{InlineTitle, InlineTitleEvent};
use crate::editor::{
    EditorAppearance, EditorLabels, EditorMode, EditorOptions, Format, MarkdownEditor,
    MarkdownEditorEvent, PropertiesDisplay,
};
use crate::i18n::t;
use crate::settings;
use scriba_core::frontmatter::PropertyType;
use scriba_core::preview::CalloutKind;
use scriba_core::text_stats;
use scriba_core::vault::VaultPath;

/// Modos do editor (D12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteMode {
    #[default]
    Live,
    Source,
    Reading,
}

impl From<settings::DefaultMode> for NoteMode {
    fn from(mode: settings::DefaultMode) -> Self {
        match mode {
            settings::DefaultMode::Live => NoteMode::Live,
            settings::DefaultMode::Source => NoteMode::Source,
            settings::DefaultMode::Reading => NoteMode::Reading,
        }
    }
}

impl NoteMode {
    pub const ALL: [NoteMode; 3] = [NoteMode::Live, NoteMode::Source, NoteMode::Reading];

    pub fn next(self) -> NoteMode {
        match self {
            NoteMode::Live => NoteMode::Source,
            NoteMode::Source => NoteMode::Reading,
            NoteMode::Reading => NoteMode::Live,
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            NoteMode::Live => "mode.live",
            NoteMode::Source => "mode.source",
            NoteMode::Reading => "mode.reading",
        }
    }

    fn editor(self) -> EditorMode {
        match self {
            NoteMode::Live => EditorMode::LivePreview,
            NoteMode::Source => EditorMode::Source,
            NoteMode::Reading => EditorMode::Reading,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteViewEvent {
    /// O usuário mudou o texto.
    Changed,
    CursorMoved,
    /// Clique num link; `wiki` para `[[…]]`. `target` é como está escrito.
    Link {
        target: String,
        wiki: bool,
    },
    /// Um item da lista de `[[` com chave foi aceito.
    Completed {
        key: String,
    },
    /// O ponteiro entrou num link interno; a prévia espera e decide.
    LinkHovered {
        target: String,
        wiki: bool,
        origin: Option<VaultPath>,
        anchor: Bounds<Pixels>,
    },
    /// O ponteiro saiu do link.
    HoverEnded,
    /// As dobras mudaram; o valor são as linhas dobradas.
    FoldsChanged(Vec<usize>),
    /// O editor pediu para registrar o tipo de uma propriedade.
    PropertyTypeChanged {
        key: String,
        ty: Option<PropertyType>,
    },
    /// O título dentro da nota foi confirmado com este nome.
    TitleSubmitted(String),
    /// Uma imagem foi colada.
    ImagePasted(Image),
    /// Algo foi solto sobre o texto, em `at`.
    Dropped {
        at: usize,
        item: Dropped,
    },
}

/// O que se solta numa nota: um item da árvore ou arquivos de fora do vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dropped {
    Entry { path: VaultPath, is_dir: bool },
    External(Vec<std::path::PathBuf>),
}

/// Linha e coluna de `offset` em `text`, a partir de 1.
fn position(text: &str, offset: usize) -> (u32, u32) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line as u32, column as u32)
}

/// As preferências do usuário na forma que o editor pede (D21).
fn editor_appearance(chosen: &settings::EditorAppearance, zoom: f32) -> EditorAppearance {
    EditorAppearance {
        font_family: chosen.text_font.clone().map(SharedString::from),
        mono_font_family: chosen.code_font.clone().map(SharedString::from),
        font_size: px(chosen.font_size * zoom),
        line_height: chosen.line_height,
        max_line_width: Some(px(chosen.max_line_width * zoom)),
    }
}

fn editor_options(chosen: &settings::EditorAppearance) -> EditorOptions {
    EditorOptions {
        line_numbers: chosen.line_numbers,
        auto_pair: chosen.auto_pair,
        indent_spaces: (chosen.indent_with == settings::IndentWith::Spaces)
            .then_some(chosen.indent_size as usize),
        properties: match chosen.properties {
            settings::PropertiesView::Visible => PropertiesDisplay::Visible,
            settings::PropertiesView::Hidden => PropertiesDisplay::Hidden,
            settings::PropertiesView::Source => PropertiesDisplay::Source,
        },
    }
}

/// Um editor com o modo, a aparência e os textos do aplicativo.
/// Aparência, idioma e data de hoje do editor, no estado atual das opções.
pub(super) fn configure_editor(
    editor: &mut MarkdownEditor,
    appearance: &settings::EditorAppearance,
    zoom: f32,
    cx: &mut Context<MarkdownEditor>,
) {
    editor.set_appearance(editor_appearance(appearance, zoom), cx);
    editor.set_options(editor_options(appearance), cx);
    editor.set_labels(editor_labels(), cx);
    editor.set_today(today(), cx);
}

pub(super) fn new_editor(
    text: &str,
    mode: NoteMode,
    appearance: &settings::EditorAppearance,
    cx: &mut App,
) -> Entity<MarkdownEditor> {
    let text = text.to_owned();
    let zoom = crate::app::settings(cx).appearance.zoom;
    cx.new(|cx| {
        let mut editor = MarkdownEditor::new(text, cx);
        editor.set_mode(mode.editor(), cx);
        configure_editor(&mut editor, appearance, zoom, cx);
        editor
    })
}

/// Contagens da nota, refeitas só quando o texto ou a seleção mudam.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NoteStats {
    pub words: usize,
    /// Palavras e caracteres do trecho selecionado, se houver.
    pub selection: Option<(usize, usize)>,
    /// Revisão do editor e trecho selecionado a que as contagens se referem.
    revision: Option<u64>,
    range: Option<Range<usize>>,
}

impl NoteStats {
    /// Põe as contagens em dia; devolve se refez (palavras, seleção).
    /// Mover o cursor sem selecionar não refaz nada.
    fn update(&mut self, text: &str, revision: u64, selection: Range<usize>) -> (bool, bool) {
        let range = Some(selection).filter(|range| !range.is_empty());
        let new_text = self.revision != Some(revision);
        let new_range = new_text || range != self.range;
        if new_text {
            self.words = text_stats::words(text);
            self.revision = Some(revision);
        }
        if new_range {
            self.selection = range
                .clone()
                .and_then(|range| text.get(range))
                .map(|part| (text_stats::words(part), text_stats::chars(part)));
            self.range = range;
        }
        (new_text, new_range)
    }
}

pub struct NoteView {
    editor: Entity<MarkdownEditor>,
    mode: NoteMode,
    cursor: usize,
    position: (u32, u32),
    stats: NoteStats,
    title: Entity<InlineTitle>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<NoteViewEvent> for NoteView {}

/// Os textos do editor no idioma atual.
fn editor_labels() -> EditorLabels {
    EditorLabels {
        due: t("editor.due"),
        scheduled: t("editor.scheduled"),
        start: t("editor.start"),
        created: t("editor.created"),
        completion: t("editor.completion"),
        cancelled: t("editor.cancelled"),
        repeat: t("editor.repeat"),
        priority: t("editor.priority"),
        id: t("editor.id"),
        depends_on: t("editor.depends_on"),
        on_completion: t("editor.on_completion"),
        priority_lowest: t("editor.priority_lowest"),
        priority_low: t("editor.priority_low"),
        priority_medium: t("editor.priority_medium"),
        priority_high: t("editor.priority_high"),
        priority_highest: t("editor.priority_highest"),
        find: t("editor.find"),
        replace: t("editor.replace"),
        previous: t("editor.previous"),
        next: t("editor.next"),
        match_case: t("editor.match_case"),
        replace_one: t("editor.replace_one"),
        replace_all: t("editor.replace_all"),
        close: t("editor.close"),
        missing_link: t("link.missing_tooltip"),
        copy: t("editor.copy"),
        copied: t("editor.copied"),
        callouts: CalloutKind::ALL.map(|kind| t(&["callout.", kind.name()].concat())),
        source_only: t("property.source_only"),
        menu: ["rename", "remove", "type", "add"].map(|key| t(&["property.menu.", key].concat())),
        types: ["text", "list", "number", "checkbox", "date", "datetime"]
            .map(|key| t(&["property.type.", key].concat())),
        invalid: [
            t("property.invalid.text"),
            t("property.invalid.number"),
            t("property.invalid.checkbox"),
            t("property.invalid.date"),
            t("property.invalid.datetime"),
        ],
    }
}

fn today() -> String {
    jiff::Zoned::now().date().to_string()
}

impl NoteView {
    pub fn new(
        text: &str,
        mode: NoteMode,
        appearance: settings::EditorAppearance,
        stem: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let editor = new_editor(text, mode, &appearance, cx);
        let title = cx.new(|cx| InlineTitle::new(stem, window, cx));
        editor.update(cx, |editor, cx| {
            editor.set_header(appearance.inline_title.then(|| title.clone().into()), cx)
        });
        let subscriptions = [
            cx.subscribe(&editor, |_, _, event: &MarkdownEditorEvent, cx| {
                match event {
                    MarkdownEditorEvent::Changed => cx.emit(NoteViewEvent::Changed),
                    MarkdownEditorEvent::LinkClicked(target) => cx.emit(NoteViewEvent::Link {
                        target: target.clone(),
                        wiki: false,
                    }),
                    MarkdownEditorEvent::WikiLinkClicked(target) => cx.emit(NoteViewEvent::Link {
                        target: target.clone(),
                        wiki: true,
                    }),
                    MarkdownEditorEvent::CompletionAccepted { key } => {
                        cx.emit(NoteViewEvent::Completed {
                            key: key.to_string(),
                        })
                    }
                    MarkdownEditorEvent::LinkHovered {
                        target,
                        wiki,
                        origin,
                        anchor,
                    } => cx.emit(NoteViewEvent::LinkHovered {
                        target: target.clone(),
                        wiki: *wiki,
                        origin: origin.clone(),
                        anchor: *anchor,
                    }),
                    MarkdownEditorEvent::HoverEnded => cx.emit(NoteViewEvent::HoverEnded),
                    MarkdownEditorEvent::ImagePasted(image) => {
                        cx.emit(NoteViewEvent::ImagePasted(image.clone()))
                    }
                    MarkdownEditorEvent::FoldsChanged(lines) => {
                        cx.emit(NoteViewEvent::FoldsChanged(lines.clone()))
                    }
                    MarkdownEditorEvent::PropertyTypeChanged { key, ty } => {
                        cx.emit(NoteViewEvent::PropertyTypeChanged {
                            key: key.clone(),
                            ty: *ty,
                        })
                    }
                    // Chega também como `Changed`.
                    _ => return,
                }
                cx.notify();
            }),
            cx.subscribe(&title, |_, _, InlineTitleEvent::Submit(name), cx| {
                cx.emit(NoteViewEvent::TitleSubmitted(name.clone()))
            }),
            // O editor avisa a cada piscar do cursor; só o movimento interessa.
            cx.observe(&editor, |this: &mut Self, editor, cx| {
                let editor = editor.read(cx);
                this.stats
                    .update(editor.text(), editor.revision(), editor.selection());
                if editor.cursor() != this.cursor {
                    this.cursor = editor.cursor();
                    this.position = position(editor.text(), this.cursor);
                    cx.emit(NoteViewEvent::CursorMoved);
                }
            }),
        ];
        let mut stats = NoteStats::default();
        {
            let editor = editor.read(cx);
            stats.update(editor.text(), editor.revision(), editor.selection());
        }
        Self {
            editor,
            mode,
            cursor: 0,
            position: (1, 1),
            stats,
            title,
            _subscriptions: subscriptions,
        }
    }

    /// Dobra de novo as linhas guardadas, sem avisar a mudança.
    pub fn restore_folds(&mut self, lines: &[usize], cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_folded_lines(lines, cx));
    }

    pub fn editor(&self) -> &Entity<MarkdownEditor> {
        &self.editor
    }

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text().to_owned()
    }

    /// Recarrega o texto sem emitir [`NoteViewEvent::Changed`].
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.to_owned();
        self.editor
            .update(cx, |editor, cx| editor.set_text(text, cx));
        cx.notify();
    }

    /// Troca o texto como uma edição do usuário, que o Ctrl+Z desfaz num passo
    /// só. Só as linhas que mudaram são substituídas e o cursor fica onde
    /// estava. Emite [`NoteViewEvent::Changed`] como qualquer edição.
    pub fn edit_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            let old = editor.text();
            if old == text {
                return;
            }
            let (range, new) = changed_lines(old, text);
            let utf16 = |at: usize| old[..at].encode_utf16().count();
            let utf16_range = utf16(range.start)..utf16(range.end);
            let end = range.start + new.len();
            let moved = |at: usize| {
                if at <= range.start {
                    at
                } else if at >= range.end {
                    at + end - range.end
                } else {
                    at.min(end)
                }
            };
            let selection = editor.selection();
            let selection = moved(selection.start)..moved(selection.end);
            // No modo de leitura o editor não aceita entrada; o histórico não
            // se perde ao trocar de modo.
            let mode = editor.mode();
            if mode == EditorMode::Reading {
                editor.set_mode(EditorMode::Source, cx);
            }
            // É a única edição com histórico que o editor expõe.
            editor.replace_text_in_range(Some(utf16_range), new, window, cx);
            editor.select(selection, cx);
            editor.set_mode(mode, cx);
        });
        cx.notify();
    }

    /// Insere um trecho que o Ctrl+Z não tira: o `id` de uma tarefa.
    pub fn insert_permanent(&mut self, at: usize, text: &str, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.insert_permanent(at, text, cx));
        cx.notify();
    }

    pub fn mode(&self) -> NoteMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: NoteMode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.editor
            .update(cx, |editor, cx| editor.set_mode(mode.editor(), cx));
        cx.notify();
    }

    pub fn set_appearance(
        &mut self,
        appearance: settings::EditorAppearance,
        cx: &mut Context<Self>,
    ) {
        let zoom = crate::app::settings(cx).appearance.zoom;
        let title = appearance.inline_title.then(|| self.title.clone().into());
        self.editor.update(cx, |editor, cx| {
            configure_editor(editor, &appearance, zoom, cx);
            editor.set_header(title, cx);
        });
    }

    pub fn title(&self) -> &Entity<InlineTitle> {
        &self.title
    }

    /// O nome do arquivo no título dentro da nota.
    pub fn set_title(&mut self, stem: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.title
            .update(cx, |title, cx| title.set_title(stem, window, cx));
    }

    /// Atualiza a data que decide quais prazos estão vencidos.
    pub fn refresh_today(&mut self, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.set_today(today(), cx));
    }

    /// Liga ou desliga uma formatação na seleção.
    pub fn format(&mut self, format: Format, cx: &mut Context<Self>) {
        self.editor
            .update(cx, |editor, cx| editor.format(format, cx));
    }

    /// Linha e coluna do cursor, a partir de 1. Não há cursor no modo Leitura.
    pub fn cursor(&self) -> Option<(u32, u32)> {
        (self.mode != NoteMode::Reading).then_some(self.position)
    }

    pub fn stats(&self) -> &NoteStats {
        &self.stats
    }

    /// Seleciona `range` e rola até ele (outline, busca, backlinks).
    pub fn reveal(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.scroll_to_offset(range.start, cx);
            editor.select(range, cx);
        });
    }

    /// Troca a seleção por `text`, como se tivesse sido digitado: entra no
    /// desfazer e emite [`NoteViewEvent::Changed`].
    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.editor.update(cx, |editor, cx| {
            editor.replace_text_in_range(None, text, window, cx);
            // Mover o cursor encerra o agrupamento: quem digita depois não
            // entra no mesmo passo do desfazer.
            let at = editor.cursor();
            editor.select(at..at, cx);
        });
    }

    /// Emite o item solto, na posição do texto sob o ponteiro.
    fn dropped(&mut self, position: Point<Pixels>, item: Dropped, cx: &mut Context<Self>) {
        if let Some(at) = self.editor.read(cx).offset_at(position) {
            cx.emit(NoteViewEvent::Dropped { at, item });
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.editor.focus_handle(cx).focus(window, cx);
    }
}

impl Render for NoteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .on_drop(cx.listener(|this, entry: &DraggedEntry, window, cx| {
                let item = Dropped::Entry {
                    path: entry.path.clone(),
                    is_dir: entry.is_dir,
                };
                this.dropped(window.mouse_position(), item, cx)
            }))
            .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
                let item = Dropped::External(files.paths().to_vec());
                this.dropped(window.mouse_position(), item, cx)
            }))
            .child(self.editor.clone())
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{NoteMode, NoteStats, position};

    #[test]
    fn the_selection_stats_ignore_comments_and_keep_accents() {
        let text = "ação %%oculto%% já\nfim";
        let mut stats = NoteStats::default();
        stats.update(text, 1, 0..text.find('\n').unwrap_or(0));
        assert_eq!(stats.words, 3);
        assert_eq!(stats.selection, Some((2, 9)));
        stats.update(text, 1, 3..3);
        assert_eq!(stats.selection, None);
        // Fora de uma fronteira de caractere: sem selecionar, sem estourar.
        stats.update(text, 1, 1..2);
        assert_eq!(stats.selection, None);
    }

    #[test]
    fn only_a_change_recounts() {
        let mut stats = NoteStats::default();
        assert_eq!(stats.update("um dois", 1, 0..0), (true, true));
        // Mover o cursor sem selecionar não reconta.
        assert_eq!(stats.update("um dois", 1, 3..3), (false, false));
        assert_eq!(stats.update("um dois", 1, 0..2), (false, true));
        assert_eq!(stats.update("um dois", 1, 0..2), (false, false));
        assert_eq!(stats.update("um dois", 1, 0..7), (false, true));
        // Texto novo refaz as palavras, e a seleção junto.
        assert_eq!(stats.update("um dois três", 2, 0..7), (true, true));
        assert_eq!(stats.words, 3);
    }

    #[test]
    fn the_modes_cycle() {
        let mut mode = NoteMode::default();
        for expected in [NoteMode::Source, NoteMode::Reading, NoteMode::Live] {
            mode = mode.next();
            assert_eq!(mode, expected);
        }
    }

    #[test]
    fn the_cursor_position_counts_characters_and_lines() {
        assert_eq!(position("", 0), (1, 1));
        assert_eq!(position("ação\r\ndois", 6), (1, 5));
        assert_eq!(position("ação\r\ndois", 10), (2, 3));
    }
}

/// As linhas de `old` a trocar e o que entra no lugar para chegar em `new`.
/// O trecho nunca é vazio (a não ser num texto vazio): assim a troca não se
/// junta, no desfazer, ao que foi digitado antes.
fn changed_lines<'a>(old: &str, new: &'a str) -> (std::ops::Range<usize>, &'a str) {
    let before: Vec<&str> = old.split_inclusive('\n').collect();
    let after: Vec<&str> = new.split_inclusive('\n').collect();
    let shortest = before.len().min(after.len());
    let mut head = before
        .iter()
        .zip(&after)
        .take_while(|(a, b)| a == b)
        .count();
    let mut tail = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(shortest - head)
        .take_while(|(a, b)| a == b)
        .count();
    // Nada sobrou fora das linhas iguais: leva uma delas junto.
    if head + tail == before.len() {
        match head.checked_sub(1) {
            Some(less) => head = less,
            None => tail = tail.saturating_sub(1),
        }
    }
    let size = |lines: &[&str]| lines.iter().map(|line| line.len()).sum::<usize>();
    let start = size(&before[..head]);
    let range = start..old.len() - size(&before[before.len() - tail..]);
    let new_end = new.len() - size(&after[after.len() - tail..]);
    (range, &new[start..new_end])
}

#[cfg(test)]
mod changed_lines_tests {
    use super::changed_lines;

    #[test]
    fn the_replacement_covers_whole_lines_and_is_never_empty() {
        for (old, new) in [
            ("a\nb\nc\n", "a\nB\nc\n"),
            ("a\nb\n", "a\nnova\nb\n"),
            ("b\n", "nova\nb\n"),
            ("a\n", "a\nfim\n"),
            ("a\nb\nc\n", "a\nc\n"),
            ("a\r\n- [ ] café\r\n", "a\r\n- [x] café ✅\r\n"),
            ("x\nx\n", "x\nx\nx\n"),
            ("sem fim", "sem fim\n"),
        ] {
            let (range, text) = changed_lines(old, new);
            assert!(!range.is_empty(), "{old:?} -> {new:?}");
            let mut result = old.to_owned();
            result.replace_range(range.clone(), text);
            assert_eq!(result, new, "{old:?}");
            assert!(range.start == 0 || old[..range.start].ends_with('\n'));
        }
    }
}
