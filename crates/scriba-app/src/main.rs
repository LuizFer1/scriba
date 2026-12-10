#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use gpui_kit::component::text::TextView;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

/// Janela que mostra uma nota Markdown em modo Leitura.
struct NoteView {
    title: SharedString,
    source: SharedString,
}

impl NoteView {
    fn open(path: PathBuf) -> Self {
        let title = path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Scriba".to_owned());
        let source = std::fs::read_to_string(&path).unwrap_or_else(|error| {
            format!(
                "# Não foi possível abrir a nota\n\n`{}`\n\n{error}",
                path.display()
            )
        });
        Self {
            title: title.into(),
            source: source.into(),
        }
    }
}

impl Render for NoteView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div().id("note-scroll").flex_1().overflow_y_scroll().child(
                    div()
                        .mx_auto()
                        .max_w(px(760.))
                        .px_8()
                        .py_6()
                        .child(TextView::markdown("note", self.source.clone()).selectable(true)),
                ),
            )
    }
}

fn main() {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("README.md"));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);

            let note = NoteView::open(path);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some(format!("{} — Scriba", note.title).into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| note));
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    eprintln!("scriba: não foi possível abrir a janela: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
