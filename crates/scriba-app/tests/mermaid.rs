//! Blocos ```` ```mermaid ```` desenhados na nota, sobre um vault temporário.

use std::path::Path;
use std::time::Duration;

use gpui_kit::{
    Bounds, Entity, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    VisualTestContext, point, px, size,
};
use scriba_app::app;
use scriba_app::editor::MarkdownEditor;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings::{Settings, ThemeChoice};
use scriba_app::workspace::note_view::NoteMode;
use scriba_core::preview::{self, UnitKind};
use scriba_plugin_mermaid::{Diagrams, Failure, label};
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

const BODY: &str = "flowchart LR\n  A --> B\n";

fn note_with(body: &str) -> String {
    format!("# Nota\n\n```mermaid\n{body}```\n\nfim\n")
}

/// Um fluxograma em linha; com muitos nós, mais largo que o texto.
fn chain(nodes: usize) -> String {
    let steps: Vec<_> = (0..nodes).map(|n| format!("N{n}[Etapa {n}]")).collect();
    format!("flowchart LR\n  {}\n", steps.join(" --> "))
}

fn on() -> Settings {
    Settings {
        plugins: [("mermaid".to_owned(), true)].into(),
        ..Settings::default()
    }
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, scriba_app::init, settings, folder)
}

/// A janela com `nota.md`, cujo bloco tem o corpo `body`, aberta.
fn with_block<'a>(
    cx: &'a mut TestAppContext,
    body: &str,
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let dir = vault(&[("nota.md", &note_with(body))]);
    let (shell, cx) = open(cx, on(), dir.path());
    open_note(&shell, cx, "nota.md");
    (dir, shell, cx)
}

fn editor(shell: &Shell, cx: &mut VisualTestContext) -> Entity<MarkdownEditor> {
    cx.update(|_, cx| shell.read(cx).active_editor(cx).expect("editor"))
}

fn diagrams<T>(shell: &Shell, cx: &mut VisualTestContext, read: impl FnOnce(&Diagrams) -> T) -> T {
    shell.read_with(cx, |shell, cx| {
        let diagrams = shell.block_host::<Diagrams>().expect("blocos mermaid");
        read(diagrams.read(cx))
    })
}

/// Onde o desenho está; sem ele, a mensagem diz o que falhou.
fn drawing(shell: &Shell, cx: &mut VisualTestContext) -> Bounds<Pixels> {
    cx.debug_bounds("mermaid-drawing").unwrap_or_else(|| {
        let failures = diagrams(shell, cx, Diagrams::failures);
        panic!("sem desenho: {failures:?}")
    })
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

/// Passa a pausa de quem digita.
fn pause(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
}

fn move_to(shell: &Shell, cx: &mut VisualTestContext, offset: usize) {
    editor(shell, cx).update(cx, |editor, cx| editor.select(offset..offset, cx));
    settle(cx);
}

fn shown_text(shell: &Shell, cx: &mut VisualTestContext) -> String {
    editor(shell, cx).read_with(cx, |editor, _| editor.displayed_texts().join("|"))
}

/// Entra no bloco pelo desenho e põe o cursor no fim da linha `A --> B`.
fn type_at_the_edge(shell: &Shell, cx: &mut VisualTestContext, text: &str) {
    drawing(shell, cx);
    click(cx, "mermaid-drawing");
    keys(cx, "down");
    keys(cx, "end");
    type_text(cx, text);
}

#[gpui_kit::test]
fn the_drawing_shows_in_live_reading_and_inside_an_embed(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("nota.md", &note_with(BODY)),
        ("fora.md", "# Fora\n\n![[nota]]\n"),
    ]);
    let (shell, cx) = open(cx, on(), dir.path());
    open_note(&shell, cx, "nota.md");
    let live = drawing(&shell, cx);
    assert!(
        live.size.width > px(0.) && live.size.height > px(0.),
        "Live"
    );
    assert!(!shown_text(&shell, cx).contains("flowchart"));
    assert!(
        top_of(&shell, cx, "fim") >= f32::from(live.bottom()),
        "o texto fica abaixo do desenho"
    );
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
    drawing(&shell, cx);
    open_note(&shell, cx, "fora.md");
    drawing(&shell, cx);
}

#[gpui_kit::test]
fn typing_keeps_the_previous_drawing_until_the_new_one_is_ready(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    let before = drawing(&shell, cx).size.width;
    type_at_the_edge(&shell, cx, " --> C");
    assert!(shown_text(&shell, cx).contains("A --> B --> C"), "código");
    assert_eq!(drawing(&shell, cx).size.width, before, "ainda o anterior");
    assert_eq!(diagrams(&shell, cx, Diagrams::len), 2, "só o último pedido");
    pause(cx);
    assert!(drawing(&shell, cx).size.width > before);
}

#[gpui_kit::test]
fn an_error_keeps_the_last_drawing_only_while_the_cursor_is_inside(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    type_at_the_edge(&shell, cx, " -->");
    pause(cx);
    let failures = diagrams(&shell, cx, Diagrams::failures);
    assert!(
        matches!(&failures[..], [(_, Failure::Syntax { line: 2, .. })]),
        "{failures:?}"
    );
    assert!(cx.debug_bounds("mermaid-error").is_some());
    assert!(cx.debug_bounds("mermaid-stale").is_some(), "apagado");
    assert!(
        cx.debug_bounds("mermaid-code").is_none(),
        "o editor o mostra"
    );
    // Outra tecla não tira o erro enquanto o próximo desenho não chega.
    type_text(cx, " ");
    assert!(cx.debug_bounds("mermaid-error").is_some());
    assert!(cx.debug_bounds("mermaid-stale").is_some());
    pause(cx);
    move_to(&shell, cx, 0);
    assert!(cx.debug_bounds("mermaid-error").is_some());
    assert!(cx.debug_bounds("mermaid-code").is_some());
    assert!(cx.debug_bounds("mermaid-stale").is_none());
    assert!(cx.debug_bounds("mermaid-drawing").is_none());
}

#[gpui_kit::test]
fn clicking_puts_the_cursor_on_the_first_line_of_the_body(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    click(cx, "mermaid-drawing");
    let at = editor(&shell, cx).read_with(cx, |editor, _| editor.cursor());
    assert_eq!(at, note_with(BODY).find("flowchart").unwrap());
}

#[gpui_kit::test]
fn an_empty_block_says_so_and_a_click_writes_inside_it(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, "");
    click(cx, "mermaid-empty");
    let at = editor(&shell, cx).read_with(cx, |editor, _| editor.cursor());
    let note = note_with("");
    assert_eq!(at, note.find("```mermaid").unwrap() + "```mermaid".len());
    assert!(cx.debug_bounds("mermaid-empty").is_none());
}

#[gpui_kit::test]
fn a_block_inside_a_callout_or_a_list_draws_and_takes_the_click(cx: &mut TestAppContext) {
    let callout = "> [!note] Título\n> ```mermaid\n> flowchart LR\n>   A --> B\n> ```\n\nfim\n";
    let list = "- item\n\n  ```mermaid\n  flowchart LR\n    A --> B\n  ```\n\nfim\n";
    let dir = vault(&[("aviso.md", callout), ("lista.md", list)]);
    let (shell, cx) = open(cx, on(), dir.path());
    for (note, text) in [("aviso.md", callout), ("lista.md", list)] {
        open_note(&shell, cx, note);
        move_to(&shell, cx, text.len());
        drawing(&shell, cx);
        assert!(
            diagrams(&shell, cx, Diagrams::failures).is_empty(),
            "{note}"
        );
        click(cx, "mermaid-drawing");
        let at = editor(&shell, cx).read_with(cx, |editor, _| editor.cursor());
        assert_eq!(Some(at), text.find("flowchart"), "{note}");
    }
}

#[gpui_kit::test]
fn a_click_in_reading_leaves_the_cursor_out_of_the_block(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, "");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
    click(cx, "mermaid-empty");
    let at = editor(&shell, cx).read_with(cx, |editor, _| editor.cursor());
    let inside = note_with("").find("```mermaid").unwrap() + "```mermaid".len();
    assert_ne!(at, inside);
}

#[gpui_kit::test]
fn a_wide_diagram_shrinks_to_sixty_percent_and_then_scrolls(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("curto.md", &note_with(&chain(2))),
        ("longo.md", &note_with(&chain(20))),
    ]);
    let (shell, cx) = open(cx, on(), dir.path());
    for (note, nodes, scale) in [("curto.md", 2, 1.), ("longo.md", 20, 0.6)] {
        open_note(&shell, cx, note);
        let body = chain(nodes);
        let (width, height) = diagrams(&shell, cx, |d| d.natural_size(&body)).expect("desenho");
        let bounds = drawing(&shell, cx);
        assert!((f32::from(bounds.size.width) - width * scale).abs() < 2.);
        assert!((f32::from(bounds.size.height) - height * scale).abs() < 2.);
        assert!(top_of(&shell, cx, "fim") >= f32::from(bounds.bottom()));
    }
}

#[gpui_kit::test]
fn dragging_the_bar_of_a_wide_diagram_moves_only_it(cx: &mut TestAppContext) {
    let note = format!(
        "# Nota\n\n```mermaid\n{}```\n\n```mermaid\n{}```\n",
        chain(20),
        chain(21)
    );
    let dir = vault(&[("nota.md", &note)]);
    let (shell, cx) = open(cx, on(), dir.path());
    open_note(&shell, cx, "nota.md");
    let images: Vec<&'static str> = preview::units(&note)
        .iter()
        .enumerate()
        .filter(|(_, unit)| matches!(unit.kind, UnitKind::Code { .. }))
        .map(|(ix, _)| &*format!("mermaid-image-{ix}").leak())
        .collect();
    let [first, second] = images[..] else {
        panic!("{images:?}");
    };
    let start = cx.debug_bounds(second).expect(second);
    assert!(cx.debug_bounds("mermaid-bar").is_some(), "sempre à vista");
    cx.simulate_event(ScrollEvent {
        position: start.origin + point(px(100.), px(10.)),
        delta: ScrollDelta::Pixels(point(px(-20.), px(0.))),
        ..Default::default()
    });
    settle(cx);
    let left = |cx: &mut VisualTestContext, image| cx.debug_bounds(image).expect(image).left();
    let (still, scrolled) = (left(cx, first), left(cx, second));
    assert!(scrolled < start.left(), "a roda rola o segundo");
    let thumb = point(start.left() + px(60.), start.bottom() + px(9.));
    let moved = thumb + point(px(120.), px(0.));
    cx.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::default());
    settle(cx);
    cx.simulate_mouse_move(moved, Some(MouseButton::Left), Modifiers::default());
    cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
    settle(cx);
    assert!(left(cx, second) < scrolled - px(100.), "o segundo andou");
    assert_eq!(left(cx, first), still, "o primeiro ficou");
}

#[gpui_kit::test]
fn a_slow_drawing_says_so_only_after_a_while(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", &note_with(BODY))]);
    let (shell, cx) = open(cx, on(), dir.path());
    let host = cx.update(|_, cx| shell.read(cx).block_host::<Diagrams>());
    host.expect("blocos mermaid")
        .update(cx, |diagrams, _| diagrams.hold());
    open_note(&shell, cx, "nota.md");
    assert!(cx.debug_bounds("mermaid-waiting").is_none(), "sem piscar");
    cx.executor().advance_clock(Duration::from_millis(200));
    settle(cx);
    assert!(cx.debug_bounds("mermaid-waiting").is_some());
}

#[gpui_kit::test]
fn zoom_and_monitor_draw_the_image_again(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    let width = drawing(&shell, cx).size.width;
    let pixels = |cx: &mut VisualTestContext| {
        diagrams(&shell, cx, |d| d.image_width(BODY)).expect("imagem") as f32
    };
    let before = pixels(cx);
    cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.zoom = 1.5));
    settle(cx);
    let zoomed = drawing(&shell, cx).size.width;
    assert!((f32::from(zoomed) - f32::from(width) * 1.5).abs() < 2.);
    assert!((pixels(cx) - before * 1.5).abs() < 2.);
    // O monitor muda só a resolução da imagem.
    let scale = cx.update(|window, _| window.scale_factor());
    cx.simulate_scale_factor_change(scale * 2.);
    settle(cx);
    assert_eq!(drawing(&shell, cx).size.width, zoomed);
    assert!((pixels(cx) - before * 3.).abs() < 3.);
}

#[gpui_kit::test]
fn a_drawing_inside_an_embed_takes_no_click(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("nota.md", &note_with(BODY)),
        ("fora.md", "# Fora\n\n![[nota]]\n"),
    ]);
    let (shell, cx) = open(cx, on(), dir.path());
    open_note(&shell, cx, "fora.md");
    drawing(&shell, cx);
    click(cx, "mermaid-drawing");
    // O clique é o de qualquer ponto do embed: o cursor vai para a linha dele,
    // e não para o corpo do bloco embutido.
    let (at, text) =
        editor(&shell, cx).read_with(cx, |editor, _| (editor.cursor(), editor.text().to_owned()));
    assert_eq!(Some(at), text.find("![["));
}

/// Entra no bloco pelo desenho e seleciona o corpo, sem a última quebra.
fn select_the_body(shell: &Shell, cx: &mut VisualTestContext) -> usize {
    drawing(shell, cx);
    click(cx, "mermaid-drawing");
    let start = note_with(BODY).find("flowchart").unwrap();
    let end = start + BODY.trim_end().len();
    editor(shell, cx).update(cx, |editor, cx| editor.select(start..end, cx));
    settle(cx);
    start
}

#[gpui_kit::test]
fn leaving_an_emptied_block_forgets_its_last_drawing(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    let start = select_the_body(&shell, cx);
    keys(cx, "backspace");
    move_to(&shell, cx, 0);
    move_to(&shell, cx, start);
    type_text(cx, "flow");
    assert!(cx.debug_bounds("mermaid-drawing").is_none());
    assert!(cx.debug_bounds("mermaid-stale").is_none());
}

/// O bloco de que o cursor saiu fora da tela não empresta o desenho a outro que
/// ficou no lugar dele.
#[gpui_kit::test]
fn leaving_a_block_out_of_sight_forgets_its_last_drawing(cx: &mut TestAppContext) {
    let filler = "linha\n\n".repeat(200);
    let note = format!("# Nota\n\n```mermaid\n{BODY}```\n\n{filler}fim\n");
    let dir = vault(&[("nota.md", &note)]);
    let (shell, cx) = open(cx, on(), dir.path());
    open_note(&shell, cx, "nota.md");
    type_at_the_edge(&shell, cx, " -->");
    pause(cx);
    assert!(cx.debug_bounds("mermaid-stale").is_some());
    // A roda tira o bloco da tela com o cursor ainda nele.
    let position = cx.debug_bounds("mermaid-stale").unwrap().center();
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-4000.))),
        ..Default::default()
    });
    settle(cx);
    assert!(cx.debug_bounds("mermaid-error").is_none(), "fora da tela");
    let end = editor(&shell, cx).read_with(cx, |editor, _| editor.text().len());
    move_to(&shell, cx, end);
    let at = note.find("A --> B").unwrap() + "A --> B -->".len();
    move_to(&shell, cx, at);
    assert!(cx.debug_bounds("mermaid-error").is_some());
    assert!(cx.debug_bounds("mermaid-stale").is_none());
}

#[gpui_kit::test]
fn a_block_of_comments_shows_no_old_drawing(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    select_the_body(&shell, cx);
    type_text(cx, "%% nota");
    pause(cx);
    assert!(cx.debug_bounds("mermaid-drawing").is_none());
    assert!(cx.debug_bounds("mermaid-stale").is_none());
    // Nem volta enquanto o próximo corpo espera a pausa.
    type_text(cx, "s");
    assert!(cx.debug_bounds("mermaid-drawing").is_none());
    assert!(cx.debug_bounds("mermaid-stale").is_none());
}

#[gpui_kit::test]
fn changing_the_theme_draws_again(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", &note_with(BODY))]);
    let mut settings = on();
    settings.appearance.theme = ThemeChoice::Dark;
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "nota.md");
    assert_eq!(diagrams(&shell, cx, Diagrams::len), 1);
    cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            settings.appearance.theme = ThemeChoice::Light;
        })
    });
    settle(cx);
    drawing(&shell, cx);
    assert_eq!(diagrams(&shell, cx, Diagrams::len), 2);
}

#[gpui_kit::test]
fn seventy_different_blocks_leave_sixty_four_in_the_cache(cx: &mut TestAppContext) {
    let notes: Vec<(String, String)> = (0..70)
        .map(|n| {
            let body = format!("flowchart LR\n  A{n} --> B\n");
            (format!("{n}.md"), note_with(&body))
        })
        .collect();
    let notes: Vec<_> = notes
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let dir = vault(&notes);
    let (shell, cx) = open(cx, on(), dir.path());
    for (path, _) in &notes {
        open_note(&shell, cx, path);
    }
    assert_eq!(diagrams(&shell, cx, Diagrams::len), 64);
    drawing(&shell, cx);
}

#[gpui_kit::test]
fn images_over_the_budget_leave_unless_they_are_on_screen(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    let host = cx.update(|_, cx| shell.read(cx).block_host::<Diagrams>());
    host.expect("blocos mermaid")
        .update(cx, |diagrams, _| diagrams.set_budget(1));
    drawing(&shell, cx);
    click(cx, "mermaid-drawing");
    keys(cx, "down");
    keys(cx, "end");
    for step in [" --> C", " --> D", " --> E", " --> F"] {
        type_text(cx, step);
        pause(cx);
    }
    drawing(&shell, cx);
    let kept = diagrams(&shell, cx, Diagrams::len);
    assert!(kept <= 3, "{kept}");
}

#[gpui_kit::test]
fn more_blocks_on_screen_than_the_cache_holds_are_all_kept(cx: &mut TestAppContext) {
    let blocks: String = (0..70)
        .map(|n| format!("```mermaid\nflowchart LR\n  A{n} --> B\n```\n\n"))
        .collect();
    let dir = vault(&[("nota.md", &format!("# Nota\n\n{blocks}"))]);
    let (shell, cx) = open(cx, on(), dir.path());
    cx.simulate_resize(size(px(1200.), px(20000.)));
    open_note(&shell, cx, "nota.md");
    assert_eq!(diagrams(&shell, cx, Diagrams::len), 70);
}

#[gpui_kit::test]
fn turning_the_plugin_off_gives_the_code_back(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = with_block(cx, BODY);
    drawing(&shell, cx);
    cx.update(|_, cx| turn_off(cx, "mermaid"));
    settle(cx);
    assert!(cx.debug_bounds("mermaid-drawing").is_none());
    assert!(shown_text(&shell, cx).contains("flowchart LR"));
    cx.update(|_, cx| {
        turn_on(cx, "mermaid");
    });
    settle(cx);
    drawing(&shell, cx);
}

#[gpui_kit::test]
fn the_screen_reader_gets_the_kind_and_the_title(cx: &mut TestAppContext) {
    with_block(cx, BODY);
    for (body, name) in [
        (BODY, "Fluxograma"),
        ("gantt\n  title Lançamento\n", "Cronograma: Lançamento"),
        ("pie title Tempo\n  \"a\" : 1\n", "Gráfico de pizza: Tempo"),
        (
            "---\ntitle: Meu fluxo\n---\nflowchart LR\n  A --> B\n",
            "Fluxograma: Meu fluxo",
        ),
        (
            "%% nota\nsequenceDiagram\n  accTitle: Revisão\n",
            "Diagrama de sequência: Revisão",
        ),
        (
            "classDiagram\n  class A {\n    title String\n  }\n",
            "Diagrama de classes",
        ),
    ] {
        assert_eq!(label(body).as_ref(), name, "{body}");
    }
}
