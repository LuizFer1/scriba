//! Linhas editáveis do frontmatter: campo de texto, de número, caixa de
//! seleção, etiquetas (ver `chips`), data e data-hora. Gravam ao confirmar
//! (Enter, sair do campo ou escolher a data); Esc descarta.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::{DatePicker, DatePickerEvent, DatePickerState};
use gpui_kit::component::h_flex;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::frontmatter::{self, Property, PropertyType, Value};
use scriba_core::preview::UnitKind;

use super::properties;
use crate::editor::{EditorMode, MarkdownEditor};

/// Um campo: a chave e o tipo para os quais foi criado e o texto do arquivo
/// que ele mostrou por último. `state` é o texto, o número, a etiqueta em
/// digitação ou a hora; `picker` é o seletor de data.
struct Field {
    key: String,
    ty: PropertyType,
    original: String,
    state: Entity<InputState>,
    picker: Option<Entity<DatePickerState>>,
    _subscriptions: Vec<Subscription>,
}

impl Field {
    /// Mostra o texto do arquivo nos controles do campo.
    fn show(&self, text: &str, window: &mut Window, cx: &mut App) {
        let canonical = frontmatter::format(self.ty, text).unwrap_or_default();
        let (date, time) = canonical.split_once('T').unwrap_or((&canonical, ""));
        if let Some(picker) = &self.picker {
            let date = PickerDate::Single(date.parse::<jiff1::civil::Date>().ok());
            // Pôr a mesma data fecharia o seletor e tiraria o foco da hora.
            if picker.read(cx).date() != date {
                picker.update(cx, |picker, cx| picker.set_date(date, window, cx));
            }
        }
        let input = match self.ty {
            PropertyType::List | PropertyType::Date => "",
            PropertyType::Datetime => time,
            _ => text,
        };
        let input = input.to_owned();
        self.state
            .update(cx, |state, cx| state.set_value(input, window, cx));
    }

    /// Põe o foco no controle principal: o seletor numa data, o campo no resto.
    fn focus(&self, window: &mut Window, cx: &mut App) {
        match (&self.picker, self.ty) {
            (Some(picker), PropertyType::Date) => window.focus(&picker.focus_handle(cx), cx),
            _ => self.state.update(cx, |state, cx| state.focus(window, cx)),
        }
    }

    /// O texto que os controles dizem agora. Sem hora, a data-hora é à meia-noite.
    fn text(&self, cx: &App) -> String {
        let date = self
            .picker
            .as_ref()
            .and_then(|picker| match picker.read(cx).date() {
                PickerDate::Single(date) | PickerDate::Range(date, _) => date,
            });
        let input = self.state.read(cx).value().trim().to_owned();
        match (self.ty, date) {
            (PropertyType::Date, Some(date)) => date.to_string(),
            (PropertyType::Datetime, Some(date)) if input.is_empty() => format!("{date}T00:00"),
            (PropertyType::Datetime, Some(date)) => format!("{date}T{input}"),
            (PropertyType::Date | PropertyType::Datetime, None) => String::new(),
            _ => self.state.read(cx).value().to_string(),
        }
    }
}

/// As propriedades mostradas e seus campos, um por linha. O campo é refeito
/// só quando a chave ou o tipo da linha muda; se só o texto do arquivo mudou
/// por fora, o campo recebe o novo texto.
#[derive(Default)]
pub(in crate::editor) struct PropertyFields {
    shown: Vec<Property>,
    fields: Vec<Option<Field>>,
    pub(super) renaming: Option<super::menu::Rename>,
}

fn scalar(property: &Property) -> &str {
    match &property.value {
        Some(Value::Scalar(text)) => text,
        _ => "",
    }
}

/// O texto do arquivo que o campo mostra: a lista não tem (são etiquetas).
fn file_text(property: &Property, ty: PropertyType) -> &str {
    if ty == PropertyType::List {
        ""
    } else {
        scalar(property)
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

    /// O tipo da propriedade se ela tem um campo ao vivo; chaves repetidas, o
    /// que não se entende e um valor que não é do tipo registrado seguem só leitura.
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
            || property.value == Some(Value::Unsupported)
            || self.mismatched_type(property, cx).is_some()
        {
            return None;
        }
        let value = property
            .value
            .clone()
            .unwrap_or(Value::Scalar(String::new()));
        Some(self.resolved_type(&property.key, &value, cx))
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
                .filter(|ty| *ty != PropertyType::Checkbox);
            let kept = old[index]
                .take()
                .filter(|field| Some(field.ty) == ty);
            fields.push(match (kept, ty) {
                (Some(mut field), Some(ty)) => {
                    // Renomear só troca a chave: o campo (e o foco) sobrevive.
                    field.key = property.key.clone();
                    let text = file_text(property, ty);
                    if field.original != text {
                        field.original = text.to_owned();
                        field.show(text, window, cx);
                    }
                    Some(field)
                }
                (None, Some(ty)) => Some(self.new_field(index, property, ty, window, cx)),
                _ => None,
            });
        }
        self.property_fields.fields = fields;
    }

    fn new_field(
        &self,
        index: usize,
        property: &Property,
        ty: PropertyType,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Field {
        let original = file_text(property, ty).to_owned();
        let state = cx.new(|cx| InputState::new(window, cx));
        let dated = matches!(ty, PropertyType::Date | PropertyType::Datetime);
        let picker =
            dated.then(|| cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d")));
        let mut subscriptions = vec![cx.subscribe_in(
            &state,
            window,
            move |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } | InputEvent::Blur => {
                    this.confirm_field(index, window, cx)
                }
                InputEvent::Change => this.split_chips(index, window, cx),
                _ => {}
            },
        )];
        subscriptions.extend(picker.iter().map(|picker| {
            cx.subscribe_in(
                picker,
                window,
                move |this, _, _: &DatePickerEvent, window, cx| {
                    this.commit_property(index, window, cx)
                },
            )
        }));
        let field = Field {
            key: property.key.clone(),
            ty,
            original,
            state,
            picker,
            _subscriptions: subscriptions,
        };
        field.show(&field.original, window, cx);
        field
    }

    fn field(&self, index: usize) -> Option<&Field> {
        self.property_fields.fields.get(index)?.as_ref()
    }

    /// O campo de digitação da propriedade e a propriedade como está no arquivo.
    pub(super) fn field_input(&self, index: usize) -> Option<(Entity<InputState>, &Property)> {
        let field = self.field(index)?;
        Some((field.state.clone(), self.property_fields.shown.get(index)?))
    }

    pub(super) fn is_list_field(&self, index: usize) -> bool {
        self.field(index)
            .is_some_and(|field| field.ty == PropertyType::List)
    }

    /// Enter ou sair do campo: acrescenta a etiqueta ou grava o valor.
    fn confirm_field(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_list_field(index) {
            self.add_chips(index, window, cx);
        } else {
            self.commit_property(index, window, cx);
        }
    }

    /// Grava o valor do campo se mudou e o tipo o aceita; se não aceita, o
    /// campo volta ao valor do arquivo.
    fn commit_property(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(field), Some(property)) =
            (self.field(index), self.property_fields.shown.get(index))
        else {
            return;
        };
        let (key, ty, text) = (property.key.clone(), field.ty, field.text(cx));
        let canonical = frontmatter::format(ty, &text);
        let dated = matches!(ty, PropertyType::Date | PropertyType::Datetime);
        let unchanged = if dated {
            canonical == frontmatter::format(ty, &field.original)
        } else {
            text == field.original
        };
        let value = Value::Scalar(match canonical {
            Some(canonical) if dated => canonical,
            _ => text,
        });
        if !frontmatter::check(ty, &value) {
            self.reset_field(index, window, cx);
        } else if !unchanged {
            self.set_property(&key, Some(value), cx);
        }
    }

    /// Devolve o campo ao texto do arquivo.
    pub(super) fn reset_field(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(field) = self.field(index) {
            field.show(&field.original, window, cx);
        }
    }

    /// Esc: volta o campo ao valor do arquivo e devolve o foco ao editor.
    fn cancel_property(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.reset_field(index, window, cx);
        self.leave_properties(window, cx);
    }

    /// Devolve o foco ao editor, com o cursor no começo do corpo da nota.
    fn leave_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start = self
            .units
            .iter()
            .find(|unit| !matches!(unit.kind, UnitKind::Frontmatter | UnitKind::Blank))
            .map_or(self.buffer.text().len(), |unit| unit.range.start);
        window.focus(&self.focus_handle, cx);
        self.select(start..start, cx);
    }

    /// A unidade é a primeira do corpo: só linhas em branco a separam do frontmatter.
    pub(in crate::editor) fn is_first_body_unit(&self, unit: usize) -> bool {
        self.units
            .first()
            .is_some_and(|first| first.kind == UnitKind::Frontmatter)
            && unit > 0
            && self
                .units
                .get(1..unit)
                .is_some_and(|between| between.iter().all(|unit| unit.kind == UnitKind::Blank))
    }

    /// Seta para cima na primeira linha do corpo: foca o último campo.
    /// Devolve `false` se o painel não está na tela ou não há campo para focar.
    pub(in crate::editor) fn focus_last_field(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let drawn = self.mode == EditorMode::LivePreview
            && self
                .units
                .first()
                .is_some_and(|unit| properties(self.buffer.text(), unit).is_some());
        if !drawn {
            return false;
        }
        let field = self.property_fields.fields.iter().flatten().next_back();
        field.inspect(|field| field.focus(window, cx)).is_some()
    }

    /// Tab e Shift+Tab em qualquer controle do painel andam entre os controles.
    pub(super) fn walk_properties(event: &KeyDownEvent, window: &mut Window, cx: &mut App) -> bool {
        match (
            event.keystroke.key.as_str(),
            event.keystroke.modifiers.shift,
        ) {
            ("tab", false) => window.focus_next(cx),
            ("tab", true) => window.focus_prev(cx),
            _ => return false,
        }
        true
    }

    /// Seta para baixo no último campo volta ao corpo (a lista usa a seta para
    /// escolher a sugestão, se vier a ter uma).
    fn leave_from_last(&self, index: usize, event: &KeyDownEvent) -> bool {
        let last = self
            .property_fields
            .fields
            .iter()
            .rposition(Option::is_some);
        event.keystroke.key == "down" && last == Some(index)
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
            let checked = frontmatter::format(PropertyType::Checkbox, scalar(property)).as_deref()
                == Some("true");
            Checkbox::new(id.clone())
                .checked(checked)
                .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                    let value = Value::Scalar(checked.to_string());
                    this.set_property(&key, Some(value), cx);
                }))
                .into_any_element()
        } else {
            let field = self.field(index)?;
            let control = match ty {
                PropertyType::List => self.chips_editor(index, property, &field.state, cx),
                PropertyType::Date | PropertyType::Datetime => Self::date_editor(index, field),
                _ => Input::new(&field.state).small().into_any_element(),
            };
            div()
                .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    let handled = match event.keystroke.key.as_str() {
                        "escape" => {
                            this.cancel_property(index, window, cx);
                            true
                        }
                        "backspace" => this.pop_chip(index, cx),
                        _ if this.leave_from_last(index, event) => {
                            this.leave_properties(window, cx);
                            true
                        }
                        _ => false,
                    };
                    if handled {
                        cx.stop_propagation();
                    }
                }))
                .child(control)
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

    /// O seletor de data e, na data-hora, o campo da hora ao lado.
    fn date_editor(index: usize, field: &Field) -> AnyElement {
        let picker = field.picker.as_ref().map(|picker| {
            div()
                .debug_selector(move || format!("property-date-{index}"))
                .w(px(150.))
                .flex_none()
                .child(DatePicker::new(picker).small())
        });
        h_flex()
            .gap_2()
            .children(picker)
            .when(field.ty == PropertyType::Datetime, |row| {
                row.child(
                    div()
                        .debug_selector(move || format!("property-time-{index}"))
                        .w(px(90.))
                        .flex_none()
                        .child(Input::new(&field.state).small()),
                )
            })
            .into_any_element()
    }
}
