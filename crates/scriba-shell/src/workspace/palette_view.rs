//! Desenho da paleta: o campo, as linhas em seções, "Criar" à parte e o rodapé
//! de teclas.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::{
    CONTEXT, ConfirmSelected, Dismiss, Entry, Palette, Pick, SelectNext, SelectPrevious, Source,
    TogglePin,
};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::keycaps::{key_hints, keycaps, keys};
use crate::theme::metrics::*;
use crate::workspace::file_kinds::file_kinds;

const RUN_HINTS: [(&[&str], &str); 3] = [
    (&["↑", "↓"], "palette.hint.navigate"),
    (&["Enter"], "palette.hint.run"),
    (&["Esc"], "palette.hint.close"),
];
const OPEN_HINTS: [(&[&str], &str); 3] = [
    (&["↑", "↓"], "palette.hint.navigate"),
    (&["Enter"], "palette.hint.open"),
    (&["Esc"], "palette.hint.close"),
];
const PICK_HINTS: [(&[&str], &str); 3] = [
    (&["↑", "↓"], "palette.hint.navigate"),
    (&["Enter"], "palette.hint.select"),
    (&["Esc"], "palette.hint.close"),
];

/// Os trechos casados do caminho que caem em `name`, o começo do nome do
/// arquivo, contados a partir dele.
fn name_marks(path: &VaultPath, name: &str, matches: &[Range<usize>]) -> Vec<Range<usize>> {
    let start = path.as_str().rfind('/').map_or(0, |slash| slash + 1);
    matches
        .iter()
        .filter(|range| range.start >= start && range.end <= start + name.len())
        .map(|range| range.start - start..range.end - start)
        .collect()
}

/// A pasta da nota, com os níveis espaçados ("Diário / antigos").
fn folder_of(path: &VaultPath) -> Option<SharedString> {
    path.parent()
        .map(|folder| folder.as_str().replace('/', " / ").into())
}

/// O nome com o trecho casado em negrito e sublinhado no destaque; o resto,
/// havendo trecho, fica apagado.
fn marked(text: SharedString, marks: &[Range<usize>], cx: &App) -> StyledText {
    let theme = cx.theme();
    let style = HighlightStyle {
        color: Some(theme.foreground),
        font_weight: Some(FontWeight::SEMIBOLD),
        underline: Some(UnderlineStyle {
            thickness: px(2.),
            color: Some(theme.ring),
            wavy: false,
        }),
        ..HighlightStyle::default()
    };
    let highlights = marks
        .iter()
        .filter(|range| text.get((*range).clone()).is_some())
        .map(|range| (range.clone(), style))
        .collect::<Vec<_>>();
    StyledText::new(text).with_highlights(highlights)
}

/// Texto miúdo apagado, à direita do nome: área do comando, pasta ou dica.
fn detail(text: SharedString, cx: &App) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

impl Palette {
    fn render_field(&self, cx: &App) -> Div {
        let theme = cx.theme();
        // O texto de ajuda fica um pouco depois do cursor, como no desenho; o
        // campo próprio o poria colado nele.
        let placeholder = self.query.read(cx).value().is_empty().then(|| {
            div()
                .absolute()
                .left(zoomed(cx, PALETTE_PLACEHOLDER))
                .text_size(zoomed(cx, PALETTE_FIELD_TEXT))
                .text_color(theme.muted_foreground)
                .child(self.placeholder.clone())
        });
        div()
            .h_flex()
            .flex_none()
            .h(zoomed(cx, PALETTE_FIELD))
            .px(zoomed(cx, PALETTE_INSET))
            .gap(zoomed(cx, SPACE_3))
            .border_b_1()
            .border_color(theme.border)
            .child(
                // A paleta mostra ⌘; as listas de notas e pastas, a lupa.
                Icon::new(match self.source {
                    Source::Commands(_) => IconName::Command,
                    _ => IconName::Search,
                })
                .size(zoomed(cx, 18.))
                .text_color(theme.muted_foreground),
            )
            .child(
                div()
                    .relative()
                    .h_flex()
                    .flex_1()
                    .child(
                        Styled::h(Input::new(&self.query), zoomed(cx, PALETTE_FIELD))
                            .appearance(false)
                            .flex_1()
                            .p_0()
                            .text_size(zoomed(cx, PALETTE_FIELD_TEXT))
                            // O cursor do campo tem 0,85 da linha: 22 px.
                            .line_height(zoomed(cx, PALETTE_FIELD_LINE)),
                    )
                    .children(placeholder),
            )
            .child(keys(["Esc"], cx))
    }

    fn render_entry(&self, index: usize, entry: &Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let (muted, secondary) = (theme.muted_foreground, theme.secondary_foreground);
        let name_line = zoomed(cx, PALETTE_NAME_LINE);
        let icon = |name: IconName, size: f32| {
            Icon::new(name)
                .size(zoomed(cx, size))
                .text_color(muted)
                .into_any_element()
        };
        let kinds = file_kinds(cx);
        let named = |path: &VaultPath, matches: &[Range<usize>]| {
            let name = kinds.listed_name(path);
            let marks = name_marks(path, name, matches);
            let name = name.to_owned().into();
            div()
                .min_w_0()
                .truncate()
                .line_height(name_line)
                // 2 px embaixo sobem o nome 1 px, para a linha de base da pasta.
                .pb(px(2.))
                .when(!marks.is_empty(), |this| this.text_color(secondary))
                .child(marked(name, &marks, cx))
                .into_any_element()
        };
        let text = move |text: SharedString| {
            div()
                .min_w_0()
                .truncate()
                .line_height(name_line)
                .child(text)
                .into_any_element()
        };
        let (height, parts): (f32, Vec<AnyElement>) = match entry {
            Entry::Command { id, title, keys } => {
                let pinned = crate::app::settings(cx)
                    .palette
                    .pinned
                    .iter()
                    .any(|p| p == id);
                // Fixados não repetem a área.
                let area = match pinned {
                    true => SharedString::default(),
                    false => t(&format!(
                        "settings.keyboard.area.{}",
                        crate::commands::area_of(id)
                    )),
                };
                (
                    PALETTE_ROW,
                    [
                        (pinned || self.hovered == Some(index))
                            .then(|| self.render_pin(id, pinned, cx)),
                        Some(text(title.clone())),
                        Some(
                            detail(area, cx)
                                .line_height(zoomed(cx, PALETTE_AREA_LINE))
                                .into_any_element(),
                        ),
                        keys.as_ref()
                            .map(|keys| keycaps(keys, cx).into_any_element()),
                    ]
                    .into_iter()
                    .flatten()
                    .collect(),
                )
            }
            Entry::Note(path, matches) => (
                PALETTE_NOTE_ROW,
                vec![
                    icon(kinds.icon(path), PALETTE_NOTE_ICON),
                    named(path, matches),
                    detail(folder_of(path).unwrap_or_default(), cx)
                        .text_right()
                        .into_any_element(),
                ],
            ),
            Entry::File(path) => (
                PALETTE_NOTE_ROW,
                vec![
                    icon(kinds.icon(path), PALETTE_NOTE_ICON),
                    named(path, &[]),
                    detail(folder_of(path).unwrap_or_default(), cx)
                        .text_right()
                        .into_any_element(),
                ],
            ),
            Entry::Url(url) => (
                PALETTE_NOTE_ROW,
                vec![
                    icon(IconName::ExternalLink, PALETTE_NOTE_ICON),
                    text(tf("link.pick.url", &[("url", url)])),
                ],
            ),
            Entry::Unlink => (
                PALETTE_NOTE_ROW,
                vec![
                    icon(IconName::X, PALETTE_NOTE_ICON),
                    text(t("link.pick.remove")),
                ],
            ),
            Entry::Create(path) => {
                let name = path.as_str().strip_suffix(".md").unwrap_or(path.as_str());
                let hint = match path.parent() {
                    Some(folder) => tf("quickopen.create.in", &[("folder", folder.as_str())]),
                    None => t("quickopen.create.root"),
                };
                (
                    PALETTE_NOTE_ROW,
                    vec![
                        icon(IconName::FilePlus, 15.),
                        text(tf("quickopen.create", &[("name", name)])),
                        detail(hint, cx).text_right().into_any_element(),
                    ],
                )
            }
            Entry::Folder(_, label) => (
                PALETTE_NOTE_ROW,
                vec![icon(IconName::Folder, 15.), text(label.clone())],
            ),
            Entry::Workspace(name) => (PALETTE_NOTE_ROW, vec![text(name.clone().into())]),
        };
        let selected = crate::theme::selected(cx);
        div()
            .id(("palette-row", index))
            .h_flex()
            .flex_none()
            .w_full()
            .h(zoomed(cx, height))
            .px(zoomed(cx, SPACE_3))
            .gap(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_MD))
            .text_size(zoomed(cx, TEXT_LARGE))
            .when(index == self.selected, |this| this.bg(selected))
            .children(parts)
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                if *hovered {
                    this.hovered = Some(index);
                } else if this.hovered == Some(index) {
                    this.hovered = None;
                }
                cx.notify();
            }))
            // Só o mouse que anda muda o destaque: a lista que muda sob ele
            // parado (depois de fixar) deixa o destaque no comando.
            .on_mouse_move(cx.listener(move |this, _, _, cx| this.select(index, false, cx)))
            .on_click(cx.listener(move |this, _, window, cx| this.confirm(index, window, cx)))
    }

    /// O alfinete da linha: fixo nos comandos fixados, e na linha sob o mouse
    /// para fixar. O clique nele não executa o comando.
    fn render_pin(&self, id: &'static str, pinned: bool, cx: &mut Context<Self>) -> AnyElement {
        let tooltip = t(if pinned {
            "palette.unpin"
        } else {
            "palette.pin"
        });
        div()
            .id(id)
            .flex_none()
            .child(
                Icon::new(IconName::Pin)
                    .size(zoomed(cx, 14.))
                    .text_color(cx.theme().muted_foreground),
            )
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_pin(id, cx);
            }))
            .into_any_element()
    }

    fn render_heading(heading: SharedString, cx: &App) -> Div {
        div()
            .flex_none()
            .pt(zoomed(cx, SPACE_3))
            .pb(zoomed(cx, SPACE_1))
            .px(zoomed(cx, SPACE_3))
            .text_caption()
            .text_color(cx.theme().muted_foreground)
            .child(heading)
    }

    fn render_footer(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let hints = match self.source {
            Source::Commands(_) => &RUN_HINTS,
            Source::Notes(_, Pick::Open) => &OPEN_HINTS,
            _ => &PICK_HINTS,
        };
        div()
            .debug_selector(|| "palette-footer".to_owned())
            .h_flex()
            .flex_none()
            .h(zoomed(cx, PALETTE_FOOTER))
            .px(zoomed(cx, PALETTE_INSET))
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            // Dentro da borda de 1 px do cartão, que não recorta os filhos.
            .rounded_b(px(RADIUS_XL - 1.))
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(theme.muted_foreground)
            .child(key_hints(hints, cx))
    }
}

impl Render for Palette {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = zoomed(cx, SPACE_1P5);
        let creates = |(_, entries): &(Option<SharedString>, Vec<Entry>)| {
            entries
                .iter()
                .all(|entry| matches!(entry, Entry::Create(_)))
        };
        let split = match self.shown.last() {
            Some(section) if creates(section) => self.shown.len() - 1,
            _ => self.shown.len(),
        };
        // Linhas da lista que rola, com o índice de cada uma entre os filhos
        // dela (os títulos contam), para trazer a linha em destaque à vista.
        let mut index = 0;
        let mut listed = Vec::new();
        let mut selected_child = None;
        for (heading, entries) in &self.shown[..split] {
            if let Some(heading) = heading {
                listed.push(Self::render_heading(heading.clone(), cx).into_any_element());
            }
            for entry in entries {
                if index == self.selected {
                    selected_child = Some(listed.len());
                }
                listed.push(self.render_entry(index, entry, cx).into_any_element());
                index += 1;
            }
        }
        let empty = index == 0;
        let below: Vec<AnyElement> = self.shown[split..]
            .iter()
            .flat_map(|(_, entries)| entries)
            .map(|entry| {
                index += 1;
                self.render_entry(index - 1, entry, cx).into_any_element()
            })
            .collect();
        if std::mem::take(&mut self.reveal)
            && let Some(child) = selected_child
        {
            self.scroll.scroll_to_item(child);
        }
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let empty_text = match self.source {
            Source::Commands(_) => t("palette.empty"),
            Source::Notes(..) => t("quickopen.empty"),
            Source::Files(ref pick) => t(pick.empty),
            Source::Folders(_) => t("move.empty"),
            Source::Workspaces(..) => t("workspace.empty"),
        };
        div()
            .key_context(CONTEXT)
            .v_flex()
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.pin_selected(cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.select_by(-1, cx)))
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.select_by(1, cx)))
            .on_action(cx.listener(|this, _: &ConfirmSelected, window, cx| {
                this.confirm(this.selected, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.dismiss(window, cx)))
            .child(self.render_field(cx))
            .child(
                div()
                    .id("palette-list")
                    .v_flex()
                    .max_h(zoomed(cx, PALETTE_LIST_MAX))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .px(inset)
                    .when(below.is_empty(), |this| this.pb(zoomed(cx, SPACE_2)))
                    .children(listed)
                    .when(empty, |this| {
                        this.child(
                            div()
                                .py(zoomed(cx, SPACE_6))
                                .text_center()
                                .text_color(muted)
                                .child(empty_text),
                        )
                    }),
            )
            .when(!below.is_empty(), |this| {
                this.child(
                    div()
                        .flex_none()
                        .h(px(1.))
                        .my(zoomed(cx, SPACE_1P5))
                        .bg(border),
                )
                .child(
                    div()
                        .v_flex()
                        .px(inset)
                        .pb(zoomed(cx, SPACE_2))
                        .children(below),
                )
            })
            .child(self.render_footer(cx))
    }
}
