//! O campo de uma propriedade do frontmatter: texto, número, etiqueta em
//! digitação, data (seletor) e data-hora (seletor e hora). Não sabe quem o usa.

use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::input::Input;
use gpui_kit::component::{Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::component::input::InputState;
use gpui_kit::*;
use scriba_core::frontmatter::{self, PropertyType};

/// Um campo: o tipo para o qual foi criado e o texto do arquivo que ele
/// mostrou por último. `state` é o texto, o número, a etiqueta em
/// digitação ou a hora; `picker` é o seletor de data.
pub struct Field {
    pub ty: PropertyType,
    pub original: String,
    pub state: Entity<InputState>,
    pub picker: Option<Entity<DatePickerState>>,
    /// Quem cria o campo guarda aqui as assinaturas dos seus eventos.
    pub subscriptions: Vec<Subscription>,
}

impl Field {
    /// Cria os controles do tipo, já mostrando `original`.
    pub fn new(ty: PropertyType, original: &str, window: &mut Window, cx: &mut App) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx));
        let dated = matches!(ty, PropertyType::Date | PropertyType::Datetime);
        let picker =
            dated.then(|| cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d")));
        let field = Self {
            ty,
            original: original.to_owned(),
            state,
            picker,
            subscriptions: Vec::new(),
        };
        field.show(original, window, cx);
        field
    }

    /// Mostra o texto do arquivo nos controles do campo.
    pub fn show(&self, text: &str, window: &mut Window, cx: &mut App) {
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
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        match (&self.picker, self.ty) {
            (Some(picker), PropertyType::Date) => window.focus(&picker.focus_handle(cx), cx),
            _ => self.state.update(cx, |state, cx| state.focus(window, cx)),
        }
    }

    /// O texto que os controles dizem agora. Sem hora, a data-hora é à meia-noite.
    pub fn text(&self, cx: &App) -> String {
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

    /// O seletor de data e, na data-hora, o campo da hora ao lado. `index`
    /// só nomeia os seletores dos testes.
    pub fn date_editor(&self, index: usize) -> AnyElement {
        let picker = self.picker.as_ref().map(|picker| {
            div()
                .debug_selector(move || format!("property-date-{index}"))
                .w(px(150.))
                .flex_none()
                .child(DatePicker::new(picker).small())
        });
        h_flex()
            .gap_2()
            .children(picker)
            .when(self.ty == PropertyType::Datetime, |row| {
                row.child(
                    div()
                        .debug_selector(move || format!("property-time-{index}"))
                        .w(px(90.))
                        .flex_none()
                        .child(Input::new(&self.state).small()),
                )
            })
            .into_any_element()
    }
}
