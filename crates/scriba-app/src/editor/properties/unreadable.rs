//! Valores que não viram campo: o que não serve ao tipo registrado e o que o
//! leitor não entende. Aparecem como estão no arquivo, só leitura, e nada
//! disso regrava o texto.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::frontmatter::{self, Property, PropertyType, Value};

use crate::editor::MarkdownEditor;
use crate::i18n::t;

fn invalid_key(ty: PropertyType) -> &'static str {
    match ty {
        PropertyType::Text => "property.invalid.text",
        PropertyType::List => "property.invalid.list",
        PropertyType::Number => "property.invalid.number",
        PropertyType::Checkbox => "property.invalid.checkbox",
        PropertyType::Date => "property.invalid.date",
        PropertyType::Datetime => "property.invalid.datetime",
    }
}

impl MarkdownEditor {
    /// O tipo registrado da chave quando o valor escrito não serve a ele.
    /// Um valor vazio é uma chave recém-criada, não um erro.
    pub(super) fn mismatched_type(&self, property: &Property, cx: &App) -> Option<PropertyType> {
        let value = property.value.as_ref()?;
        if matches!(value, Value::Unsupported) || *value == Value::Scalar(String::new()) {
            return None;
        }
        let ty = self
            .property_types
            .as_ref()
            .and_then(|types| types(&property.key, cx))?;
        (!frontmatter::check(ty, value)).then_some(ty)
    }

    /// O valor cru de uma linha que não vira campo, com a explicação.
    pub(in crate::editor) fn unreadable_value(
        &self,
        index: usize,
        property: &Property,
        cx: &App,
    ) -> Option<AnyElement> {
        let theme = cx.theme();
        let (notice, warn) = match self.mismatched_type(property, cx) {
            Some(ty) => (t(invalid_key(ty)), true),
            None if property.value == Some(Value::Unsupported) => {
                (t("property.source_only"), false)
            }
            None => return None,
        };
        let raw = div().font_family(self.mono_family(cx)).children(
            property
                .raw
                .lines()
                .map(|line| div().child(SharedString::from(line.to_owned()))),
        );
        let note = div()
            .debug_selector(move || format!("property-notice-{index}"))
            .flex()
            .items_start()
            .gap(px(4.))
            .text_color(if warn {
                theme.warning
            } else {
                theme.muted_foreground
            })
            .when(warn, |row| {
                row.child(Icon::new(IconName::TriangleAlert).small())
            })
            .child(div().flex_1().min_w_0().child(notice));
        Some(
            div()
                .flex()
                .flex_col()
                .child(raw)
                .child(note)
                .into_any_element(),
        )
    }
}
