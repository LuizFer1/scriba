//! Como cada parte aparece.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, button::ButtonVariants as _,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::site;
use scriba_community::svg::Refused;
use scriba_plugin_api::{Item, Part, TextStyle};
use scriba_shell::app::{self, zoomed};
use scriba_shell::i18n::{t, tf};
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{
    PART_CHECK, PART_FIELD, PART_ROW, RADIUS_MD, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3,
    TEXT_BODY, TEXT_LARGE, TEXT_SMALL,
};
use scriba_shell::ui::check::check_box;

use super::{Act, ContentView, Picture, Shown};

/// As linhas de uma lista ou tabela que aparecem de uma vez; com mais que isso
/// ela rola.
const TALLEST: usize = 20;

/// Por que o desenho não aparece.
pub(crate) fn refusal(why: &Refused) -> SharedString {
    match why {
        Refused::NotSvg(error) => tf("community.svg.invalid", &[("error", error)]),
        Refused::Element(name) => tf("community.svg.element", &[("name", name)]),
        Refused::Attribute(name) => tf("community.svg.attribute", &[("name", name)]),
        Refused::Value(name) => tf("community.svg.value", &[("name", name)]),
        Refused::Layers => t("community.svg.layers"),
        Refused::TooLarge => t("community.svg.too_large"),
        Refused::NoSize => t("community.svg.no_size"),
    }
}

/// Um aviso apagado no lugar de uma parte.
fn notice(text: SharedString, selector: &'static str, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || selector.to_owned())
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

fn picture(ix: usize, picture: &Picture, cx: &App) -> AnyElement {
    let zoom = app::settings(cx).appearance.zoom;
    div()
        .id(("plugin-picture", ix))
        .debug_selector(|| "plugin-picture".to_owned())
        .role(Role::Image)
        .aria_label(SharedString::from(picture.label.clone()))
        .relative()
        .w(px(picture.width * zoom))
        .max_w_full()
        .aspect_ratio(picture.width / picture.height)
        .child(
            img(ImageSource::Render(picture.image.clone()))
                .absolute()
                .size_full(),
        )
        .into_any_element()
}

/// As linhas de `row`, com rolagem se são muitas.
fn rows(
    id: (&'static str, usize),
    count: usize,
    row: impl Fn(usize, &mut App) -> AnyElement + 'static,
    cx: &mut App,
) -> AnyElement {
    if count <= TALLEST {
        let rows: Vec<_> = (0..count).map(|ix| row(ix, cx)).collect();
        return div().w_full().children(rows).into_any_element();
    }
    let show = move |range: Range<usize>, _: &mut Window, cx: &mut App| {
        range.map(|ix| row(ix, cx)).collect::<Vec<_>>()
    };
    uniform_list(id, count, show)
        .w_full()
        .h(zoomed(cx, PART_ROW * TALLEST as f32))
        .into_any_element()
}

fn table(
    ix: usize,
    columns: &Arc<Vec<String>>,
    lines: &Arc<Vec<Vec<String>>>,
    cx: &mut App,
) -> AnyElement {
    let border = cx.theme().border;
    let widest = lines.iter().map(Vec::len).max().unwrap_or_default();
    let count = widest.max(columns.len());
    let line = move |cells: &[String], cx: &App| {
        let cells = (0..count).map(|column| {
            let text = cells.get(column).cloned().unwrap_or_default();
            div().flex_1().min_w_0().truncate().child(text)
        });
        div()
            .flex()
            .items_center()
            .w_full()
            .h(zoomed(cx, PART_ROW))
            .gap(zoomed(cx, SPACE_3))
            .px(zoomed(cx, SPACE_2P5))
            .children(cells.collect::<Vec<_>>())
    };
    let head = (!columns.is_empty()).then(|| {
        line(columns, cx)
            .border_b_1()
            .border_color(border)
            .bg(cx.theme().muted)
            .font_weight(FontWeight::SEMIBOLD)
    });
    let body = lines.clone();
    let row = move |ix: usize, cx: &mut App| {
        let cells = body.get(ix).map(Vec::as_slice).unwrap_or_default();
        line(cells, cx)
            .when(ix > 0, |this| this.border_t_1().border_color(border))
            .into_any_element()
    };
    div()
        .debug_selector(|| "plugin-table".to_owned())
        .w_full()
        .overflow_hidden()
        .rounded(px(RADIUS_MD))
        .border_1()
        .border_color(border)
        .text_size(zoomed(cx, TEXT_BODY))
        .children(head)
        .child(rows(("plugin-table", ix), lines.len(), row, cx))
        .into_any_element()
}

/// O domínio, sem o começo se é longo: quem é o dono está no fim.
fn shown_site(site: &str) -> String {
    const LONGEST: usize = 30;
    // Um domínio é sempre ASCII.
    match site.len().checked_sub(LONGEST) {
        Some(extra @ 1..) => format!("…{}", site.get(extra..).unwrap_or(site)),
        _ => site.to_owned(),
    }
}

impl ContentView {
    fn text(&self, text: &SharedString, style: TextStyle, cx: &App) -> AnyElement {
        let theme = cx.theme();
        let line = div().w_full().child(text.clone());
        match style {
            TextStyle::Heading => line
                .text_size(zoomed(cx, TEXT_LARGE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.foreground),
            TextStyle::Muted => line
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(theme.muted_foreground),
            TextStyle::Error => line.text_color(theme.danger),
            _ => line,
        }
        .into_any_element()
    }

    fn list(&self, ix: usize, items: &Arc<Vec<Item>>, cx: &mut Context<Self>) -> AnyElement {
        let (view, interactive) = (cx.weak_entity(), self.interactive);
        let items = items.clone();
        let count = items.len();
        let row = move |at: usize, cx: &mut App| {
            let theme = cx.theme();
            let (muted, hover) = (theme.muted_foreground, theme.accent);
            let Some(item) = items.get(at) else {
                return Empty.into_any_element();
            };
            let detail = item.detail.clone().map(|detail| {
                div()
                    .flex_none()
                    .max_w(relative(0.5))
                    .truncate()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(detail)
            });
            let open = item.note.clone().filter(|_| interactive);
            let view = view.clone();
            div()
                .id(("plugin-item", at))
                .debug_selector(move || format!("plugin-item-{at}"))
                .flex()
                .items_center()
                .w_full()
                .h(zoomed(cx, PART_ROW))
                .px(zoomed(cx, SPACE_2))
                .gap(zoomed(cx, SPACE_3))
                .rounded(px(RADIUS_MD))
                .child(div().flex_1().min_w_0().truncate().child(item.text.clone()))
                .children(detail)
                .when_some(open, |this, note| {
                    this.cursor_pointer()
                        .hover(move |style| style.bg(hover))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(move |_, _, cx| {
                            let act = Act::Note(note.clone());
                            view.update(cx, |_, cx| cx.emit(act)).ok();
                        })
                })
                .into_any_element()
        };
        div()
            .w_full()
            .text_size(zoomed(cx, TEXT_BODY))
            .child(rows(("plugin-list", ix), count, row, cx))
            .into_any_element()
    }

    /// Manda ao plugin o que a pessoa fez na parte `id`.
    fn uses(
        &self,
        id: &str,
        value: impl Into<serde_json::Value>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut App) + Clone + 'static {
        let (view, part, value) = (cx.weak_entity(), id.to_owned(), value.into());
        move |cx: &mut App| {
            let act = Act::Used {
                part: part.clone(),
                value: value.clone(),
            };
            view.update(cx, |_, cx| cx.emit(act)).ok();
        }
    }

    fn control(&mut self, part: &Part, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let enabled = self.interactive;
        let named = |id: &str, kind: &str| SharedString::from(format!("plugin-{kind}-{id}"));
        match part {
            Part::Button { id, label, main } => {
                let used = self.uses(id, serde_json::Value::Null, cx);
                let name = named(id, "button");
                let button = parts::button(name.clone(), label.clone().into(), None, true, cx);
                button
                    .debug_selector(move || name.to_string())
                    .max_w_full()
                    .when(*main, |this| {
                        let theme = cx.theme();
                        this.primary()
                            .bg(theme.primary)
                            .border_color(theme.primary)
                            .text_color(theme.primary_foreground)
                    })
                    .disabled(!enabled)
                    .on_click(move |_, _, cx| used(cx))
                    .into_any_element()
            }
            Part::Checkbox { id, label, checked } => {
                let used = self.uses(id, !checked, cx);
                let name = named(id, "check");
                div()
                    .id(name.clone())
                    .debug_selector(move || name.to_string())
                    .role(Role::CheckBox)
                    .aria_label(SharedString::from(label.clone()))
                    .flex()
                    .items_center()
                    .max_w_full()
                    .gap(zoomed(cx, SPACE_2))
                    .text_size(zoomed(cx, TEXT_BODY))
                    .child(check_box(PART_CHECK, *checked, false, cx))
                    .child(div().min_w_0().child(label.clone()))
                    .when(enabled, |this| {
                        this.cursor_pointer().on_click(move |_, _, cx| used(cx))
                    })
                    .into_any_element()
            }
            Part::Input {
                id,
                label,
                value,
                placeholder,
            } => {
                let input = self.field(id, value, placeholder, window, cx);
                let name = named(id, "input");
                let field = div()
                    .debug_selector(move || name.to_string())
                    .w(zoomed(cx, PART_FIELD))
                    .max_w_full()
                    .child(Input::new(&input).disabled(!enabled));
                labeled(label, field, cx)
            }
            Part::Select {
                id,
                label,
                value,
                choices,
            } => {
                let choices = choices
                    .iter()
                    .map(|choice| (choice.value.clone().into(), choice.label.clone().into()))
                    .collect::<Vec<_>>();
                let name = named(id, "select");
                let current = SharedString::from(value.clone());
                let select = if enabled {
                    let (view, part) = (cx.weak_entity(), id.clone());
                    let pick = move |value: SharedString, cx: &mut App| {
                        let (part, value) = (part.clone(), value.to_string().into());
                        view.update(cx, |_, cx| cx.emit(Act::Used { part, value }))
                            .ok();
                    };
                    parts::select(name.clone(), PART_FIELD, choices, current, pick, cx)
                } else {
                    parts::select_waiting(name.clone(), PART_FIELD, &choices, &current, cx)
                };
                let field = div().debug_selector(move || name.to_string()).child(select);
                labeled(label, field, cx)
            }
            Part::Link { label, target } => self.link(label, target, cx),
            _ => notice(t("community.part.unknown"), "plugin-unknown", cx),
        }
    }

    /// Um endereço da web mostra o site ao lado e o resto na dica: quem clica
    /// sabe para onde vai.
    fn link(&self, label: &str, target: &str, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (link, muted) = (theme.link, theme.muted_foreground);
        let site = site(target).map(shown_site);
        let web = site.is_some();
        let note = !web && !target.contains(':');
        let row = div()
            .id(SharedString::from(format!("plugin-link-{target}")))
            .debug_selector(|| "plugin-link".to_owned())
            .flex()
            .items_center()
            .max_w_full()
            .gap(zoomed(cx, SPACE_1P5))
            .child(div().min_w_0().truncate().child(label.to_owned()));
        if !web && !note {
            let refused = tf("community.link.refused", &[("target", target)]);
            return row
                .text_color(muted)
                .tooltip(move |window, cx| Tooltip::new(refused.clone()).build(window, cx))
                .into_any_element();
        }
        let destination = SharedString::from(target.to_owned());
        let shown = site.map(|site| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(zoomed(cx, SPACE_1))
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(muted)
                .child(site)
                .child(Icon::new(IconName::ExternalLink).size(zoomed(cx, TEXT_SMALL)))
        });
        let (view, target) = (cx.weak_entity(), target.to_owned());
        row.text_color(link)
            .children(shown)
            .tooltip(move |window, cx| Tooltip::new(destination.clone()).build(window, cx))
            .when(self.interactive, |this| {
                this.cursor_pointer().on_click(move |_, _, cx| {
                    if web {
                        cx.open_url(&target);
                    } else {
                        let act = Act::Note(target.clone());
                        view.update(cx, |_, cx| cx.emit(act)).ok();
                    }
                })
            })
            .into_any_element()
    }
}

/// Um campo com o nome dele em cima.
fn labeled(label: &str, field: Div, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .max_w_full()
        .gap(zoomed(cx, SPACE_1))
        .when(!label.is_empty(), |this| {
            this.child(
                div()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(cx.theme().secondary_foreground)
                    .child(label.to_owned()),
            )
        })
        .child(field)
        .into_any_element()
}

/// Se a parte divide a linha com as vizinhas do mesmo tipo.
fn is_inline(part: &Shown) -> bool {
    matches!(part, Shown::Control(part) if !matches!(part, Part::Unknown))
}

impl Render for ContentView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let zoom = app::settings(cx).appearance.zoom;
        self.follow_scale(window.scale_factor() * zoom, cx);
        // Fora de `self`, para os campos poderem ser criados no caminho.
        let shown = std::mem::take(&mut self.parts);
        let mut lines: Vec<AnyElement> = Vec::new();
        let mut inline: Vec<AnyElement> = Vec::new();
        let close = |inline: &mut Vec<AnyElement>, lines: &mut Vec<AnyElement>, cx: &App| {
            if !inline.is_empty() {
                let controls = div()
                    .flex()
                    .flex_wrap()
                    .items_end()
                    .gap(zoomed(cx, SPACE_2))
                    // O clique num campo não põe o cursor da nota no bloco.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .children(inline.drain(..));
                lines.push(controls.into_any_element());
            }
        };
        for (ix, part) in shown.iter().enumerate() {
            if !is_inline(part) {
                close(&mut inline, &mut lines, cx);
            }
            let element = match part {
                Shown::Text(text, style) => self.text(text, *style, cx),
                Shown::Markdown(text) => text.clone().into_any_element(),
                Shown::Picture(shown) => picture(ix, shown, cx),
                Shown::Refused(why) => notice(refusal(why), "plugin-refused", cx),
                Shown::List(items) => self.list(ix, items, cx),
                Shown::Table(columns, lines) => table(ix, columns, lines, cx),
                Shown::Control(part) => self.control(part, window, cx),
            };
            if is_inline(part) {
                inline.push(element);
            } else {
                lines.push(element);
            }
        }
        close(&mut inline, &mut lines, cx);
        self.parts = shown;
        if self.cut {
            lines.push(notice(t("community.part.cut"), "plugin-cut", cx));
        }
        div()
            .debug_selector(|| "plugin-content".to_owned())
            .w_full()
            .flex()
            .flex_col()
            .gap(zoomed(cx, SPACE_2))
            .children(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::shown_site;

    #[test]
    fn a_long_site_shows_who_owns_it() {
        assert_eq!(shown_site("exemplo.org"), "exemplo.org");
        let shown = shown_site(&format!("banco.com.{}.mal.example", "a".repeat(50)));
        assert!(shown.starts_with('…') && shown.ends_with(".mal.example"));
        assert!(!shown.contains("banco"));
    }
}
