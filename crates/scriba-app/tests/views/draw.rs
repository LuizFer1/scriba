//! O desenho na aba, dentro de uma nota e na exportação.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::{
    Entity, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels,
    Point, RenderImage, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px,
};
use scriba_app::app;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings::{Appearance, Settings, ThemeChoice};
use scriba_app::views::export::html_to;
use scriba_app::workspace::note_view::NoteMode;
use scriba_plugin_draw::scene::{Problem, Scene};
use scriba_plugin_draw::{Board, Camera, Embeds};
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

pub(crate) const NOTE: &str = include_str!("../../../plugins/draw/tests/files/plain.excalidraw.md");
const SITE: &str = include_str!("../../../plugins/draw/tests/files/site.excalidraw");
/// Um PNG de 1x1 pixel.
pub(crate) const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];
const BROKEN: &str = "{\n  \"type\": \"excalidraw\",\n  \"elements\": [ nada ]\n}\n";

/// Um vault com um desenho de cada formato e `nota.md` com o texto dado.
pub(crate) fn drawings(note: &str) -> TempDir {
    vault(&[
        ("desenho.excalidraw.md", NOTE),
        ("site.excalidraw", SITE),
        ("quebrado.excalidraw", BROKEN),
        ("nota.md", note),
    ])
}

/// O Quadro chega desligado: quase todo teste o liga.
pub(crate) fn on() -> Settings {
    Settings {
        plugins: [("draw".to_owned(), true)].into(),
        ..Settings::default()
    }
}

pub(crate) fn open<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
    settings: Settings,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, scriba_app::init, settings, dir.path())
}

pub(crate) fn board(shell: &Shell, cx: &mut VisualTestContext) -> Entity<Board> {
    let board = shell.read_with(cx, |shell, _| shell.active_custom::<Board>());
    board.expect("quadro")
}

fn camera(shell: &Shell, cx: &mut VisualTestContext) -> Camera {
    board(shell, cx).read_with(cx, |board, _| board.camera())
}

fn embeds<T>(shell: &Shell, cx: &mut VisualTestContext, read: impl FnOnce(&Embeds) -> T) -> T {
    shell.read_with(cx, |shell, cx| {
        let embeds = shell.block_host::<Embeds>().expect("desenhos embutidos");
        read(embeds.read(cx))
    })
}

fn picture(shell: &Shell, cx: &mut VisualTestContext, path: &str) -> Arc<RenderImage> {
    let path = vault_path(path);
    embeds(shell, cx, |embeds| embeds.image(&path)).expect("imagem")
}

pub(crate) fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

pub(crate) fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

/// Passa a pausa depois do zoom.
fn pause(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(100));
    settle(cx);
}

fn modified(dir: &TempDir, path: &str) -> SystemTime {
    let file = dir.path().join(path);
    std::fs::metadata(file).unwrap().modified().unwrap()
}

fn export(shell: &Shell, cx: &mut VisualTestContext, note: &str) -> String {
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("saida.html");
    let note = vault_path(note);
    let writing = shell.read_with(cx, |shell, cx| html_to(shell, &note, &dest, cx));
    assert!(cx.foreground_executor().block_test(writing).is_ok());
    std::fs::read_to_string(dest).unwrap()
}

#[gpui_kit::test]
fn both_formats_open_and_looking_around_does_not_change_the_file(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let files = [("desenho.excalidraw.md", NOTE), ("site.excalidraw", SITE)];
    let before = files.map(|(path, _)| modified(&dir, path));
    let (shell, cx) = open(cx, &dir, on());
    for (path, _) in files {
        open_note(&shell, cx, path);
        let board = board(&shell, cx);
        let (elements, painted) = board.read_with(cx, |b, _| (b.elements(), b.painted()));
        assert!(elements > 0 && painted > 0, "{path}: {painted}/{elements}");
        click(cx, "draw-zoom-in");
        click(cx, "draw-zoom-fit");
        keys(cx, "ctrl-0");
        keys(cx, "shift-1");
        pause(cx);
        keys(cx, "ctrl-w");
        assert!(!has_dialog(cx), "{path}");
    }
    wait(cx, 5);
    for ((path, text), before) in files.into_iter().zip(before) {
        assert_eq!(content(&dir, path), text, "{path}");
        assert_eq!(modified(&dir, path), before, "{path}");
    }
}

#[gpui_kit::test]
fn the_bar_the_keys_the_wheel_and_the_middle_button_move_the_view(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "site.excalidraw");
    let opened = camera(&shell, cx);
    let image = board(&shell, cx).read_with(cx, |board, _| board.first_image());

    keys(cx, "ctrl-0");
    assert_eq!(camera(&shell, cx).zoom, 1.);
    // O zoom do aplicativo não é o do quadro.
    cx.update(|_, cx| assert_eq!(app::settings(cx).appearance.zoom, 1.));
    click(cx, "draw-zoom-in");
    assert!(camera(&shell, cx).zoom > 1.);
    click(cx, "draw-zoom-out");
    click(cx, "draw-zoom-out");
    assert!(camera(&shell, cx).zoom < 1.);
    click(cx, "draw-zoom-reset");
    assert_eq!(camera(&shell, cx).zoom, 1.);
    keys(cx, "shift-1");
    assert_eq!(camera(&shell, cx), opened);
    click(cx, "draw-zoom-in");
    pause(cx);
    let sharp = board(&shell, cx).read_with(cx, |board, _| board.first_image());
    assert!(sharp.zip(image).is_some_and(|(a, b)| !Arc::ptr_eq(&a, &b)));

    let at = cx.debug_bounds("draw-board").unwrap().center();
    let before = camera(&shell, cx);
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(10.), px(-30.))),
        ..Default::default()
    });
    settle(cx);
    let scrolled = camera(&shell, cx);
    assert_eq!(scrolled.zoom, before.zoom);
    assert_eq!(scrolled.pan, [before.pan[0] + 10., before.pan[1] - 30.]);

    // Com Ctrl, o ponto da cena sob o ponteiro fica onde está.
    let pointer = at - cx.debug_bounds("draw-board").unwrap().origin;
    let pointer = [pointer.x, pointer.y].map(|side| f64::from(f32::from(side)));
    let under = scrolled.to_scene(pointer);
    let modifiers = cx.update(|_, cx| Modifiers::secondary_key(cx));
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(100.))),
        modifiers,
        ..Default::default()
    });
    settle(cx);
    let zoomed = camera(&shell, cx);
    assert!(zoomed.zoom > scrolled.zoom);
    let now = zoomed.to_scene(pointer);
    assert!((now[0] - under[0]).abs() < 1e-6 && (now[1] - under[1]).abs() < 1e-6);

    let before = camera(&shell, cx);
    let to = at + point(px(25.), px(15.));
    cx.simulate_mouse_down(at, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_move(to, MouseButton::Middle, Modifiers::default());
    cx.simulate_mouse_up(to, MouseButton::Middle, Modifiers::default());
    settle(cx);
    let dragged = camera(&shell, cx);
    assert_eq!(dragged.pan, [before.pan[0] + 25., before.pan[1] + 15.]);
}

#[gpui_kit::test]
fn a_file_that_cannot_be_read_says_why_and_shows_its_text(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "quebrado.excalidraw");
    let error = board(&shell, cx).read_with(cx, |board, _| board.error());
    let error = error.expect("erro");
    assert_eq!((error.line, error.problem), (3, Problem::NotJson));
    assert!(shows(cx, "draw-error") && !shows(cx, "draw-board"));
    click(cx, "draw-show-text");
    assert!(!shows(cx, "draw-error"));
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some(BROKEN));
    assert_eq!(content(&dir, "quebrado.excalidraw"), BROKEN);
}

#[gpui_kit::test]
fn a_note_shows_the_drawing_at_the_asked_width_and_a_double_click_opens_it(
    cx: &mut TestAppContext,
) {
    for target in [
        "desenho.excalidraw",
        "desenho.excalidraw.md",
        "site.excalidraw",
    ] {
        let note = format!("# Nota\n\n![[{target}|120]]\n\nfim\n");
        let dir = drawings(&note);
        let (shell, cx) = open(cx, &dir, on());
        open_note(&shell, cx, "nota.md");
        let bounds = cx.debug_bounds("draw-embed").expect(target);
        assert_eq!(f32::from(bounds.size.width), 120., "{target}");
        assert!(bounds.size.height > px(0.), "{target}");
        on_shell(&shell, cx, |shell, window, cx| {
            shell.set_mode(NoteMode::Reading, window, cx)
        });
        assert!(shows(cx, "draw-embed"), "{target} na leitura");

        let position = cx.debug_bounds("draw-embed").expect(target).center();
        cx.simulate_event(MouseDownEvent {
            position,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        cx.simulate_event(MouseUpEvent {
            position,
            button: MouseButton::Left,
            click_count: 2,
            ..Default::default()
        });
        settle(cx);
        let opened = active(&shell, cx).expect(target);
        assert!(opened.contains(".excalidraw"), "{target}: {opened}");
        board(&shell, cx);
    }
}

/// O plugin do Obsidian grava `#^frame=`, `#^group=` e `#^area=`.
#[gpui_kit::test]
fn an_embed_of_a_part_shows_the_whole_drawing(cx: &mut TestAppContext) {
    let dir = drawings("# Nota\n\n![[desenho.excalidraw#^frame=x|120]]\n\nfim\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "nota.md");
    let bounds = cx.debug_bounds("draw-embed").expect("desenho");
    assert_eq!(f32::from(bounds.size.width), 120.);
    let shown = shell.read_with(cx, |shell, cx| {
        let editor = shell.active_editor(cx).expect("editor");
        editor.read(cx).displayed_texts().join("|")
    });
    assert!(!shown.contains("elements"), "{shown}");
}

pub(crate) fn set_theme(cx: &mut VisualTestContext, theme: ThemeChoice) {
    cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.theme = theme));
}

#[gpui_kit::test]
fn the_old_picture_stays_while_the_new_one_is_painted(cx: &mut TestAppContext) {
    let dir = drawings("# Nota\n\n![[site.excalidraw]]\n");
    let settings = Settings {
        appearance: Appearance {
            theme: ThemeChoice::Light,
            ..Appearance::default()
        },
        ..on()
    };
    let (shell, cx) = open(cx, &dir, settings);
    open_note(&shell, cx, "nota.md");

    // Na nota: um quadro antes de a imagem do outro tema ficar pronta.
    set_theme(cx, ThemeChoice::Dark);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let path = vault_path("site.excalidraw");
    assert_eq!(embeds(&shell, cx, |embeds| embeds.sizes(&path).len()), 1);
    assert!(shows(cx, "draw-embed") && !shows(cx, "draw-embed-waiting"));
    settle(cx);

    // Na aba: a cada passo da leitura há o que mostrar.
    open_note(&shell, cx, "site.excalidraw");
    let board = board(&shell, cx);
    let first = board.read_with(cx, |board, _| board.first_image());
    set_theme(cx, ThemeChoice::Light);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    loop {
        assert!(board.read_with(cx, |board, _| board.painted()) > 0);
        if !cx.executor().tick() {
            break;
        }
    }
    let last = board.read_with(cx, |board, _| board.first_image());
    assert!(first.zip(last).is_some_and(|(a, b)| !Arc::ptr_eq(&a, &b)));
}

#[gpui_kit::test]
fn space_drags_the_view_until_the_board_loses_the_focus(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "site.excalidraw");
    let at = cx.debug_bounds("draw-board").unwrap().center();
    let to = at + point(px(25.), px(15.));
    let hold_space = |cx: &mut VisualTestContext| {
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse("space").unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
    };
    let drag = |cx: &mut VisualTestContext| {
        let before = camera(&shell, cx).pan;
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        settle(cx);
        let after = camera(&shell, cx).pan;
        [after[0] - before[0], after[1] - before[1]]
    };
    click(cx, "draw-board");
    assert_eq!(drag(cx), [0., 0.]);
    hold_space(cx);
    assert_eq!(drag(cx), [25., 15.]);

    // O Espaço solto fora da janela não avisa.
    let activate = |cx: &mut VisualTestContext| {
        cx.update(|window, _| window.activate_window());
        settle(cx);
    };
    activate(cx);
    hold_space(cx);
    cx.deactivate_window();
    settle(cx);
    assert_eq!(drag(cx), [0., 0.]);

    activate(cx);
    hold_space(cx);
    assert_eq!(drag(cx), [25., 15.]);
    cx.update(|window, cx| window.blur(cx));
    settle(cx);
    assert_eq!(drag(cx), [0., 0.]);
}

#[gpui_kit::test]
fn an_embed_is_drawn_again_when_the_file_or_the_theme_changes(cx: &mut TestAppContext) {
    let dir = drawings("# Nota\n\n![[site.excalidraw]]\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "nota.md");
    let first = picture(&shell, cx, "site.excalidraw");

    let changed = SITE.replacen("\"width\": 240", "\"width\": 900", 1);
    assert_ne!(changed, SITE);
    std::fs::write(dir.path().join("site.excalidraw"), changed).unwrap();
    refresh(&shell, cx);
    let second = picture(&shell, cx, "site.excalidraw");
    assert!(!Arc::ptr_eq(&first, &second));
    assert_ne!(first.size(0), second.size(0));

    // Uma imagem por tema.
    for theme in [ThemeChoice::Light, ThemeChoice::Dark] {
        cx.update(|_, cx| app::update_settings(cx, |settings| settings.appearance.theme = theme));
        settle(cx);
        assert!(shows(cx, "draw-embed"));
    }
    let path = vault_path("site.excalidraw");
    assert_eq!(embeds(&shell, cx, |embeds| embeds.sizes(&path).len()), 2);
}

#[gpui_kit::test]
fn the_tab_follows_a_change_made_outside(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "quebrado.excalidraw");
    assert!(shows(cx, "draw-error"));

    std::fs::write(dir.path().join("quebrado.excalidraw"), SITE).unwrap();
    refresh(&shell, cx);
    assert!(shows(cx, "draw-board") && !shows(cx, "draw-error"));
    assert!(board(&shell, cx).read_with(cx, |board, _| board.painted()) > 0);

    let empty = "{\"type\": \"excalidraw\", \"elements\": []}";
    std::fs::write(dir.path().join("quebrado.excalidraw"), empty).unwrap();
    refresh(&shell, cx);
    assert!(shows(cx, "draw-empty"));
}

#[gpui_kit::test]
fn a_cited_image_that_appears_later_is_drawn(cx: &mut TestAppContext) {
    let dir = drawings("# Nota\n\n![[desenho.excalidraw]]\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "nota.md");
    let without = picture(&shell, cx, "desenho.excalidraw.md");
    // O começo dela, em base64: o emoji do desenho também pode ser um PNG.
    let cited = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAAB";
    assert!(!export(&shell, cx, "nota.md").contains(cited));

    std::fs::write(dir.path().join("imagem.png"), PNG).unwrap();
    refresh(&shell, cx);
    let with = picture(&shell, cx, "desenho.excalidraw.md");
    assert!(!Arc::ptr_eq(&without, &with));
    assert!(export(&shell, cx, "nota.md").contains(cited));
}

#[gpui_kit::test]
fn plugin_leaves_and_comes_back(cx: &mut TestAppContext) {
    let note = "# Nota\n\n![[desenho.excalidraw]]\n";
    let dir = drawings(note);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    open_note(&shell, cx, "nota.md");
    assert!(shows(cx, "draw-embed"));

    cx.update(|_, cx| turn_off(cx, "draw"));
    settle(cx);
    assert!(!shows(cx, "draw-embed"));
    let shown = shell.read_with(cx, |shell, cx| {
        let editor = shell.active_editor(cx).expect("editor");
        editor.read(cx).displayed_texts().join("|")
    });
    assert!(
        !shown.contains("elements"),
        "o nome, e não o conteúdo: {shown}"
    );
    let html = export(&shell, cx, "nota.md");
    assert!(html.contains("![[desenho.excalidraw]]"), "{html}");
    assert!(!html.contains("elements"), "{html}");
    open_note(&shell, cx, "desenho.excalidraw.md");
    assert!(shows(cx, "disabled-file") && !shows(cx, "draw-board"));

    cx.update(|_, cx| {
        turn_on(cx, "draw");
    });
    settle(cx);
    assert!(shows(cx, "draw-board"));
    assert!(board(&shell, cx).read_with(cx, |board, _| board.painted()) > 0);
    open_note(&shell, cx, "nota.md");
    assert!(shows(cx, "draw-embed"));
    assert_eq!(content(&dir, "nota.md"), note);
    assert_eq!(content(&dir, "desenho.excalidraw.md"), NOTE);
}

#[gpui_kit::test]
fn the_export_has_the_drawing_in_outlines_or_the_reason(cx: &mut TestAppContext) {
    let note = "![[desenho.excalidraw]]\n\n![[desenho.excalidraw.md]]\n\n![[site.excalidraw]]\n\n![[quebrado.excalidraw]]\n";
    let dir = drawings(note);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "nota.md");
    let html = export(&shell, cx, "nota.md");
    assert_eq!(
        html.matches("<figure class=\"drawing\"").count(),
        3,
        "{html}"
    );
    assert!(html.contains("aria-label=\"Desenho\""));
    assert!(html.contains("Linha 3:"), "{html}");
    // Contornos, sem fonte para instalar, e nada do texto do arquivo.
    assert!(!html.contains("<text") && !html.contains("\"elements\""));
    assert!(!html.contains("<script"));
    assert_eq!(content(&dir, "nota.md"), note);
}

/// Onde o ponto `at` da cena aparece na janela.
pub(crate) fn on_screen(shell: &Shell, cx: &mut VisualTestContext, at: [f64; 2]) -> Point<Pixels> {
    let camera = camera(shell, cx);
    let origin = cx.debug_bounds("draw-board").unwrap().origin;
    let [x, y] = [0, 1].map(|axis| (at[axis] * camera.zoom + camera.pan[axis]) as f32);
    origin + point(px(x), px(y))
}

/// O lugar do retângulo de `plain.excalidraw.md` no texto dado.
fn rectangle(text: &str) -> [f64; 2] {
    let scene = Scene::read(text).unwrap();
    let mut elements = scene.elements.iter();
    let found = elements.find(|one| one.id == "Rc3fQm9aTz").unwrap();
    [found.x, found.y]
}

#[gpui_kit::test]
fn a_dragged_element_is_written_to_the_note(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let zoom = camera(&shell, cx).zoom;
    let start = on_screen(&shell, cx, [120., 100.]);
    let end = start + point(px(40.), px(30.));
    let text = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| shell.active_text().unwrap().to_owned())
    };

    // Esc no meio do arrasto devolve a cena de antes.
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    keys(cx, "escape");
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    wait(cx, 5);
    assert_eq!(content(&dir, "desenho.excalidraw.md"), NOTE);

    let start = on_screen(&shell, cx, [120., 100.]);
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    settle(cx);
    let board = board(&shell, cx);
    assert_eq!(board.read_with(cx, |board, _| board.selected()), 1);
    let image = board.read_with(cx, |board, _| board.first_image());
    assert_eq!(text(cx), NOTE);

    // Depois da pausa o texto muda, sem o quadro ler nem pintar de novo.
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let moved = rectangle(&text(cx));
    let expected = [100.25 + 40. / zoom, 80. + 30. / zoom];
    assert!(
        (moved[0] - expected[0]).abs() < 0.01 && (moved[1] - expected[1]).abs() < 0.01,
        "{moved:?} {expected:?}"
    );
    let same = board.read_with(cx, |board, _| board.first_image());
    assert!(image.zip(same).is_some_and(|(a, b)| Arc::ptr_eq(&a, &b)));
    wait(cx, 5);
    assert_eq!(rectangle(&content(&dir, "desenho.excalidraw.md")), moved);

    // Fechar a aba antes da pausa não perde a seta do teclado.
    keys(cx, "shift-right");
    keys(cx, "ctrl-w");
    wait(cx, 5);
    let closed = rectangle(&content(&dir, "desenho.excalidraw.md"));
    assert_eq!(closed, [moved[0] + 5., moved[1]]);
}

#[gpui_kit::test]
fn a_gesture_made_while_the_drawing_is_read_again_is_kept(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let settings = Settings {
        appearance: Appearance {
            theme: ThemeChoice::Light,
            ..Appearance::default()
        },
        ..on()
    };
    let (shell, cx) = open(cx, &dir, settings);
    open_note(&shell, cx, "desenho.excalidraw.md");
    let at = on_screen(&shell, cx, [120., 100.]);
    cx.simulate_click(at, Modifiers::default());
    settle(cx);

    // A leitura do outro tema começa, e a seta chega antes de ela terminar.
    set_theme(cx, ThemeChoice::Dark);
    cx.update(|window, cx| window.draw(cx).clear(cx));
    keys(cx, "right");
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let text = shell.read_with(cx, |shell, _| shell.active_text().unwrap().to_owned());
    assert_eq!(rectangle(&text), [101.25, 80.]);
}

pub(crate) fn active_text(shell: &Shell, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, _| shell.active_text().unwrap().to_owned())
}

#[gpui_kit::test]
fn a_pulled_handle_resizes_the_element_and_its_picture(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    let zoom = camera(&shell, cx).zoom;
    let inside = on_screen(&shell, cx, [120., 100.]);
    cx.simulate_click(inside, Modifiers::default());
    settle(cx);
    let board = board(&shell, cx);
    let before = board.read_with(cx, |board, _| board.first_image()).unwrap();

    // A alça do canto de baixo, 8 px para fora do retângulo.
    let pad = 8. / zoom;
    let corner = on_screen(&shell, cx, [340.25 + pad, 200. + pad]);
    let end = corner + point(px(40.), px(30.));
    cx.simulate_mouse_down(corner, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    settle(cx);
    let after = board.read_with(cx, |board, _| board.first_image()).unwrap();
    assert!(after.size(0).width > before.size(0).width);

    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let scene = Scene::read(&active_text(&shell, cx)).unwrap();
    let found = scene.elements.iter().find(|one| one.id == "Rc3fQm9aTz");
    let found = found.unwrap();
    assert_eq!([found.x, found.y], [100.25, 80.]);
    let expected = [240. + 40. / zoom, 120. + 30. / zoom];
    assert!(
        (found.width - expected[0]).abs() < 0.01 && (found.height - expected[1]).abs() < 0.01,
        "{} {} {expected:?}",
        found.width,
        found.height
    );
}

#[gpui_kit::test]
fn losing_the_focus_in_a_drag_ends_the_gesture_where_it_is(cx: &mut TestAppContext) {
    let dir = drawings("x\n");
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "desenho.excalidraw.md");
    cx.update(|window, _| window.activate_window());
    settle(cx);
    let zoom = camera(&shell, cx).zoom;
    let start = on_screen(&shell, cx, [120., 100.]);
    let end = start + point(px(40.), px(30.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.update(|window, cx| window.blur(cx));
    settle(cx);
    // O botão continua apertado, mas o gesto já acabou.
    let further = end + point(px(50.), px(0.));
    cx.simulate_mouse_move(further, MouseButton::Left, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
    let moved = rectangle(&active_text(&shell, cx));
    let expected = [100.25 + 40. / zoom, 80. + 30. / zoom];
    assert!(
        (moved[0] - expected[0]).abs() < 0.01 && (moved[1] - expected[1]).abs() < 0.01,
        "{moved:?} {expected:?}"
    );
}

#[gpui_kit::test]
fn a_dragged_frame_takes_its_child_and_keeps_the_pictures(cx: &mut TestAppContext) {
    const FRAMED: &str = r#"{"type": "excalidraw", "version": 2, "elements": [
        {"id": "f", "type": "frame", "x": 0, "y": 0, "width": 200, "height": 200},
        {"id": "a", "type": "rectangle", "x": 50, "y": 50, "width": 20, "height": 20, "frameId": "f"}
    ]}"#;
    let dir = vault(&[("moldura.excalidraw", FRAMED)]);
    let (shell, cx) = open(cx, &dir, on());
    open_note(&shell, cx, "moldura.excalidraw");
    let zoom = camera(&shell, cx).zoom;
    let board = board(&shell, cx);
    let image = board.read_with(cx, |board, _| board.first_image()).unwrap();

    let edge = on_screen(&shell, cx, [0., 100.]);
    let end = edge + point(px(40.), px(30.));
    cx.simulate_mouse_down(edge, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_move(end, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::default());
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);

    let same = board.read_with(cx, |board, _| board.first_image()).unwrap();
    assert!(Arc::ptr_eq(&image, &same));
    assert_eq!(board.read_with(cx, |board, _| board.painted()), 2);
    let scene = Scene::read(&active_text(&shell, cx)).unwrap();
    let [x, y] = [40. / zoom, 30. / zoom];
    for (element, start) in scene.elements.iter().zip([0., 50.]) {
        assert!(
            (element.x - start - x).abs() < 0.01 && (element.y - start - y).abs() < 0.01,
            "{} {} {}",
            element.id,
            element.x,
            element.y
        );
    }
}
