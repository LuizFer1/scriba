//! A barra de estado: indicadores das vistas, cronômetro avulso e atualização.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::note_view::NoteMode;
use crate::app;
use crate::i18n::{t, tf};
use crate::update;
use crate::views::{Services, TIMERS_VIEW, clock, host};
use scriba_core::text_stats;

impl Workspace {
    /// O cronômetro avulso (D18), que não está entre os indicadores das vistas:
    /// aparece enquanto corre ou guarda um tempo.
    pub(super) fn render_stopwatch_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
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
    pub(super) fn render_status(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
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
            let count = text_stats::words(note.document.text());
            let key = if count == 1 {
                "status.word"
            } else {
                "status.words"
            };
            div()
                .debug_selector(|| format!("status-words-{count}"))
                .child(tf(key, &[("count", &count.to_string())]))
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
            .h(app::zoomed(cx, 28.))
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
}
