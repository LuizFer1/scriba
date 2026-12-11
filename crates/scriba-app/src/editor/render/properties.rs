//! O frontmatter mostrado como propriedades.

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::preview::{Unit, UnitKind};
use scriba_core::time::frontmatter::{self, Property, Value};

use crate::editor::MarkdownEditor;

/// As chaves do frontmatter, quando dá para mostrá-las como propriedades. Um
/// bloco vazio ou com linhas que não se entendem fica como texto.
pub(super) fn properties(source: &str, unit: &Unit) -> Option<Vec<Property>> {
    if unit.kind != UnitKind::Frontmatter {
        return None;
    }
    frontmatter::properties(&source[unit.range.clone()]).filter(|found| !found.is_empty())
}

impl MarkdownEditor {
    /// O frontmatter como linhas de chave e valor; as listas viram etiquetas.
    pub(super) fn render_properties(&self, found: Vec<Property>, cx: &App) -> AnyElement {
        let theme = cx.theme();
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
        let rows = found.into_iter().map(|property| {
            let tags = matches!(property.key.as_str(), "tags" | "tag" | "aliases");
            let value = match property.value {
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
                // O que não se entende aparece como foi escrito.
                Some(Value::Unsupported) => div()
                    .font_family(self.mono_family(cx))
                    .children(
                        property
                            .raw
                            .lines()
                            .map(|line| div().child(SharedString::from(line.to_owned()))),
                    )
                    .into_any_element(),
                None => div().into_any_element(),
            };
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
                        .child(SharedString::from(property.key)),
                )
                .child(div().flex_1().min_w_0().child(value))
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
            .into_any_element()
    }
}
