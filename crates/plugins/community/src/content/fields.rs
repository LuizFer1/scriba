//! Os campos de texto de um conteúdo. O que se digita vai ao plugin numa pausa,
//! e a resposta não apaga o que veio depois.

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use scriba_plugin_api::Part;

use super::{Act, ContentView, Shown};

const PAUSE: Duration = Duration::from_millis(300);

pub(super) struct Field {
    pub input: Entity<InputState>,
    /// O último valor que veio do plugin.
    given: String,
    /// Veio um valor novo, que o campo ainda não mostra.
    fresh: bool,
    /// A pausa de quem digita.
    typing: Option<Task<()>>,
    _changes: Subscription,
}

impl ContentView {
    /// Os valores que o conteúdo novo traz; o campo que saiu é esquecido.
    pub(super) fn receive_fields(&mut self) {
        let parts = &self.parts;
        let given = |wanted: &str| {
            parts.iter().find_map(|part| match part {
                Shown::Control(Part::Input { id, value, .. }) if id == wanted => Some(value),
                _ => None,
            })
        };
        self.fields.retain(|id, field| {
            let value = given(id);
            if let Some(value) = value.filter(|value| **value != field.given) {
                field.given.clone_from(value);
                field.fresh = field.typing.is_none();
            }
            value.is_some()
        });
    }

    /// O campo `id`, criado na primeira vez que aparece.
    pub(super) fn field(
        &mut self,
        id: &str,
        value: &str,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(field) = self.fields.get_mut(id) {
            if std::mem::take(&mut field.fresh) && field.input.read(cx).value() != value {
                let value = value.to_owned();
                field
                    .input
                    .update(cx, |input, cx| input.set_value(value, window, cx));
            }
            return field.input.clone();
        }
        let (start, hint) = (value.to_owned(), placeholder.to_owned());
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(hint)
                .default_value(start)
        });
        let part = id.to_owned();
        let _changes = cx.subscribe(&input, move |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.typed(&part, cx);
            }
        });
        let field = Field {
            input: input.clone(),
            given: value.to_owned(),
            fresh: false,
            typing: None,
            _changes,
        };
        self.fields.insert(id.to_owned(), field);
        input
    }

    fn typed(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(field) = self.fields.get_mut(id) else {
            return;
        };
        // Um valor posto pelo plugin não volta para ele.
        if field.input.read(cx).value() == field.given {
            field.typing = None;
            return;
        }
        let part = id.to_owned();
        field.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                let Some(field) = this.fields.get_mut(&part) else {
                    return;
                };
                field.typing = None;
                let value = field.input.read(cx).value().to_string();
                field.given.clone_from(&value);
                let value = value.into();
                cx.emit(Act::Used { part, value });
            })
            .ok();
        }));
    }
}
