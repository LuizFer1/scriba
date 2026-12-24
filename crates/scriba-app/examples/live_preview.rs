//! Janela mínima com o editor sobre um arquivo, para verificação manual,
//! capturas de tela e medições. Não salva nada.
//!
//! ```text
//! cargo run --release -p scriba-app --example live_preview -- nota.md \
//!     [--light] [--mode source|reading] [--caret TRECHO] [--select TRECHO] \
//!     [--today AAAA-MM-DD] [--find TEXTO] [--bench]
//! ```
//!
//! `--bench` mede o tempo até o primeiro quadro, o custo de cada tecla (edição
//! mais um quadro) e de rolar páginas, imprime os números e fecha.
//!
//! `examples/callouts.md` reúne os 13 tipos de callout, para capturas.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use scriba_app::editor::{
    Chip, ChipContext, EditorLabels, EditorMode, InlineFields, MarkdownEditor, MarkdownEditorEvent,
};
use scriba_core::preview::{self, InlineField};
use scriba_features::tasks::FieldKey;

struct Options {
    path: PathBuf,
    light: bool,
    mode: EditorMode,
    caret: Option<String>,
    select: Option<String>,
    today: Option<String>,
    find: Option<String>,
    bench: bool,
}

fn options() -> Option<Options> {
    let mut arguments = std::env::args().skip(1);
    let mut options = Options {
        path: PathBuf::new(),
        light: false,
        mode: EditorMode::LivePreview,
        caret: None,
        select: None,
        today: None,
        find: None,
        bench: false,
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--light" => options.light = true,
            "--bench" => options.bench = true,
            "--caret" => options.caret = arguments.next(),
            "--select" => options.select = arguments.next(),
            "--today" => options.today = arguments.next(),
            "--find" => options.find = arguments.next(),
            "--mode" => {
                options.mode = match arguments.next().as_deref() {
                    Some("source") => EditorMode::Source,
                    Some("reading") => EditorMode::Reading,
                    _ => EditorMode::LivePreview,
                }
            }
            path => options.path = PathBuf::from(path),
        }
    }
    (!options.path.as_os_str().is_empty()).then_some(options)
}

struct Host {
    editor: Entity<MarkdownEditor>,
    _events: Subscription,
}

impl Render for Host {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

/// No app os textos vêm das traduções; aqui bastam estes.
fn labels() -> EditorLabels {
    EditorLabels {
        find: "Buscar".into(),
        replace: "Substituir por".into(),
        previous: "Anterior".into(),
        next: "Próxima".into(),
        match_case: "Diferenciar maiúsculas".into(),
        replace_one: "Substituir".into(),
        replace_all: "Todas".into(),
        close: "Fechar".into(),
        ..EditorLabels::default()
    }
}

/// No app quem mostra os campos são as tarefas; aqui bastam estas etiquetas.
fn chip(field: &InlineField, context: &ChipContext) -> Chip {
    let key = FieldKey::named(&field.name);
    let label = match key {
        Some(FieldKey::Due) => "prazo",
        Some(FieldKey::Scheduled) => "agendada",
        Some(FieldKey::Start) => "início",
        Some(FieldKey::Completion) => "concluída",
        Some(FieldKey::Repeat) => "repete",
        Some(FieldKey::Priority) => "prioridade",
        Some(FieldKey::Id) => "id",
        Some(FieldKey::DependsOn) => "depende de",
        _ => &field.name,
    };
    let high = key == Some(FieldKey::Priority) && field.value.eq_ignore_ascii_case("high");
    let value = if high { "alta" } else { &field.value };
    Chip {
        text: format!("{label} {value}").trim().replace(' ', "\u{a0}"),
        alert: key == Some(FieldKey::Due)
            && !context.done
            && preview::is_past(&field.value, context.today),
    }
}

fn note_path(folder: &Path, target: &str) -> PathBuf {
    let name = target.split('#').next().unwrap_or(target);
    folder.join(format!("{name}.md"))
}

fn percentile(sorted: &[Duration], percent: usize) -> f64 {
    let at = (sorted.len().saturating_sub(1)) * percent / 100;
    sorted.get(at).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
}

fn report(label: &str, mut times: Vec<Duration>) {
    times.sort_unstable();
    println!(
        "{label}: n={} p50={:.1} ms p95={:.1} ms max={:.1} ms",
        times.len(),
        percentile(&times, 50),
        percentile(&times, 95),
        percentile(&times, 100),
    );
}

/// Despacha a tecla como a plataforma faria e desenha o quadro resultante.
fn press(window: &mut Window, cx: &mut App, key: &'static str) -> Duration {
    let start = Instant::now();
    if let Ok(keystroke) = Keystroke::parse(key) {
        window.dispatch_keystroke(keystroke, cx);
    }
    window.draw(cx).clear(cx);
    start.elapsed()
}

fn bench(editor: &Entity<MarkdownEditor>, window: &mut Window, cx: &mut App) {
    let length = editor.read(cx).text().len();
    for (label, offset) in [("início", 0), ("meio", length / 2), ("fim", length)] {
        editor.update(cx, |editor, cx| editor.scroll_to_offset(offset, cx));
        window.draw(cx).clear(cx);
        window.draw(cx).clear(cx);
        let typed = (0..100)
            .map(|n| press(window, cx, if n % 6 == 5 { "space" } else { "a" }))
            .collect();
        report(&format!("digitar no {label}"), typed);
    }
    editor.update(cx, |editor, cx| editor.scroll_to_offset(0, cx));
    window.draw(cx).clear(cx);
    let enters = (0..30).map(|_| press(window, cx, "enter")).collect();
    report("enter", enters);
    let downs = (0..100).map(|_| press(window, cx, "down")).collect();
    report("seta para baixo", downs);
    let pages = (0..40).map(|_| press(window, cx, "pagedown")).collect();
    report("page down", pages);
    println!("texto: {} bytes", editor.read(cx).text().len());
}

fn main() {
    let started = Instant::now();
    let Some(options) = options() else {
        eprintln!("uso: live_preview <arquivo.md> [--light] [--mode source|reading] [--bench]");
        return;
    };
    let text = match std::fs::read_to_string(&options.path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{}: {error}", options.path.display());
            return;
        }
    };
    let folder = options
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let theme = if options.light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            Theme::change(theme, None, cx);

            let window_options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1000.), px(760.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Scriba — live preview".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let opening = gpui_kit::open_window(window_options, cx, move |window, cx| {
                let editor = cx.new(|cx| MarkdownEditor::new(text, cx));
                editor.update(cx, |editor, cx| {
                    let images = folder.clone();
                    editor.set_image_resolver(move |target| {
                        Some(images.join(target)).filter(|path| path.is_file())
                    });
                    let notes = folder.clone();
                    editor.set_embed_resolver(move |target| {
                        std::fs::read_to_string(note_path(&notes, target)).ok()
                    });
                    editor.set_mode(options.mode, cx);
                    editor.set_labels(labels(), cx);
                    let fields = InlineFields {
                        names: &FieldKey::NAMES,
                        chip,
                    };
                    editor.set_inline_fields(Some(fields), cx);
                    if let Some(today) = options.today.clone() {
                        editor.set_today(today, cx);
                    }
                    if let Some(needle) = &options.caret
                        && let Some(at) = editor.text().find(needle.as_str())
                    {
                        editor.scroll_to_offset(at, cx);
                    }
                    if let Some(needle) = &options.select
                        && let Some(at) = editor.text().find(needle.as_str())
                    {
                        editor.scroll_to_offset(at, cx);
                        editor.select(at..at + needle.len(), cx);
                    }
                });
                window.focus(&editor.focus_handle(cx), cx);
                // `--find` abre a busca e substituição já com o texto.
                if let Some(query) = &options.find
                    && let Some(at) = editor.read(cx).text().find(query.as_str())
                {
                    editor.update(cx, |editor, cx| {
                        editor.select(at..at + query.len(), cx);
                        editor.open_find(true, window, cx);
                    });
                }

                if options.bench {
                    let editor = editor.clone();
                    window.on_next_frame(move |window, _| {
                        println!(
                            "primeiro quadro: {:.0} ms desde o início do processo",
                            started.elapsed().as_secs_f64() * 1000.0
                        );
                        window.on_next_frame(move |window, cx| {
                            bench(&editor, window, cx);
                            cx.quit();
                        });
                    });
                }

                cx.new(|cx| Host {
                    _events: cx.subscribe(&editor, |_, _, event: &MarkdownEditorEvent, _| {
                        if *event != MarkdownEditorEvent::Changed {
                            eprintln!("{event:?}");
                        }
                    }),
                    editor,
                })
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opening.await {
                    eprintln!("não foi possível abrir a janela: {error:#}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
