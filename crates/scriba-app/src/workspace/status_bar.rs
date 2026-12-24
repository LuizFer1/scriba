//! A barra de estado: indicadores das vistas, cronômetro avulso, salvo, posição,
//! palavras e backlinks.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use std::collections::HashSet;

use scriba_core::text_stats;
use scriba_features::time::timelog;

use super::Workspace;
use super::bar_menu::bar_menu;
use super::note_view::NoteStats;
use super::tabs::Content;
use crate::app;
use crate::i18n::{t, tf};
use crate::settings::bars::Bar;
use crate::theme::metrics::{SPACE_1P5, SPACE_3, STATUS_BAR_HEIGHT};
use crate::ui::time::clock;
use crate::views::indicators::{indicator, indicator_button, time_text};
use crate::views::report_view::REPORT_VIEW;
use crate::views::task_panel::{TASKS_VIEW, TaskPanel};
use crate::views::timers_panel::TIMERS_VIEW;
use crate::views::{host, timers};

/// Os itens da barra de estado: id e chave do nome.
pub(crate) const STATUS_ITEMS: [(&str, &str); 7] = [
    ("saved", "status.item.saved"),
    ("workspace", "status.item.workspace"),
    ("indicators", "status.item.indicators"),
    ("cursor", "status.item.cursor"),
    ("words", "status.item.words"),
    ("reading_time", "status.item.reading_time"),
    ("backlinks", "status.item.backlinks"),
];

impl Workspace {
    /// O cronômetro avulso (D18), que não está entre os indicadores das vistas:
    /// aparece enquanto corre ou guarda um tempo.
    pub(super) fn render_stopwatch_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let timers = timers::try_shared(cx)?;
        let now = host::now(cx).timestamp();
        let stopwatch = timers.read(cx).stopwatch();
        let running = stopwatch.is_running();
        let seconds = stopwatch.elapsed_seconds(now);
        if !running && seconds == 0 {
            return None;
        }
        let (icon, tooltip) = if running {
            (IconName::Pause, "time.tray.pause_stopwatch")
        } else {
            (IconName::Play, "time.tray.start_stopwatch")
        };
        let toggle = indicator_button("status-stopwatch-toggle", icon, tooltip, cx)
            .on_click(move |_, _, cx| timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx)));
        Some(
            indicator(
                "status-stopwatch",
                IconName::Timer,
                running,
                TIMERS_VIEW,
                cx,
            )
            .gap(app::zoomed(cx, SPACE_1P5))
            .child(t("pomodoro.stopwatch"))
            .child(time_text(clock(seconds), cx))
            .child(toggle)
            .into_any_element(),
        )
    }

    /// À direita, numa vista: as tarefas abertas (as do título dela) ou onde
    /// fica o registro de tempo.
    fn view_status(&self, cx: &App) -> Option<Div> {
        let Content::View(id) = self.panes.active()?.content else {
            return None;
        };
        let (selector, text) = match id {
            TASKS_VIEW => {
                let panel = self.views.get(id)?.clone().downcast::<TaskPanel>().ok()?;
                let open = panel.read(cx).counts()[0];
                let key = if open == 1 {
                    "status.open_task"
                } else {
                    "status.open_tasks"
                };
                (
                    format!("status-open-tasks-{open}"),
                    tf(key, &[("count", &open.to_string())]),
                )
            }
            REPORT_VIEW => {
                let folder = timelog::time_dir().to_string_lossy().replace('\\', "/");
                (
                    "status-time-log".to_owned(),
                    tf("status.time_log", &[("path", &folder)]),
                )
            }
            _ => return None,
        };
        Some(div().debug_selector(move || selector.clone()).child(text))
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
        // Cronômetro, pomodoro, contagem e alarmes, das vistas.
        let mut indicators = crate::views::host::render_status_items(window, cx);
        // O cronômetro avulso vem antes das contagens, como no desenho.
        if let Some(stopwatch) = self.render_stopwatch_status(cx) {
            indicators.insert(0, stopwatch);
        }
        let workspace = self.render_workspace_status(cx);
        let autosave = app::settings(cx).autosave;
        let note = self.active_note();
        let state = note
            .map(|note| !(note.document.is_dirty() && (!autosave || note.failed || note.blocked)));
        let stats = note.map(|note| note.view.read(cx).stats().clone());
        let words = stats.as_ref().map(words_item);
        let reading = stats.as_ref().filter(|stats| stats.words > 0).map(|stats| {
            let minutes = text_stats::reading_minutes(stats.words);
            div()
                .debug_selector(|| "status-reading".to_owned())
                .child(tf("status.reading", &[("count", &minutes.to_string())]))
        });
        let backlinks = note.and_then(|note| {
            let data = self.index.read(cx).data();
            let sources: HashSet<_> = data
                .links
                .backlinks(&note.path)
                .into_iter()
                .map(|link| link.source.clone())
                .collect();
            (!sources.is_empty()).then_some(sources.len())
        });
        let backlinks = backlinks.map(|count| {
            div()
                .id("status-backlinks")
                .debug_selector(move || format!("status-backlinks-{count}"))
                .cursor_pointer()
                .on_click(
                    cx.listener(|this, _, window, cx| this.open_view("backlinks", window, cx)),
                )
                .h_flex()
                .gap(app::zoomed(cx, SPACE_1P5))
                .child(Icon::new(IconName::Link).size(app::zoomed(cx, 14.)))
                .child(tf(backlinks_key(count), &[("count", &count.to_string())]))
        });
        let cursor = note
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
            })
        });
        let cursor = cursor.map(|text| {
            div()
                .debug_selector(|| "status-cursor".to_owned())
                .child(text)
                .into_any_element()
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
        let right = arranged(
            configured.as_deref(),
            vec![
                ("cursor", cursor),
                ("words", words.map(IntoElement::into_any_element)),
                ("reading_time", reading.map(IntoElement::into_any_element)),
                ("backlinks", backlinks.map(IntoElement::into_any_element)),
            ],
        );
        let theme = cx.theme();
        let bar = div()
            .debug_selector(|| "status-bar".to_owned())
            .id("status-bar")
            .context_menu(bar_menu(Bar::Status, STATUS_ITEMS.to_vec(), None))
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
                    .context_menu(bar_menu(Bar::Status, STATUS_ITEMS.to_vec(), Some(id)))
                    .child(element)
                    .into_any_element(),
            )
        })
        .collect()
}

fn backlinks_key(count: usize) -> &'static str {
    if count == 1 {
        "status.backlinks_one"
    } else {
        "status.backlinks"
    }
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
