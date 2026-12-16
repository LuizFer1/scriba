//! O frontmatter desenhado como propriedades.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::frontmatter::{Property, Value};

use crate::editor::MarkdownEditor;

impl MarkdownEditor {
    /// O frontmatter como linhas de chave e valor; as listas viram etiquetas.
    pub(in crate::editor) fn render_properties(
        &self,
        found: Vec<Property>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editors: Vec<_> = found
            .iter()
            .enumerate()
            .map(|(index, property)| {
                self.property_editor(index, property, cx)
                    .or_else(|| self.unreadable_value(index, property, cx))
            })
            .collect();
        let theme = cx.theme().clone();
        let base = self.appearance.font_size;
        let chips = |items: Vec<String>| {
            div()
                .flex()
                .flex_wrap()
                .gap(px(4.))
                .children(items.into_iter().map(|item| {
                    div()
                        .px(px(6.))
                        .rounded(px(4.))
                        .bg(theme.muted)
                        .child(SharedString::from(item))
                }))
        };
        let rows = found
            .into_iter()
            .zip(editors)
            .enumerate()
            .map(|(index, (property, editor))| {
                let tags = matches!(property.key.as_str(), "tags" | "tag" | "aliases");
                let value = editor.unwrap_or_else(|| match property.value {
                    Some(Value::List(items)) => chips(items).into_any_element(),
                    Some(Value::Scalar(text)) if tags => chips(
                        text.split(',')
                            .map(|item| item.trim().to_owned())
                            .filter(|item| !item.is_empty())
                            .collect(),
                    )
                    .into_any_element(),
                    Some(Value::Scalar(text)) => {
                        div().child(SharedString::from(text)).into_any_element()
                    }
                    Some(Value::Unsupported) | None => div().into_any_element(),
                });
                div()
                    .flex()
                    .items_start()
                    .gap(px(12.))
                    .child(
                        div()
                            .w(base * 8.)
                            .flex_none()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .child(self.rename_input(&property.key, cx).unwrap_or_else(|| {
                                SharedString::from(property.key.clone()).into_any_element()
                            })),
                    )
                    .child(div().flex_1().min_w_0().child(value))
                    .child(self.property_menu(index, &property.key, cx))
            });
        div()
            .debug_selector(|| "properties".to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(12.))
            .py(px(8.))
            .border_1()
            .border_color(theme.border)
            .rounded(px(6.))
            .text_size(base * 0.9)
            .child(div().flex().flex_col().gap(px(4.)).children(rows))
            .children(self.add_property_button(cx))
            .into_any_element()
    }
}
