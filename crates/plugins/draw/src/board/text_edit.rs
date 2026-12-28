//! O campo de texto do quadro, no lugar do elemento, com a fonte, o tamanho, a
//! cor e o zoom dele. Esc, um clique fora ou a perda do foco gravam. O giro do
//! elemento não passa para o campo.

use std::cell::RefCell;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::input::{Escape, InputEvent, Textarea, TextareaState};
use gpui_kit::component::{Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Board;
use crate::edit::{room, side};
use crate::files;
use crate::paint::{Font, color};
use crate::scene::Element;

/// A folga do campo à esquerda e à direita do texto, e a que ele reserva ao
/// cursor, no `Textarea` do tamanho pedido.
const INSET: f64 = 4.;
const CURSOR: f64 = 10.;

/// O texto como ficaria, e a forma ou seta em que está.
type Preview = (Element, Option<Element>);

pub(super) struct Field {
    state: Entity<TextareaState>,
    /// A última prévia e o valor dela: compor de novo a cada quadro é caro.
    preview: RefCell<Option<(SharedString, Preview)>>,
    _subscription: Subscription,
}

impl Board {
    /// Abre o campo que o editor pede, ou fecha o que ele já não pede.
    pub(super) fn sync_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(sheet)) = &self.sheet else {
            self.field = None;
            return;
        };
        let Some(typing) = sheet.editor.typing() else {
            self.field = None;
            return;
        };
        if self.field.is_some() {
            return;
        }
        let original = typing.original.clone();
        let Some((_, container)) = sheet.editor.preview(&original) else {
            return;
        };
        // Só numa forma o texto quebra enquanto se escreve.
        let wraps = container.is_some();
        let state = cx.new(|cx| {
            TextareaState::new(window, cx)
                .soft_wrap(wraps)
                .default_value(original)
        });
        let subscription = cx.subscribe_in(&state, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Blur) {
                this.commit_text(window, cx);
            }
        });
        state.update(cx, |state, cx| {
            state.focus(window, cx);
            state.select_all(window, cx);
        });
        self.field = Some(Field {
            state,
            preview: RefCell::default(),
            _subscription: subscription,
        });
    }

    /// A cena mudou: a prévia guardada já não vale.
    pub(super) fn forget_preview(&self) {
        if let Some(field) = &self.field {
            field.preview.take();
        }
    }

    /// O que há no campo aberto.
    pub(super) fn typed(&self, cx: &App) -> Option<SharedString> {
        Some(self.field.as_ref()?.state.read(cx).value())
    }

    /// Fecha o campo e grava na cena.
    pub(super) fn commit_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(value) = self.typed(cx) else {
            return;
        };
        let field = self.field.take();
        let focused = field.is_some_and(|field| field.state.focus_handle(cx).is_focused(window));
        if focused {
            window.focus(&self.focus.clone(), cx);
        }
        if let Some(Ok(sheet)) = &mut self.sheet {
            let changes = sheet.editor.commit(&value);
            self.apply(changes, window, cx);
        }
    }

    /// Para a troca para o texto: o que está no campo vai para a nota e para a
    /// cena, e o campo não volta com o quadro.
    pub(super) fn close_field(&mut self, cx: &mut Context<Self>) {
        let Some(value) = self.typed(cx) else {
            return;
        };
        self.flush(cx);
        self.field = None;
        if let Some(Ok(sheet)) = &mut self.sheet {
            let changes = sheet.editor.commit(&value);
            self.redraw(&changes, cx);
        }
    }

    pub(super) fn text_field(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.field.as_ref()?;
        let sheet = self.sheet.as_ref()?.as_ref().ok()?;
        let value = self.typed(cx)?;
        let mut kept = field.preview.borrow_mut();
        if kept.as_ref().is_none_or(|(seen, _)| *seen != value) {
            let preview = sheet.editor.preview(&value)?;
            *kept = Some((value, preview));
        }
        let (_, (text, container)) = kept.as_ref()?;
        let font = Font::of(text);
        let zoom = self.camera.zoom;
        let wraps = match container {
            Some(container) => room(container, font.size)[0],
            // Folga para a próxima letra não rolar o texto.
            None => text.width + font.size,
        } * zoom;
        let align = side(text, "textAlign");
        let anchor = (text.x + text.width * (align + 1.) / 2.) * zoom + self.camera.pan[0];
        let left = anchor - wraps * (align + 1.) / 2. - INSET;
        let top = text.y * zoom + self.camera.pan[1];
        let line = font.line * zoom;
        // Uma linha a mais: o campo pode quebrar um pouco antes do desenho.
        let lines = (text.height / font.line).round() + 1.;
        let ink = color(&text.stroke_color, files::theme(cx))
            .and_then(|hex| Rgba::try_from(hex.as_str()).ok());
        let ink = ink.map_or_else(|| cx.theme().foreground, Hsla::from);
        let input = Textarea::new(&field.state)
            .with_size(Size::XSmall)
            .appearance(false)
            .w_full()
            .h(px((lines * line) as f32))
            .font_family(font.screen_family())
            .text_size(px((font.size * zoom) as f32))
            .line_height(px(line as f32))
            .text_color(ink)
            .when(align == 0., |this| this.text_center())
            .when(align > 0., |this| this.text_right());
        let wrapper = div()
            .debug_selector(|| "draw-field".to_owned())
            .absolute()
            .left(px(left as f32))
            .top(px(top as f32))
            .w(px((wraps + 2. * INSET + CURSOR) as f32))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.commit_text(window, cx)))
            .child(input);
        Some(wrapper.into_any_element())
    }
}
