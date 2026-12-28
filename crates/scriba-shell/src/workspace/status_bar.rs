//! A barra de estado: indicadores das vistas, salvo, posição, palavras e o que
//! os plugins dizem da nota.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use scriba_core::text_stats;

use super::Workspace;
use super::bar_menu::bar_menu;
use super::note_view::NoteStats;
use super::status_items::note_status;
use super::tabs::Content;
use crate::app;
use crate::i18n::{t, tf};
use crate::settings::bars::Bar;
use crate::theme::metrics::{SPACE_1P5, SPACE_3, STATUS_BAR_HEIGHT};
use crate::views::host;

impl Workspace {
    /// À direita, numa vista: o que a feature dela registrou.
    fn view_status(&self, cx: &App) -> Option<AnyElement> {
        let Content::View(id) = self.panes.active()?.content else {
            return None;
        };
        host::render_view_status(id, self.views.get(id)?, cx)
    }

    /// O workspace ativo; o clique lista os salvos e oferece salvar. Some sem nenhum salvo.
    fn render_workspace_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let store = self.store.read(cx);
        if !self.has_workspaces(cx) || store.workspaces().is_empty() {
            return None;
        }
        let label = store
            .active_workspace()
            .map_or_else(|| t("status.workspace_none"), |name| name.to_owned().into());
        let names: Vec<String> = store.workspaces().keys().cloned().collect();
        let workspace = cx.weak_entity();
        let named = format!("status-workspace-{label}");
        Some(
            div()
                .debug_selector(|| "status-workspace".to_owned())
                .child(
                    div().debug_selector(move || named.clone()).child(
                        Button::new("status-workspace")
                            .ghost()
                            .xsmall()
                            .label(label)
                            .dropdown_menu(move |menu, _, _| {
                                let save = workspace.clone();
                                let menu = names.iter().fold(menu, |menu, name| {
                                    let (workspace, name) = (workspace.clone(), name.clone());
                                    menu.item(PopupMenuItem::new(name.clone()).on_click(
                                        move |_, window, cx| {
                                            let name = name.clone();
                                            workspace
                                                .update(cx, |this, cx| {
                                                    this.load_workspace(name, window, cx)
                                                })
                                                .ok();
                                        },
                                    ))
                                });
                                menu.separator().item(
                                    PopupMenuItem::new(t("cmd.workspace_save")).on_click(
                                        move |_, window, cx| {
                                            save.update(cx, |this, cx| {
                                                this.prompt_save_workspace(window, cx)
                                            })
                                            .ok();
                                        },
                                    ),
                                )
                            }),
                    ),
                )
                .into_any_element(),
        )
    }

    /// Sempre presente com um vault aberto; sem nota, conta as notas do vault.
    pub(super) fn render_status(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let indicators = host::render_status_items(window, cx);
        let workspace = self.render_workspace_status(cx);
        let autosave = app::settings(cx).autosave;
        let note = self.active_note();
        let state = note
            .map(|note| !(note.document.is_dirty() && (!autosave || note.failed || note.blocked)));
        // Com a vista própria do arquivo à frente, o texto escondido não se conta.
        let own = note
            .and_then(|note| note.custom.as_ref())
            .filter(|custom| !custom.shows_text(cx));
        let text = note.filter(|_| own.is_none());
        let own_items = own.map_or_else(Vec::new, |custom| custom.status(cx));
        let stats = text.map(|note| note.view.read(cx).stats().clone());
        let words = stats.as_ref().map(words_item);
        let reading = stats.as_ref().filter(|stats| stats.words > 0).map(|stats| {
            let minutes = text_stats::reading_minutes(stats.words);
            div()
                .debug_selector(|| "status-reading".to_owned())
                .child(tf("status.reading", &[("count", &minutes.to_string())]))
        });
        let cursor = text
            .and_then(|note| note.view.read(cx).cursor())
            .map(|(line, column)| {
                tf(
                    "status.cursor",
                    &[("line", &line.to_string()), ("column", &column.to_string())],
                )
            });
        let indicators = (!indicators.is_empty()).then(|| {
            div()
                .debug_selector(|| "status-indicators".to_owned())
                .h_flex()
                .gap(app::zoomed(cx, 18.))
                .children(indicators)
        });
        let saved = state.map(|saved| {
            div()
                .debug_selector(|| "status-saved".to_owned())
                .h_flex()
                .gap(app::zoomed(cx, SPACE_1P5))
                .when(saved, |this| {
                    this.child(Icon::new(IconName::Check).size(app::zoomed(cx, 14.)))
                })
                .child(t(if saved {
                    "status.saved"
                } else {
                    "status.unsaved"
                }))
                .into_any_element()
        });
        // Sem nota, a barra diz o que a vista em foco conta ou quantas notas o vault tem.
        let vault_notes = note.is_none().then(|| {
            self.view_status(cx).unwrap_or_else(|| {
                let count = self
                    .index
                    .read(cx)
                    .data()
                    .files()
                    .filter(|path| path.is_note())
                    .count();
                let key = if count == 1 {
                    "status.vault_note"
                } else {
                    "status.vault_notes"
                };
                div()
                    .debug_selector(move || format!("status-vault-notes-{count}"))
                    .child(tf(key, &[("count", &count.to_string())]))
                    .into_any_element()
            })
        });
        let cursor = cursor.map(|text| {
            div()
                .debug_selector(|| "status-cursor".to_owned())
                .child(text)
                .into_any_element()
        });
        let path = note.map(|note| note.path.clone());
        let note_items: Vec<(&str, Option<AnyElement>)> = path.map_or_else(Vec::new, |path| {
            let context = self.panel_context(cx);
            note_status(cx)
                .into_iter()
                .map(|item| (item.id, (item.render)(&path, &context, cx)))
                .collect()
        });
        let configured = app::settings(cx).status_bar.clone();
        let left = arranged(
            configured.as_deref(),
            vec![
                ("saved", saved),
                ("workspace", workspace),
                ("indicators", indicators.map(IntoElement::into_any_element)),
            ],
        );
        let mut right = vec![
            ("cursor", cursor),
            ("words", words.map(IntoElement::into_any_element)),
            ("reading_time", reading.map(IntoElement::into_any_element)),
        ];
        right.extend(note_items);
        let right = arranged(configured.as_deref(), right);
        let theme = cx.theme();
        let bar = div()
            .debug_selector(|| "status-bar".to_owned())
            .id("status-bar")
            .context_menu(bar_menu(Bar::Status, None))
            .h_flex()
            .flex_none()
            .w_full()
            .h(app::zoomed(cx, STATUS_BAR_HEIGHT))
            .px(app::zoomed(cx, SPACE_3))
            .gap(app::zoomed(cx, 18.))
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.status_bar)
            .text_sm()
            .text_color(theme.secondary_foreground)
            .children(left)
            .when(!self.index.read(cx).is_ready(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "status-indexing".to_owned())
                        .child(t("status.indexing")),
                )
            })
            .child(div().flex_1())
            .children(own_items.into_iter().map(file_item))
            .children(right)
            .children(vault_notes);
        bar.into_any_element()
    }
}

/// Os itens de um grupo na ordem configurada; cada grupo mantém o seu lado da barra.
fn arranged(
    configured: Option<&[String]>,
    mut items: Vec<(&'static str, Option<AnyElement>)>,
) -> Vec<AnyElement> {
    let ids: Vec<&'static str> = items.iter().map(|(id, _)| *id).collect();
    Bar::Status
        .arrange(configured, &ids)
        .into_iter()
        .filter_map(|id| {
            let element = items.iter_mut().find(|(known, _)| *known == id)?.1.take()?;
            Some(
                div()
                    .id(id)
                    .context_menu(bar_menu(Bar::Status, Some(id)))
                    .child(element)
                    .into_any_element(),
            )
        })
        .collect()
}

fn file_item(text: SharedString) -> Div {
    let selector = format!("status-file-{text}");
    div().debug_selector(move || selector.clone()).child(text)
}

/// "182 palavras", ou "3 de 182 palavras · 20 caracteres" com seleção.
fn words_item(stats: &NoteStats) -> Div {
    let total = stats.words;
    let (selector, text) = match stats.selection {
        Some((words, chars)) => (
            format!("status-selection-{words}"),
            tf(
                "status.selection",
                &[
                    ("count", &words.to_string()),
                    ("total", &total.to_string()),
                    ("chars", &chars.to_string()),
                ],
            ),
        ),
        None => {
            let key = if total == 1 {
                "status.word"
            } else {
                "status.words"
            };
            (
                format!("status-words-{total}"),
                tf(key, &[("count", &total.to_string())]),
            )
        }
    };
    div().debug_selector(move || selector.clone()).child(text)
}
