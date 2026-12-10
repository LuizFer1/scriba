//! A vista de uma nota numa aba: o editor de [`crate::editor`] e o que a janela
//! precisa saber dele. É a única costura entre as duas partes.

use std::ops::Range;

use gpui_kit::*;

use crate::editor::{
    EditorAppearance, EditorLabels, EditorMode, Format, MarkdownEditor, MarkdownEditorEvent,
};
use crate::i18n::t;
use crate::settings;

/// Modos do editor (D12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteMode {
    #[default]
    Live,
    Source,
    Reading,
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
}

/// Palavras de um texto: trechos separados por espaço com alguma letra ou número.
pub fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

/// Linha e coluna de `offset` em `text`, a partir de 1.
fn position(text: &str, offset: usize) -> (u32, u32) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
    (line as u32, column as u32)
}

/// As preferências do usuário na forma que o editor pede (D21).
fn editor_appearance(chosen: &settings::EditorAppearance) -> EditorAppearance {
    EditorAppearance {
        font_family: chosen.text_font.clone().map(SharedString::from),
        mono_font_family: chosen.code_font.clone().map(SharedString::from),
        font_size: px(chosen.font_size),
        line_height: chosen.line_height,
        max_line_width: Some(px(chosen.max_line_width)),
    }
}

pub struct NoteView {
    editor: Entity<MarkdownEditor>,
    mode: NoteMode,
    cursor: usize,
    position: (u32, u32),
    _subscriptions: [Subscription; 2],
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
        cx: &mut Context<Self>,
    ) -> Self {
        let text = text.to_owned();
        let editor = cx.new(|cx| {
            let mut editor = MarkdownEditor::new(text, cx);
            editor.set_mode(mode.editor(), cx);
            editor.set_appearance(editor_appearance(&appearance), cx);
            editor.set_labels(editor_labels(), cx);
            editor.set_today(today(), cx);
            editor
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
                    // Chega também como `Changed`.
                    _ => return,
                }
                cx.notify();
            }),
            // O editor avisa a cada piscar do cursor; só o movimento interessa.
            cx.observe(&editor, |this: &mut Self, editor, cx| {
                let editor = editor.read(cx);
                if editor.cursor() != this.cursor {
                    this.cursor = editor.cursor();
                    this.position = position(editor.text(), this.cursor);
                    cx.emit(NoteViewEvent::CursorMoved);
                }
            }),
        ];
        Self {
            editor,
            mode,
            cursor: 0,
            position: (1, 1),
            _subscriptions: subscriptions,
        }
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
        self.editor.update(cx, |editor, cx| {
            editor.set_appearance(editor_appearance(&appearance), cx);
            // O idioma é uma das configurações que mudam por aqui.
            editor.set_labels(editor_labels(), cx);
        });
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
            editor.replace_text_in_range(None, text, window, cx)
        });
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.editor.focus_handle(cx).focus(window, cx);
    }
}

impl Render for NoteView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{NoteMode, count_words, position};

    #[test]
    fn words_are_counted_ignoring_markup_symbols() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("# Título\n\n- [ ] ação número 2"), 4);
        assert_eq!(count_words("**negrito** — e   ç"), 3);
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
