//! O que ocupa o lugar da vista de um arquivo quando o plugin dela está
//! desligado: um aviso, com o texto a um botão de distância.

use crate::views::header::labeled;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

use super::dialogs::switch_plugin;
use super::file_kinds::FileView;
use super::note_view::NoteView;
use super::panel_parts::action_button;
use super::tabs::OpenNote;
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::plugins;
use crate::theme::metrics::*;

pub(super) struct DisabledFile {
    note: Entity<NoteView>,
    /// O plugin desligado.
    owner: &'static str,
    shows_text: bool,
    /// O foco do botão de ligar, onde o teclado começa.
    turn_on: FocusHandle,
}

pub(super) fn open(
    note: &Entity<NoteView>,
    owner: &'static str,
    cx: &mut App,
) -> Box<dyn FileView> {
    let note = note.clone();
    Box::new(cx.new(|cx| DisabledFile {
        note,
        owner,
        shows_text: false,
        turn_on: cx.focus_handle(),
    }))
}

/// O aviso está no lugar do texto: não há modo nem cursor para mostrar.
pub(super) fn covers(note: &OpenNote, cx: &App) -> bool {
    note.custom.as_ref().is_some_and(|custom| {
        !custom.shows_text(cx) && custom.view().downcast::<DisabledFile>().is_ok()
    })
}

impl FileView for Entity<DisabledFile> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.read(cx).shows_text
    }

    fn toggle_source(&self, cx: &mut App) {
        self.update(cx, |this, cx| {
            this.shows_text = !this.shows_text;
            cx.notify();
        });
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let turn_on = self.read(cx).turn_on.clone();
        window.focus(&turn_on, cx);
    }
}

impl DisabledFile {
    fn show_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_text = true;
        self.note.update(cx, |note, cx| note.focus(window, cx));
        cx.notify();
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let name = plugins::title(self.owner);
        let turn_on = Button::new("disabled-file-turn-on")
            .primary()
            .h(zoomed(cx, BUTTON_HEIGHT))
            .px(zoomed(cx, SPACE_3))
            .font_semibold()
            .track_focus(&self.turn_on);
        let turn_on = labeled(turn_on, tf("plugin.turn_on", &[("name", &name)]), cx).on_click(
            cx.listener(|this, _, window, cx| {
                switch_plugin(this.owner, true, window, cx);
            }),
        );
        let show_text = action_button("disabled-file-show-text", t("plugin.show_text"), cx)
            .px(zoomed(cx, SPACE_3))
            .on_click(cx.listener(|this, _, window, cx| this.show_text(window, cx)));
        div()
            .h_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(
                div()
                    .debug_selector(|| "disabled-file-turn-on".to_owned())
                    .child(turn_on),
            )
            .child(
                div()
                    .debug_selector(|| "disabled-file-show-text".to_owned())
                    .child(show_text),
            )
    }
}

impl Render for DisabledFile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shows_text {
            return div().size_full().child(self.note.clone());
        }
        let buttons = self.buttons(cx);
        let title = t(&format!("plugin.{}.file_title", self.owner));
        let text = t(&format!("plugin.{}.file_text", self.owner));
        div()
            .debug_selector(|| "disabled-file".to_owned())
            .v_flex()
            .items_start()
            .size_full()
            .px(zoomed(cx, SPACE_5))
            .pt(zoomed(cx, DISABLED_FILE_TOP))
            .gap(zoomed(cx, SPACE_2P5))
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_HEADING))
                    .line_height(relative(CANVAS_LINE_HEIGHT))
                    .font_semibold()
                    .child(title),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
                    .text_color(cx.theme().secondary_foreground)
                    .child(text),
            )
            .child(buttons.mt(zoomed(cx, SPACE_1P5)))
    }
}
