//! O registro de mensagens de um plugin, que anda sozinho enquanto está aberto.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::{Line, Log};
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::settings_page::parts;
use scriba_shell::theme::metrics::{SPACE_2P5, SPACE_3, SPACE_4, TEXT_SMALL};

/// De quanto em quanto tempo se procura mensagem nova: elas vêm da thread do
/// plugin, que não sabe da janela.
const LOOK: Duration = Duration::from_millis(500);
/// A partir daqui a caixa rola.
const TALLEST: f32 = 280.;
const LINE: f32 = 20.;

struct LogView {
    log: Log,
    /// Quantas mensagens havia no último desenho.
    seen: u64,
    scroll: ScrollHandle,
    _looking: Task<()>,
}

pub(super) fn view(id: &str, log: Log, window: &mut Window, cx: &mut App) -> Entity<impl Render> {
    let key = SharedString::from(format!("community-log-{id}"));
    let start = log.clone();
    let view = window.use_keyed_state(key, cx, |_, cx| LogView::new(start, cx));
    view.update(cx, |view, _| view.log = log);
    view
}

impl LogView {
    fn new(log: Log, cx: &mut Context<Self>) -> Self {
        let looking = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                let looked = this.update(cx, |this: &mut Self, cx| {
                    if this.log.written() != this.seen {
                        cx.notify();
                    }
                });
                if looked.is_err() {
                    return;
                }
            }
        });
        Self {
            log,
            seen: 0,
            scroll: ScrollHandle::new(),
            _looking: looking,
        }
    }
}

impl Render for LogView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let written = self.log.written();
        if self.seen != written {
            self.seen = written;
            self.scroll.scroll_to_bottom();
        }
        let lines = self.log.lines();
        let empty = lines.is_empty();
        let theme = cx.theme();
        parts::frame(cx).bg(theme.background).child(
            div()
                .id("plugin-log")
                .debug_selector(|| "plugin-log".to_owned())
                .max_h(zoomed(cx, TALLEST))
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .px(zoomed(cx, SPACE_4))
                .py(zoomed(cx, SPACE_3))
                .font_family(theme.mono_font_family.clone())
                .text_size(zoomed(cx, TEXT_SMALL))
                .line_height(zoomed(cx, LINE))
                .when(empty, |this| {
                    this.text_color(theme.muted_foreground)
                        .child(t("community.log.empty"))
                })
                .children(lines.into_iter().map(|line| row(line, cx))),
        )
    }
}

fn row(line: Line, cx: &App) -> Div {
    let theme = cx.theme();
    let color = if line.problem {
        theme.danger
    } else {
        theme.secondary_foreground
    };
    let selector = format!("plugin-log-{}", line.text);
    div()
        .debug_selector(move || selector)
        .h_flex()
        .items_start()
        .gap(zoomed(cx, SPACE_2P5))
        .child(
            div()
                .flex_none()
                .text_color(theme.muted_foreground)
                .child(line.at.strftime("%H:%M:%S").to_string()),
        )
        .child(div().flex_1().min_w_0().text_color(color).child(line.text))
}
