//! Linhas editáveis do frontmatter: campo de texto, de número e caixa de
//! seleção. Gravam ao confirmar (Enter ou sair do campo); Esc descarta.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::*;
use scriba_core::frontmatter::{self, Property, PropertyType, Value};

use crate::editor::{EditorMode, MarkdownEditor};

/// Um campo de texto ou número: a chave e o tipo para os quais foi criado e
/// o texto do arquivo que ele mostrou por último.
struct Field {
    key: String,
    ty: PropertyType,
    original: String,
    state: Entity<InputState>,
    _subscription: Subscription,
}

/// As propriedades mostradas e seus campos, um por linha. O campo é refeito
/// só quando a chave ou o tipo da linha muda; se só o texto do arquivo mudou
/// por fora, o campo recebe o novo texto.
#[derive(Default)]
pub(in crate::editor) struct PropertyFields {
    shown: Vec<Property>,
    fields: Vec<Option<Field>>,
}

fn scalar(property: &Property) -> &str {
    match &property.value {
        Some(Value::Scalar(text)) => text,
        _ => "",
    }
}

impl MarkdownEditor {
    /// O tipo registrado da chave, ou o que o valor sugere.
    pub(super) fn resolved_type(&self, key: &str, value: &Value, cx: &App) -> PropertyType {
        self.property_types
            .as_ref()
            .and_then(|types| types(key, cx))
            .unwrap_or_else(|| frontmatter::infer(key, value))
    }

    /// O tipo da propriedade se ela tem um campo ao vivo (texto, número ou
    /// caixa); chaves repetidas, listas, datas e o que não se entende seguem só leitura.
    fn field_type(&self, property: &Property, cx: &App) -> Option<PropertyType> {
        let repeated = self
            .property_fields
            .shown
            .iter()
            .filter(|other| other.key == property.key)
            .count()
            > 1;
        if self.mode != EditorMode::LivePreview
            || repeated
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
        let ty = self.resolved_type(&property.key, &value, cx);
        matches!(
            ty,
            PropertyType::Text | PropertyType::Number | PropertyType::Checkbox
        )
        .then_some(ty)
    }

    /// Ajusta os campos às propriedades mostradas, reaproveitando os que
    /// seguem valendo (o texto digitado e o foco sobrevivem).
    pub(in crate::editor) fn sync_property_fields(
        &mut self,
        found: &[Property],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.property_fields.shown = found.to_vec();
        let mut old = std::mem::take(&mut self.property_fields.fields);
        old.resize_with(found.len(), || None);
        let mut fields = Vec::with_capacity(found.len());
        for (index, property) in found.iter().enumerate() {
            let ty = self
                .field_type(property, cx)
                .filter(|ty| matches!(ty, PropertyType::Text | PropertyType::Number));
            let text = scalar(property).to_owned();
            let kept = old[index]
                .take()
                .filter(|field| Some(field.ty) == ty && field.key == property.key);
            fields.push(match (kept, ty) {
                (Some(mut field), _) => {
                    if field.original != text {
                        field.original = text.clone();
                        let state = field.state.clone();
                        state.update(cx, |input, cx| input.set_value(text, window, cx));
                    }
                    Some(field)
                }
                (None, Some(ty)) => Some(self.new_field(index, property, ty, window, cx)),
                (None, None) => None,
            });
        }
        self.property_fields = PropertyFields {
            shown: found.to_vec(),
            fields,
        };
    }

    fn new_field(
        &self,
        index: usize,
        property: &Property,
        ty: PropertyType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Field {
        let original = scalar(property).to_owned();
        let state = cx.new(|cx| InputState::new(window, cx));
        state.update(cx, |input, cx| {
            input.set_value(original.clone(), window, cx)
        });
        let subscription = cx.subscribe_in(&state, window, move |this, state, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_property(index, state.read(cx).value().to_string(), window, cx);
            }
        });
        Field {
            key: property.key.clone(),
            ty,
            original,
            state,
            _subscription: subscription,
        }
    }

    /// Grava o texto do campo se mudou e o tipo o aceita; se não aceita,
    /// o campo volta ao valor do arquivo.
    fn commit_property(
        &mut self,
        index: usize,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(property) = self.property_fields.shown.get(index) else {
            return;
        };
        let key = property.key.clone();
        let unchanged = text == scalar(property);
        let value = Value::Scalar(text);
        let valid = self
            .field_type(property, cx)
            .is_some_and(|ty| frontmatter::check(ty, &value));
        if !valid {
            self.reset_field(index, window, cx);
        } else if !unchanged {
            self.set_property(&key, Some(value), cx);
        }
    }

    /// Devolve o campo ao texto do arquivo.
    fn reset_field(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let original = self
            .property_fields
            .shown
            .get(index)
            .map(|property| scalar(property).to_owned());
        let field = self.property_fields.fields.get(index).and_then(Option::as_ref);
        if let (Some(original), Some(field)) = (original, field) {
            field
                .state
                .update(cx, |input, cx| input.set_value(original, window, cx));
        }
    }

    /// Esc: volta o campo ao valor do arquivo e devolve o foco ao editor.
    fn cancel_property(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_field(index, window, cx);
        window.focus(&self.focus_handle, cx);
    }

    /// O campo (ou a caixa) da propriedade, se ela tem um.
    pub(super) fn property_editor(
        &self,
        index: usize,
        property: &Property,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let ty = self.field_type(property, cx)?;
        let key = property.key.clone();
        let id = SharedString::from(format!("property-{index}-{key}"));
        let field = if ty == PropertyType::Checkbox {
            let checked =
                frontmatter::format(PropertyType::Checkbox, scalar(property)).as_deref() == Some("true");
            Checkbox::new(id.clone())
                .checked(checked)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let value = Value::Scalar(checked.to_string());
                    this.set_property(&key, Some(value), cx);
                }))
                .into_any_element()
        } else {
            let field = self.property_fields.fields.get(index)?.as_ref()?;
            div()
                .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.cancel_property(index, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(Input::new(&field.state).small())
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
