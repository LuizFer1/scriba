//! O frontmatter desenhado como propriedades: um cabeçalho que recolhe, uma
//! linha por chave com o ícone do tipo, valores como etiquetas e a linha que
//! separa do texto.

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::frontmatter::{Property, PropertyType, Value};

use crate::editor::MarkdownEditor;
use crate::theme::metrics::{
    CANVAS_TEXT, DASH, DASH_GAP, PROPERTY_CHIP, PROPERTY_ICON, PROPERTY_ICON_GAP,
    PROPERTY_KEY_COLUMN, PROPERTY_KEY_TEXT, PROPERTY_ROW, PROPERTY_SMALL_TEXT,
};

/// O ícone "list" do Lucide com os pontos como círculos: os traços de
/// comprimento zero do original não aparecem no desenho do GPUI.
const LIST_ICON: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round"><circle cx="3.5" cy="5" r="1.2" fill="currentColor" stroke="none"/><circle cx="3.5" cy="12" r="1.2" fill="currentColor" stroke="none"/><circle cx="3.5" cy="19" r="1.2" fill="currentColor" stroke="none"/><path d="M8 5h13M8 12h13M8 19h13"/></svg>"#;

/// Contorno de 1 px tracejado como o do navegador, traços de 3 px e vãos de
/// 2: o `border_dashed` do GPUI faz traços de 2 e vãos de 1, quase contínuos.
fn dashed_outline(color: Hsla, radius: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            // O traço centrado no meio do pixel da borda.
            let half = px(0.5);
            let (left, top) = (bounds.left() + half, bounds.top() + half);
            let (right, bottom) = (bounds.right() - half, bounds.bottom() - half);
            let r = radius - half;
            let corner = point(r, r);
            let mut path = PathBuilder::stroke(px(1.)).dash_array(&[px(DASH), px(DASH_GAP)]);
            path.move_to(point(left + r, top));
            path.line_to(point(right - r, top));
            path.arc_to(corner, px(0.), false, true, point(right, top + r));
            path.line_to(point(right, bottom - r));
            path.arc_to(corner, px(0.), false, true, point(right - r, bottom));
            path.line_to(point(left + r, bottom));
            path.arc_to(corner, px(0.), false, true, point(left, bottom - r));
            path.line_to(point(left, top + r));
            path.arc_to(corner, px(0.), false, true, point(left + r, top));
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// O ícone do tipo de uma propriedade; `tags` tem o seu.
fn type_icon(key: &str, ty: PropertyType) -> Icon {
    let name = match ty {
        _ if matches!(key, "tags" | "tag") => IconName::Tag,
        PropertyType::List => return Icon::default().data(LIST_ICON),
        PropertyType::Text => IconName::TextAlignStart,
        PropertyType::Number => IconName::Hash,
        PropertyType::Checkbox => IconName::SquareCheck,
        PropertyType::Date => IconName::Calendar,
        PropertyType::Datetime => IconName::CalendarClock,
    };
    Icon::new(name)
}

/// O texto de um valor como etiqueta: `[[Nota]]` mostra só `Nota`.
pub(super) fn shown_value(text: &str) -> &str {
    text.strip_prefix("[[")
        .and_then(|inner| inner.strip_suffix("]]"))
        .map_or(text, |inner| inner.rsplit('|').next().unwrap_or(inner))
}

impl MarkdownEditor {
    /// Uma medida do canvas na escala do texto do editor.
    pub(super) fn scaled(&self, canvas: f32) -> Pixels {
        self.appearance.font_size * (canvas / CANVAS_TEXT)
    }

    /// Uma etiqueta de valor, com borda, no fundo de superfície.
    pub(super) fn chip(&self, text: impl Into<SharedString>, cx: &App) -> Div {
        let theme = cx.theme();
        div()
            .h_flex()
            .flex_none()
            .h(self.scaled(PROPERTY_CHIP))
            .gap(px(5.))
            .px(self.scaled(8.))
            .rounded(px(4.))
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.foreground)
            .text_size(self.scaled(PROPERTY_SMALL_TEXT))
            .whitespace_nowrap()
            .child(text.into())
    }

    /// O valor vazio: tracejado, convida a preencher.
    pub(super) fn empty_chip(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let text = match &self.labels.empty_value {
            label if !label.is_empty() => label.clone(),
            _ => "—".into(),
        };
        div()
            .relative()
            .h_flex()
            .flex_none()
            .h(self.scaled(PROPERTY_CHIP))
            // Mais o pixel do contorno, que é desenhado por cima e não ocupa lugar.
            .px(self.scaled(8.) + px(1.))
            .text_color(theme.muted_foreground)
            .text_size(self.scaled(PROPERTY_SMALL_TEXT))
            .whitespace_nowrap()
            .child(dashed_outline(theme.input, px(4.)))
            .child(text)
    }

    /// As etiquetas de uma lista, ou de um texto separado por vírgula.
    fn read_only_chips(&self, items: Vec<String>, cx: &App) -> Div {
        div()
            .flex()
            .flex_wrap()
            .gap(px(6.))
            .children(items.into_iter().map(|item| self.chip(item, cx)))
    }

    /// O valor só de leitura (Fonte e Leitura, ou chave repetida).
    fn read_only_value(&self, property: Property, cx: &App) -> AnyElement {
        let tags = matches!(property.key.as_str(), "tags" | "tag" | "aliases");
        match property.value {
            Some(Value::List(items)) => self.read_only_chips(items, cx).into_any_element(),
            Some(Value::Scalar(text)) if tags => self
                .read_only_chips(
                    text.split(',')
                        .map(|item| item.trim().to_owned())
                        .filter(|item| !item.is_empty())
                        .collect(),
                    cx,
                )
                .into_any_element(),
            Some(Value::Scalar(text)) if !text.is_empty() => self
                .chip(shown_value(&text).to_owned(), cx)
                .into_any_element(),
            Some(Value::Unsupported) | Some(Value::Scalar(_)) | None => div().into_any_element(),
        }
    }

    /// "⌄ Propriedades · 4": o clique recolhe ou mostra as linhas.
    fn properties_header(&self, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.property_fields.collapsed;
        div()
            .id("properties-toggle")
            .debug_selector(|| "properties-toggle".to_owned())
            .h_flex()
            .h(self.scaled(26.))
            .mb_1()
            .gap(px(6.))
            .text_size(self.scaled(PROPERTY_SMALL_TEXT))
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .child(
                Icon::new(if collapsed {
                    IconName::ChevronRight
                } else {
                    IconName::ChevronDown
                })
                .size(self.scaled(13.)),
            )
            .child(self.labels.properties.clone())
            .child(format!("· {count}"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.property_fields.collapsed = !this.property_fields.collapsed;
                cx.notify();
            }))
            .into_any_element()
    }

    /// O frontmatter como linhas de chave e valor; as listas viram etiquetas.
    pub(in crate::editor) fn render_properties(
        &self,
        found: Vec<Property>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let header = self.properties_header(found.len(), cx);
        let collapsed = self.property_fields.collapsed;
        let editors: Vec<_> = found
            .iter()
            .enumerate()
            .map(|(index, property)| {
                self.property_editor(index, property, window, cx)
                    .or_else(|| self.unreadable_value(index, property, cx))
            })
            .collect();
        let (muted, border) = {
            let theme = cx.theme();
            (theme.muted_foreground, theme.border)
        };
        let walk = cx.listener(|_, event: &KeyDownEvent, window, cx| {
            if Self::walk_properties(event, window, cx) {
                cx.stop_propagation();
            }
        });
        let rows: Vec<AnyElement> = found
            .into_iter()
            .zip(editors)
            .enumerate()
            .map(|(index, (property, editor))| {
                let value = property
                    .value
                    .clone()
                    .unwrap_or(Value::Scalar(String::new()));
                let icon = type_icon(&property.key, self.resolved_type(&property.key, &value, cx));
                let key = self
                    .rename_input(index, cx)
                    .unwrap_or_else(|| SharedString::from(property.key.clone()).into_any_element());
                let menu = self.property_menu(index, &property.key, cx);
                let value = editor.unwrap_or_else(|| self.read_only_value(property, cx));
                div()
                    .group("property-row")
                    .flex()
                    .items_center()
                    .min_h(self.scaled(PROPERTY_ROW))
                    .gap(px(12.))
                    .child(
                        div()
                            .h_flex()
                            .w(self.scaled(PROPERTY_KEY_COLUMN))
                            .flex_none()
                            .gap(self.scaled(PROPERTY_ICON_GAP))
                            .text_size(self.scaled(PROPERTY_KEY_TEXT))
                            .text_color(muted)
                            .child(icon.size(self.scaled(PROPERTY_ICON)))
                            .child(div().flex_1().min_w_0().truncate().child(key)),
                    )
                    .child(div().flex_1().min_w_0().child(value))
                    .children(menu.map(|menu| {
                        div()
                            .opacity(0.)
                            .group_hover("property-row", |style| style.opacity(1.))
                            .child(menu)
                    }))
                    .into_any_element()
            })
            .collect();
        div()
            .debug_selector(|| "properties".to_owned())
            .capture_key_down(walk)
            .w_full()
            .flex()
            .flex_col()
            .child(header)
            .when(!collapsed, |this| {
                this.children(rows).children(self.add_property_button(cx))
            })
            .child(div().h(px(1.)).mt(px(14.)).bg(border))
            .into_any_element()
    }
}
