//! A vista de uma nota numa aba.
//!
//! PROVISÓRIA: enquanto `crate::editor` não está pronto, o modo Leitura usa o
//! `TextView` do GPUI Kit e os modos Live preview e Fonte usam o editor de texto
//! puro. Esta é a única costura: para trocar, [`NoteView`] passa a guardar um
//! `Entity<MarkdownEditor>` e repassa estes métodos e [`NoteViewEvent`]. A
//! janela não sabe o que há por trás.

use gpui_kit::component::input::{Editor, EditorState, InputEvent, Position};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

use crate::settings::EditorAppearance;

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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoteViewEvent {
    /// O usuário mudou o texto.
    Changed,
    CursorMoved,
}

/// Palavras de um texto: trechos separados por espaço com alguma letra ou número.
pub fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(char::is_alphanumeric))
        .count()
}

pub struct NoteView {
    input: Entity<EditorState>,
    mode: NoteMode,
    appearance: EditorAppearance,
    cursor: Position,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<NoteViewEvent> for NoteView {}

impl NoteView {
    pub fn new(
        text: &str,
        mode: NoteMode,
        appearance: EditorAppearance,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let text = SharedString::from(text.to_owned());
        let input = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(true)
                .default_value(text)
        });
        let subscriptions = [
            cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.emit(NoteViewEvent::Changed);
                    cx.notify();
                }
            }),
            // O editor avisa a cada piscar do cursor; só o movimento interessa.
            cx.observe(&input, |this: &mut Self, input, cx| {
                let cursor = input.read(cx).cursor_position();
                if cursor != this.cursor {
                    this.cursor = cursor;
                    cx.emit(NoteViewEvent::CursorMoved);
                }
            }),
        ];
        Self {
            input,
            mode,
            appearance,
            cursor: Position::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn text(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    /// Recarrega o texto sem emitir [`NoteViewEvent::Changed`].
    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.to_owned();
        self.input
            .update(cx, |input, cx| input.set_value(text, window, cx));
        cx.notify();
    }

    pub fn mode(&self) -> NoteMode {
        self.mode
    }

    pub fn set_mode(&mut self, mode: NoteMode, cx: &mut Context<Self>) {
        self.mode = mode;
        cx.notify();
    }

    pub fn set_appearance(&mut self, appearance: EditorAppearance, cx: &mut Context<Self>) {
        self.appearance = appearance;
        cx.notify();
    }

    /// Linha e coluna do cursor, a partir de 1. Não há cursor no modo Leitura.
    pub fn cursor(&self) -> Option<(u32, u32)> {
        (self.mode != NoteMode::Reading).then(|| (self.cursor.line + 1, self.cursor.character + 1))
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        if self.mode != NoteMode::Reading {
            self.input.update(cx, |input, cx| input.focus(window, cx));
        }
    }
}

impl Render for NoteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let appearance = &self.appearance;
        let theme = cx.theme();
        let (chosen, fallback) = match self.mode {
            NoteMode::Source => (&appearance.code_font, &theme.mono_font_family),
            NoteMode::Live | NoteMode::Reading => (&appearance.text_font, &theme.font_family),
        };
        let family = chosen
            .clone()
            .map_or_else(|| fallback.clone(), SharedString::from);
        let size = px(appearance.font_size);
        let line_height = relative(appearance.line_height);

        let column = div()
            .w_full()
            .max_w(px(appearance.max_line_width))
            .mx_auto()
            .px_8()
            .font_family(family.clone())
            .text_size(size)
            .line_height(line_height);

        match self.mode {
            NoteMode::Reading => div()
                .id("note-reading")
                .size_full()
                .overflow_y_scroll()
                .child(
                    column.py_6().child(
                        TextView::markdown(
                            ("note-text", cx.entity_id()),
                            self.input.read(cx).value(),
                        )
                        .selectable(true),
                    ),
                )
                .into_any_element(),
            NoteMode::Live | NoteMode::Source => div()
                .size_full()
                .v_flex()
                .child(
                    column.flex_1().min_h_0().pt_4().child(
                        Editor::new(&self.input)
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.))
                            .font_family(family)
                            .text_size(size)
                            .line_height(line_height),
                    ),
                )
                .into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{NoteMode, count_words};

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
}
