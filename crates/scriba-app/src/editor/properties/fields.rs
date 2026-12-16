//! Linhas editáveis do frontmatter: campo de texto, de número e caixa de
//! seleção. Gravam ao confirmar (Enter ou sair do campo); Esc descarta.

use std::collections::HashMap;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use scriba_core::frontmatter::{self, Property, PropertyType, Value};

use crate::editor::{EditorMode, MarkdownEditor};

/// Os campos de texto das propriedades mostradas, refeitos quando o
/// frontmatter muda por fora do campo.
#[derive(Default)]
pub(in crate::editor) struct PropertyFields {
    shown: Vec<Property>,
    inputs: HashMap<String, (Entity<InputState>, Subscription)>,
}

fn scalar(property: &Property) -> &str {
    match &property.value {
        Some(Value::Scalar(text)) => text,
        _ => "",
    }
}

fn is_numeric(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '-' | '.'))
}

impl MarkdownEditor {
    /// O tipo da propriedade se ela tem um campo ao vivo (texto, número ou
    /// caixa); listas, datas e o que não se entende seguem só leitura.
    fn field_type(&self, property: &Property, cx: &App) -> Option<PropertyType> {
        if self.mode != EditorMode::LivePreview
            || matches!(
                property.value,
                Some(Value::List(_)) | Some(Value::Unsupported)
            )
        {
            return None;
        }
        let value = property
            .value
            .clone()
            .unwrap_or(Value::Scalar(String::new()));
        let ty = self
            .property_types
            .as_ref()
            .and_then(|types| types(&property.key, cx))
            .unwrap_or_else(|| frontmatter::infer(&property.key, &value));
        matches!(
            ty,
            PropertyType::Text | PropertyType::Number | PropertyType::Checkbox
        )
        .then_some(ty)
    }

    /// Recria os campos quando as propriedades mostradas mudaram.
    pub(in crate::editor) fn sync_property_fields(
        &mut self,
        found: &[Property],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.property_fields.shown == found {
            return;
        }
        let mut inputs = HashMap::new();
        for property in found {
            let ty = self.field_type(property, cx);
            if !matches!(ty, Some(PropertyType::Text | PropertyType::Number)) {
                continue;
            }
            let number = ty == Some(PropertyType::Number);
            let state = cx.new(|cx| {
                let state = InputState::new(window, cx);
                if number {
                    state.validate(|text, _| is_numeric(text))
                } else {
                    state
                }
            });
            let text = scalar(property).to_owned();
            state.update(cx, |input, cx| input.set_value(text, window, cx));
            let key = property.key.clone();
            let subscription = cx.subscribe_in(&state, window, move |this, state, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    this.commit_property(&key, state.read(cx).value().to_string(), cx);
                }
            });
            inputs.insert(property.key.clone(), (state, subscription));
        }
        self.property_fields = PropertyFields {
            shown: found.to_vec(),
            inputs,
        };
    }

    /// Grava o texto do campo se mudou e o tipo o aceita.
    fn commit_property(&mut self, key: &str, text: String, cx: &mut Context<Self>) {
        let Some(property) = self.property_fields.shown.iter().find(|p| p.key == key) else {
            return;
        };
        let value = Value::Scalar(text);
        let valid = self
            .field_type(property, cx)
            .is_some_and(|ty| frontmatter::check(ty, &value));
        if valid
            && Some(&value) != property.value.as_ref()
            && !(scalar(property).is_empty() && value == Value::Scalar(String::new()))
        {
            self.set_property(key, Some(value), cx);
        }
    }

    /// Esc: volta o campo ao valor do arquivo e devolve o foco ao editor.
    fn cancel_property(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let original = self
            .property_fields
            .shown
            .iter()
            .find(|property| property.key == key)
            .map(|property| scalar(property).to_owned());
        if let (Some(original), Some((state, _))) = (original, self.property_fields.inputs.get(key))
        {
            state.update(cx, |input, cx| input.set_value(original, window, cx));
        }
        window.focus(&self.focus_handle, cx);
    }

    /// O campo (ou a caixa) da propriedade, se ela tem um.
    pub(super) fn property_editor(
        &self,
        property: &Property,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ty = self.field_type(property, cx)?;
        let key = property.key.clone();
        let id = SharedString::from(format!("property-{key}"));
        let field = if ty == PropertyType::Checkbox {
            let checked = scalar(property).eq_ignore_ascii_case("true");
            Checkbox::new(id.clone())
                .checked(checked)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let value = Value::Scalar(checked.to_string());
                    this.set_property(&key, Some(value), cx);
                }))
                .into_any_element()
        } else {
            let (state, _) = self.property_fields.inputs.get(&key)?;
            div()
                .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.cancel_property(&key, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .on_action(|_: &crate::editor::Enter, _, cx| cx.stop_propagation())
                .child(Input::new(state).small())
                .into_any_element()
        };
        Some(
            div()
                .debug_selector(move || id.to_string())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(field)
                .into_any_element(),
        )
    }
}
