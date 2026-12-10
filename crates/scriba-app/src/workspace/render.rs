//! O desenho da janela: barra de título, trilho, barras laterais, painéis com
//! abas, barra de estado e a tela de primeira execução.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::resizable::{h_resizable, resizable_panel};
use gpui_kit::component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, StyledExt as _, TitleBar,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::note_view::{NoteMode, count_words};
use super::panels::{Placement, ViewRegistry, ViewSpec};
use super::tabs::{Content, Tab};
use crate::app;
use crate::commands::display_keys;
use crate::commands::shell::{Commands, KEY_CONTEXT};
use crate::i18n::{t, tf};
use crate::update;
use crate::views::{Services, TIMERS_VIEW, clock, host};

const RAIL_WIDTH: f32 = 44.;
const TAB_BAR_HEIGHT: f32 = 34.;

/// Uma aba sendo arrastada.
#[derive(Clone)]
struct DraggedTab {
    pane: usize,
    index: usize,
    title: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px_3()
            .py_1()
            .rounded(theme.radius)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .text_sm()
            .child(self.title.clone())
    }
}

fn views(placement: Placement, cx: &App) -> Vec<ViewSpec> {
    cx.global::<ViewRegistry>().placed(placement).collect()
}

/// O atalho de um comando, para mostrar ao lado do texto.
fn shortcut(command: &str, cx: &App) -> Option<String> {
    cx.global::<Commands>()
        .keymap
        .keys_for(command)
        .map(display_keys)
}

impl Workspace {
    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self.vault.read(cx).name();
        let has_vault = name.is_some();
        TitleBar::new()
            // No Linux o botão de fechar remove a janela sem passar por
            // `on_window_should_close`: perguntar aqui também.
            .on_close_window(cx.listener(|this, _, window, cx| {
                if this.request_window_close(window, cx) {
                    window.remove_window();
                }
            }))
            .child(
                div()
                    .h_flex()
                    .gap_1()
                    .when(has_vault, |this| {
                        this.child(
                            Button::new("toggle-sidebar")
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(IconName::PanelLeft))
                                .tooltip(t("titlebar.toggle_sidebar"))
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
                        )
                    })
                    .child(match name {
                        Some(name) => Button::new("switch-vault")
                            .ghost()
                            .xsmall()
                            .label(name)
                            .tooltip(t("titlebar.switch_vault"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_vault(window, cx)),
                            )
                            .into_any_element(),
                        None => div().text_sm().child("Scriba").into_any_element(),
                    }),
            )
            .child(div().h_flex().pr_1().when(has_vault, |this| {
                this.child(
                    Button::new("toggle-right-sidebar")
                        .ghost()
                        .xsmall()
                        .icon(Icon::new(IconName::PanelRight))
                        .tooltip(t("titlebar.toggle_right_sidebar"))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_right_sidebar(cx))),
                )
            }))
    }

    fn render_rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |spec: ViewSpec, selected: bool, cx: &mut Context<Self>| {
            Button::new(SharedString::from(format!("rail-{}", spec.id)))
                .ghost()
                .selected(selected)
                .icon(Icon::new(spec.icon))
                .tooltip(t(spec.title_key))
                .on_click(cx.listener(move |this, _, window, cx| {
                    if spec.placement == Placement::Left
                        && this.left_open
                        && this.left_view == spec.id
                    {
                        this.toggle_sidebar(cx);
                    } else {
                        this.open_view(spec.id, window, cx);
                    }
                }))
        };
        let top: Vec<Button> = views(Placement::Left, cx)
            .into_iter()
            .map(|spec| {
                let selected = self.left_open && self.left_view == spec.id;
                button(spec, selected, cx)
            })
            .collect();
        let bottom: Vec<Button> = views(Placement::Main, cx)
            .into_iter()
            .map(|spec| {
                let selected = self
                    .panes
                    .active()
                    .is_some_and(|tab| matches!(tab.content, Content::View(id) if id == spec.id));
                button(spec, selected, cx)
            })
            .collect();
        let theme = cx.theme();
        div()
            .v_flex()
            .flex_none()
            .w(px(RAIL_WIDTH))
            .h_full()
            .items_center()
            .py_2()
            .gap_1()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.sidebar)
            .children(top)
            .child(div().flex_1())
            .children(bottom)
    }

    fn render_right(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let specs = views(Placement::Right, cx);
        let current = self
            .right_view
            .or_else(|| specs.first().map(|spec| spec.id));
        let content = current.and_then(|id| self.view(id, window, cx));
        let tabs: Vec<Button> = specs
            .into_iter()
            .map(|spec| {
                Button::new(SharedString::from(format!("right-{}", spec.id)))
                    .ghost()
                    .xsmall()
                    .selected(current == Some(spec.id))
                    .label(t(spec.title_key))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.open_view(spec.id, window, cx)),
                    )
            })
            .collect();
        let theme = cx.theme();
        div()
            .v_flex()
            .size_full()
            .bg(theme.sidebar)
            .map(|this| match content {
                Some(view) => this
                    .child(div().h_flex().flex_wrap().p_1().gap_1().children(tabs))
                    .child(div().flex_1().min_h_0().child(view)),
                None => this.child(
                    div()
                        .p_3()
                        .text_color(theme.muted_foreground)
                        .child(t("right_panel.empty")),
                ),
            })
            .into_any_element()
    }

    fn render_tab(
        &self,
        pane: usize,
        index: usize,
        active: bool,
        tab: &Tab,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = tab.id;
        let title = tab.title(cx);
        let unsaved = tab.shows_unsaved(app::settings(cx).autosave);
        let theme = cx.theme();
        let (hover, current) = (theme.accent, theme.tab_active);
        let drag = DraggedTab {
            pane,
            index,
            title: title.clone(),
        };
        div()
            .id(("tab", id as usize))
            .h_flex()
            .flex_none()
            .h_full()
            .max_w(px(220.))
            .gap_1p5()
            .pl_3()
            .pr_1()
            .border_r_1()
            .border_color(theme.border)
            .text_color(theme.muted_foreground)
            .hover(|style| style.bg(hover))
            .when(active, |this| this.bg(current).text_color(theme.foreground))
            .child(div().min_w_0().truncate().child(title))
            .when(unsaved, |this| {
                this.child(
                    div()
                        .flex_none()
                        .size(px(7.))
                        .rounded_full()
                        .bg(theme.primary),
                )
            })
            .child(
                Button::new(("tab-close", id as usize))
                    .ghost()
                    .xsmall()
                    .icon(Icon::new(IconName::X))
                    .tooltip(t("menu.close_tab"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_tab(id, window, cx);
                    })),
            )
            .on_click(
                cx.listener(move |this, _, window, cx| this.activate_tab(pane, index, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |this, _, window, cx| {
                    // Senão o clique leva o foco para a janela depois que a
                    // próxima nota o recebeu.
                    window.prevent_default();
                    this.close_tab(id, window, cx)
                }),
            )
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
            .on_drop(cx.listener(move |this, drag: &DraggedTab, window, cx| {
                this.move_tab((drag.pane, drag.index), pane, index, window, cx)
            }))
            .into_any_element()
    }

    fn render_empty(&self, cx: &mut Context<Self>) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let action = |id: &'static str, command: &'static str, cx: &mut Context<Self>| {
            let label = t(match command {
                "note.new" => "cmd.note_new",
                "note.quick_open" => "cmd.quick_open",
                _ => "cmd.palette",
            });
            Button::new(id)
                .ghost()
                .small()
                .child(div().child(label))
                .children(shortcut(command, cx).map(|keys| {
                    div()
                        .pl_2()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(keys)
                }))
                .on_click(cx.listener(move |this, _, window, cx| {
                    crate::commands::shell::run(this, command, window, cx)
                }))
        };
        let actions = [
            action("empty-new", "note.new", cx),
            action("empty-open", "note.quick_open", cx),
            action("empty-palette", "palette.open", cx),
        ];
        div()
            .v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .gap_1()
            .child(div().text_lg().font_semibold().child(t("empty.title")))
            .child(div().pb_3().text_color(muted).child(t("empty.subtitle")))
            .children(actions)
            .into_any_element()
    }

    fn render_pane(
        &mut self,
        pane: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(state) = self.panes.panes().get(pane) else {
            return div().into_any_element();
        };
        let active = state.active;
        let count = state.items.len();
        let tabs: Vec<AnyElement> = state
            .items
            .iter()
            .enumerate()
            .map(|(index, tab)| self.render_tab(pane, index, index == active, tab, cx))
            .collect();
        let content = match state.items.get(active).map(|tab| &tab.content) {
            Some(Content::Note(note)) => note.view.clone().into_any_element(),
            Some(Content::View(id)) => {
                let id = *id;
                match self.view(id, window, cx) {
                    Some(view) => view.into_any_element(),
                    None => div().into_any_element(),
                }
            }
            None => self.render_empty(cx),
        };
        let theme = cx.theme();
        let hover = theme.accent;
        div()
            .id(("pane", pane))
            .v_flex()
            .size_full()
            .min_w_0()
            .capture_any_mouse_down(
                cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)),
            )
            .when(count > 0, |this| {
                this.child(
                    div()
                        .id(("tab-bar", pane))
                        .h_flex()
                        .flex_none()
                        .w_full()
                        .h(px(TAB_BAR_HEIGHT))
                        .overflow_x_scroll()
                        .border_b_1()
                        .border_color(theme.border)
                        .bg(theme.tab_bar)
                        .children(tabs)
                        .child(
                            // Soltar no espaço vazio põe a aba no fim.
                            div()
                                .id(("tab-end", pane))
                                .flex_1()
                                .min_w(px(24.))
                                .h_full()
                                .drag_over::<DraggedTab>(move |style, _, _, _| style.bg(hover))
                                .on_drop(cx.listener(
                                    move |this, drag: &DraggedTab, window, cx| {
                                        let from = (drag.pane, drag.index);
                                        this.move_tab(from, pane, usize::MAX, window, cx)
                                    },
                                )),
                        ),
                )
            })
            .child(div().flex_1().min_h_0().overflow_hidden().child(content))
            .into_any_element()
    }

    fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let count = self.panes.panes().len();
        if count == 1 {
            return self.render_pane(0, window, cx);
        }
        let mut group = h_resizable(("panes", count));
        for pane in 0..count {
            let content = self.render_pane(pane, window, cx);
            group = group.child(
                resizable_panel().child(
                    div()
                        .size_full()
                        .when(pane > 0, |this| {
                            this.border_l_1().border_color(cx.theme().border)
                        })
                        .child(content),
                ),
            );
        }
        group.into_any_element()
    }

    fn render_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let left = self.view(self.left_view, window, cx);
        let right = self.right_open.then(|| self.render_right(window, cx));
        let main = self.render_main(window, cx);
        let rail = self.render_rail(cx).into_any_element();
        let sidebar = cx.theme().sidebar;
        div()
            .h_flex()
            .items_stretch()
            .flex_1()
            .min_h_0()
            .child(rail)
            .child(
                div().flex_1().min_w_0().h_full().child(
                    h_resizable("body")
                        .child(
                            resizable_panel()
                                .size(px(240.))
                                .size_range(px(170.)..px(480.))
                                .visible(self.left_open)
                                .child(div().size_full().bg(sidebar).children(left)),
                        )
                        .child(resizable_panel().child(main))
                        .child(
                            resizable_panel()
                                .size(px(260.))
                                .size_range(px(180.)..px(480.))
                                .visible(self.right_open)
                                .child(div().size_full().children(right)),
                        ),
                ),
            )
            .into_any_element()
    }

    /// O cronômetro avulso (D18), que não está entre os indicadores das vistas:
    /// aparece enquanto corre ou guarda um tempo.
    fn render_stopwatch_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let timers = cx.try_global::<Services>()?.timers.clone();
        let now = host::now(cx).timestamp();
        let stopwatch = timers.read(cx).stopwatch();
        let running = stopwatch.is_running();
        let seconds = stopwatch.elapsed_seconds(now);
        if !running && seconds == 0 {
            return None;
        }
        let label = format!("{}  {}", t("pomodoro.stopwatch"), clock(seconds));
        let toggle = if running {
            (IconName::Pause, "time.tray.pause_stopwatch")
        } else {
            (IconName::Play, "time.tray.start_stopwatch")
        };
        Some(
            div()
                .h_flex()
                .gap_1()
                .items_center()
                .debug_selector(|| "status-stopwatch".to_owned())
                .child(
                    div()
                        .id("status-stopwatch")
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_view(TIMERS_VIEW, window, cx)
                        }))
                        .child(label),
                )
                .child(
                    Button::new("status-stopwatch-toggle")
                        .xsmall()
                        .ghost()
                        .icon(toggle.0)
                        .tooltip(t(toggle.1))
                        .on_click(move |_, _, cx| {
                            timers.update(cx, |timers, cx| timers.toggle_stopwatch(cx));
                        }),
                )
                .into_any_element(),
        )
    }

    /// `None` quando não há o que mostrar (uma vista no lugar da nota, sem
    /// indicadores nem avisos): uma barra vazia só ocuparia espaço.
    fn render_status(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Cronômetro, pomodoro, contagem e alarmes, das vistas.
        let mut indicators = crate::views::host::render_status_items(window, cx);
        indicators.extend(self.render_stopwatch_status(cx));
        let autosave = app::settings(cx).autosave;
        let note = self.active_note();
        if note.is_none()
            && indicators.is_empty()
            && self.index.read(cx).is_ready()
            && !matches!(update::status(cx), update::Status::Ready(_))
        {
            return None;
        }
        let state = note.map(|note| {
            if note.document.is_dirty() && (!autosave || note.failed || note.blocked) {
                t("status.unsaved")
            } else {
                t("status.saved")
            }
        });
        let words = note.map(|note| {
            let count = count_words(note.document.text());
            let key = if count == 1 {
                "status.word"
            } else {
                "status.words"
            };
            tf(key, &[("count", &count.to_string())])
        });
        let cursor = note
            .and_then(|note| note.view.read(cx).cursor())
            .map(|(line, column)| {
                tf(
                    "status.cursor",
                    &[("line", &line.to_string()), ("column", &column.to_string())],
                )
            });
        let current = note.map(|note| note.view.read(cx).mode());
        let modes: Vec<Button> = current
            .into_iter()
            .flat_map(|current| {
                NoteMode::ALL.map(|mode| {
                    Button::new(mode.title_key())
                        .ghost()
                        .xsmall()
                        .selected(mode == current)
                        .label(t(mode.title_key()))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.set_mode(mode, window, cx)),
                        )
                })
            })
            .collect();
        let theme = cx.theme();
        let bar = div()
            .debug_selector(|| "status-bar".to_owned())
            .h_flex()
            .flex_none()
            .w_full()
            .h(px(28.))
            .px_3()
            .gap_4()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.status_bar)
            .text_xs()
            .text_color(theme.muted_foreground)
            .children(state)
            .when(
                matches!(update::status(cx), update::Status::Ready(_)),
                |this| {
                    this.child(
                        div().debug_selector(|| "status-update".to_owned()).child(
                            Button::new("status-update")
                                .ghost()
                                .xsmall()
                                .label(t("update.restart"))
                                .tooltip(update::describe(&update::status(cx)))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.restart_to_update(window, cx)
                                })),
                        ),
                    )
                },
            )
            .when(!self.index.read(cx).is_ready(), |this| {
                this.child(
                    div()
                        .debug_selector(|| "status-indexing".to_owned())
                        .child(t("status.indexing")),
                )
            })
            .child(div().flex_1())
            .children((!indicators.is_empty()).then(|| {
                div()
                    .debug_selector(|| "status-indicators".to_owned())
                    .h_flex()
                    .gap_2()
                    .children(indicators)
            }))
            .children(cursor)
            .children(words)
            .child(div().h_flex().gap_0p5().children(modes));
        Some(bar.into_any_element())
    }

    fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let recent = app::settings(cx).recent_vaults.clone();
        let rows: Vec<AnyElement> = recent
            .into_iter()
            .enumerate()
            .map(|(index, path)| {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let full = path.display().to_string();
                let (open, remove) = (path.clone(), path);
                let hover = cx.theme().accent;
                div()
                    .id(("recent", index))
                    .h_flex()
                    .w_full()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .hover(|style| style.bg(hover))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(full),
                            ),
                    )
                    .child(
                        Button::new(("forget", index))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(t("welcome.remove_recent"))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                app::update_settings(cx, |settings| settings.forget_vault(&remove));
                            })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_vault(open.clone(), false, None, window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let theme = cx.theme();
        let no_recent = rows.is_empty();
        div()
            .id("welcome")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .v_flex()
                    .w(px(440.))
                    .mx_auto()
                    .pt(px(96.))
                    .pb_8()
                    .gap_2()
                    .child(div().text_2xl().font_semibold().child(t("welcome.title")))
                    .child(
                        div()
                            .text_color(theme.muted_foreground)
                            .child(t("welcome.subtitle")),
                    )
                    .child(
                        div().py_3().child(
                            Button::new("open-folder")
                                .primary()
                                .icon(Icon::new(IconName::FolderOpen))
                                .label(t("welcome.open_folder"))
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.pick_vault(window, cx)),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .px_3()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(t("welcome.recent")),
                    )
                    .when(no_recent, |this| {
                        this.child(
                            div()
                                .px_3()
                                .text_color(theme.muted_foreground)
                                .child(t("welcome.no_recent")),
                        )
                    })
                    .children(rows),
            )
            .into_any_element()
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let has_vault = self.fs(cx).is_some();
        let title_bar = self.render_title_bar(cx).into_any_element();
        let body = if has_vault {
            self.render_body(window, cx)
        } else {
            self.render_welcome(cx)
        };
        let status = has_vault.then(|| self.render_status(window, cx)).flatten();
        let theme = cx.theme();
        div()
            .v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .font_family(theme.font_family.clone())
            .text_sm()
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::run_command))
            .child(title_bar)
            .child(body)
            .children(status)
    }
}
