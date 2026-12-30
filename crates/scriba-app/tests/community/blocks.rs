//! Os blocos que um plugin desenha, na nota e na exportação.

use gpui_kit::{Bounds, Focusable as _, Modifiers, Pixels, px};
use scriba_app::settings::ThemeChoice;
use scriba_app::views::export::html_to;
use scriba_app::workspace::note_view::NoteMode;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_plugin_community::Blocks;

use super::*;

pub const MIRROR: &str = "espelho";

/// Uma configuração com o plugin que mostra o que está no bloco `espelho`.
pub fn mirror(permissions: &str) -> Config {
    mirror_with(permissions, r#""blocks": ["espelho"]"#)
}

pub fn mirror_with(permissions: &str, contributes: &str) -> Config {
    let mut config = Config::with(&[]);
    let folder = config.folder(MIRROR);
    std::fs::create_dir_all(&folder).unwrap();
    let manifest = format!(
        r#"{{"id": "espelho", "version": "1.0.0", "api": "1.0", "name": {{"en": "Espelho"}},
        "summary": {{"en": "x"}}, "author": "a", "license": "MIT",
        "repository": "https://github.com/a/b", "icon": "puzzle",
        "permissions": [{permissions}], "contributes": {{{contributes}}}}}"#
    );
    std::fs::write(folder.join("manifest.json"), manifest).unwrap();
    write_wasm("scriba-test-mirror", &folder);
    config.accept(MIRROR);
    config
}

pub fn note(language: &str, body: &str) -> String {
    format!("# Nota\n\n```{language}\n{body}\n```\n\nfim\n")
}

fn blocks<T>(
    shell: &Shell,
    cx: &mut VisualTestContext,
    read: impl FnOnce(&Blocks, &App) -> T,
) -> T {
    shell.read_with(cx, |shell, cx| {
        let blocks = shell.block_host::<Blocks>().expect("blocos");
        read(blocks.read(cx), cx)
    })
}

/// O texto de cada bloco, um por linha.
pub fn shown(shell: &Shell, cx: &mut VisualTestContext) -> String {
    blocks(shell, cx, |blocks, cx| {
        let texts = blocks
            .contents(cx)
            .into_iter()
            .map(|view| view.read(cx).texts(cx).join("|"));
        texts.collect::<Vec<_>>().join("\n")
    })
}

pub fn wait_for(shell: &Shell, cx: &mut VisualTestContext, text: &str) {
    let came = happens(cx, |cx| shown(shell, cx).contains(text));
    assert!(came, "{text} não veio: {}", shown(shell, cx));
}

pub fn pause(cx: &mut VisualTestContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    settle(cx);
}

fn bounds(cx: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    cx.debug_bounds(selector).expect(selector)
}

pub fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = bounds(cx, selector).center();
    cx.simulate_click(at, Modifiers::default());
    settle(cx);
}

/// A nota `nota.md` com um bloco, aberta depois que os plugins carregaram.
pub fn open_with<'a>(
    config: &Config,
    cx: &'a mut TestAppContext,
    notes: &[(&str, &str)],
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let dir = vault(notes);
    let (shell, cx) = config.open(cx, dir.path());
    let ids: Vec<_> = config.records.plugins.keys().cloned().collect();
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| {
            ids.iter().all(|id| community.loaded(id).is_some())
        })
    });
    settle(cx);
    testing::open_note(&shell, cx, notes[0].0);
    (dir, shell, cx)
}

#[gpui_kit::test]
fn the_block_shows_in_live_reading_and_inside_an_embed(cx: &mut TestAppContext) {
    let config = Config::with(&["tempo-de-leitura"]);
    let text = note("leitura", "uma duas três");
    let notes = [
        ("nota.md", text.as_str()),
        ("fora.md", "# Fora\n\n![[nota]]\n"),
    ];
    let (_dir, shell, cx) = open_with(&config, cx, &notes);
    let expected = "**1 min** de leitura · 3 palavras";
    wait_for(&shell, cx, expected);
    settle(cx);
    let live = bounds(cx, "plugin-content");
    assert!(live.size.height > px(10.));
    assert!(top_of(&shell, cx, "fim") >= f32::from(live.bottom()));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx)
    });
    bounds(cx, "plugin-content");
    open_note(&shell, cx, "fora.md");
    until(cx, |cx| shown(&shell, cx).matches(expected).count() == 2);
}

#[gpui_kit::test]
fn typing_asks_once_after_a_pause_and_keeps_what_was_there(cx: &mut TestAppContext) {
    let text = note(MIRROR, "a");
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("nota.md", &text)]);
    wait_for(&shell, cx, "a #1");
    settle(cx);
    click(cx, "plugin-block");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let at = editor.read_with(cx, |editor, _| editor.cursor());
    assert_eq!(at, text.find("a\n```").unwrap(), "o clique entra no bloco");
    for letter in ["b", "c", "d"] {
        type_text(cx, letter);
    }
    assert_eq!(shown(&shell, cx), "a #1");
    pause(cx);
    wait_for(&shell, cx, "bcda #2");
    assert_eq!(
        blocks(&shell, cx, |blocks, cx| blocks.contents(cx).len()),
        1
    );
}

/// O que o bloco mostra depois que se escreve em outro lugar da nota.
fn after_an_edit_elsewhere(cx: &mut TestAppContext, permissions: &str, expected: &str) {
    let text = note(MIRROR, "a");
    let (_dir, shell, cx) = open_with(&mirror(permissions), cx, &[("nota.md", &text)]);
    wait_for(&shell, cx, "a #1");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|window, cx| {
        window.focus(&editor.focus_handle(cx), cx);
        editor.update(cx, |editor, cx| {
            let end = editor.text().len();
            editor.select(end..end, cx);
        });
    });
    type_text(cx, "x");
    pause(cx);
    wait_for(&shell, cx, expected);
    // Tempo de sobra para um pedido que não devia existir.
    std::thread::sleep(Duration::from_millis(100));
    pause(cx);
    assert_eq!(shown(&shell, cx), expected);
}

#[gpui_kit::test]
fn who_reads_notes_is_asked_again_when_the_note_changes(cx: &mut TestAppContext) {
    after_an_edit_elsewhere(cx, "\"notes:read\"", "a #2");
}

#[gpui_kit::test]
fn who_does_not_read_notes_is_left_alone(cx: &mut TestAppContext) {
    after_an_edit_elsewhere(cx, "", "a #1");
}

#[gpui_kit::test]
fn another_theme_asks_again(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("nota.md", &note(MIRROR, "a"))]);
    wait_for(&shell, cx, "a #1");
    cx.update(|_, cx| {
        let mut appearance = scriba_app::app::settings(cx).appearance.clone();
        appearance.theme = match cx.theme().mode.is_dark() {
            true => ThemeChoice::Light,
            false => ThemeChoice::Dark,
        };
        scriba_app::app::update_settings(cx, |settings| settings.appearance = appearance);
    });
    settle(cx);
    pause(cx);
    wait_for(&shell, cx, "a #2");
}

#[gpui_kit::test]
fn buttons_and_fields_go_to_the_plugin_and_the_answer_comes_back(cx: &mut TestAppContext) {
    let body = r#"{"parts": [
        {"type": "button", "id": "ir", "label": "Ir", "main": true},
        {"type": "checkbox", "id": "caixa", "label": "Marcar", "checked": false},
        {"type": "input", "id": "nome", "label": "Nome"},
        {"type": "select", "id": "cor", "label": "Cor", "value": "a",
         "choices": [{"value": "a", "label": "Azul"}, {"value": "b", "label": "Bege"}]},
        {"type": "nova"}]}"#;
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("nota.md", &note(MIRROR, body))]);
    wait_for(&shell, cx, "Unknown");
    settle(cx);
    bounds(cx, "plugin-unknown");
    click(cx, "plugin-button-ir");
    wait_for(&shell, cx, "ir=null");
    settle(cx);
    click(cx, "plugin-check-caixa");
    wait_for(&shell, cx, "caixa=true");
    settle(cx);
    click(cx, "plugin-input-nome");
    type_text(cx, "Ana");
    assert!(!shown(&shell, cx).contains("nome="), "espera a pausa");
    pause(cx);
    wait_for(&shell, cx, "nome=\"Ana\"");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let text = editor.read_with(cx, |editor, _| editor.text().to_owned());
    assert!(!text.contains("Ana"), "nada foi para a nota");
}

#[gpui_kit::test]
fn inside_an_embed_nothing_is_clicked(cx: &mut TestAppContext) {
    let body = r#"{"parts": [{"type": "button", "id": "ir", "label": "Ir"}]}"#;
    let notes = [
        ("fora.md", "# Fora\n\n![[nota]]\n"),
        ("nota.md", &note(MIRROR, body)),
    ];
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &notes);
    wait_for(&shell, cx, "Button");
    settle(cx);
    click(cx, "plugin-button-ir");
    std::thread::sleep(Duration::from_millis(100));
    settle(cx);
    assert!(!shown(&shell, cx).contains("ir="));
}

fn problems(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    let texts = blocks(shell, cx, |blocks, cx| blocks.problems(cx));
    texts.iter().map(ToString::to_string).collect()
}

#[gpui_kit::test]
fn an_error_of_the_plugin_shows_and_can_be_tried_again(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("nota.md", &note(MIRROR, "erro"))]);
    until(cx, |cx| problems(&shell, cx) == ["Espelho: sem dados"]);
    settle(cx);
    click(cx, "plugin-retry");
    wait_for(&shell, cx, "erro #2");
    assert!(problems(&shell, cx).is_empty());
}

#[gpui_kit::test]
fn a_plugin_that_breaks_says_so(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &[("nota.md", &note(MIRROR, "panic"))]);
    until(cx, |cx| {
        problems(&shell, cx) == ["Espelho parou por um erro."]
    });
}

#[gpui_kit::test]
fn a_link_to_a_note_opens_it(cx: &mut TestAppContext) {
    let link = r#"{"type": "link", "label": "Outra", "target": "outra.md"}"#;
    click_opens_the_note(cx, link, "plugin-link");
}

#[gpui_kit::test]
fn a_line_of_a_list_opens_its_note(cx: &mut TestAppContext) {
    let list = r#"{"type": "list", "items": [{"text": "Outra", "note": "outra.md"}]}"#;
    click_opens_the_note(cx, list, "plugin-item-0");
}

fn click_opens_the_note(cx: &mut TestAppContext, part: &str, selector: &'static str) {
    let body = &format!(r#"{{"parts": [{part}]}}"#);
    let notes = [("nota.md", &*note(MIRROR, body)), ("outra.md", "x")];
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &notes);
    wait_for(&shell, cx, "Outra");
    settle(cx);
    click(cx, selector);
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, VaultPath::new("outra.md").ok());
}

#[gpui_kit::test]
fn a_chart_is_painted_and_a_dangerous_drawing_is_not(cx: &mut TestAppContext) {
    let mut config = mirror("");
    write_example("barras", &config.folder("barras"));
    config.accept("barras");
    let mask = r#"{"parts": [{"type": "svg", "label": "x", "svg": "<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'><mask/></svg>"}]}"#;
    let text = format!(
        "{}\n{}",
        note("barras", "Café: 12\nChá: 7"),
        note(MIRROR, mask)
    );
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", &text)]);
    wait_for(&shell, cx, "Café 12, Chá 7");
    wait_for(&shell, cx, "O desenho usa mask, que o Scriba não aceita.");
    settle(cx);
    let picture = bounds(cx, "plugin-picture");
    assert!(picture.size.width > px(200.), "{picture:?}");
    assert_eq!(picture.size.height.round(), px(60.));
}

#[gpui_kit::test]
fn the_exported_page_has_the_blocks_with_the_light_colors(cx: &mut TestAppContext) {
    let mut config = mirror("");
    write_example("barras", &config.folder("barras"));
    config.accept("barras");
    let parts = r#"{"parts": [{"type": "text", "text": "<oi>"}, {"type": "button", "id": "a", "label": "Sumir"}]}"#;
    let text = format!(
        "{}\n{}\n{}",
        note("barras", "Café: 12"),
        note(MIRROR, parts),
        note(MIRROR, "panic")
    );
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", &text)]);
    wait_for(&shell, cx, "Café 12");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let nota = VaultPath::new("nota.md").unwrap();
    let writing = shell.read_with(cx, |shell, cx| html_to(shell, &nota, &dest, cx));
    assert!(cx.foreground_executor().block_test(writing).is_ok());
    let html = std::fs::read_to_string(&dest).unwrap();
    let light = cx.update(|_, cx| {
        let light = scriba_app::theme::light_theme(cx).foreground;
        let light = gpui_kit::Rgba::from(light);
        let [r, g, b] = [light.r, light.g, light.b].map(|c| (c * 255.).round() as u8);
        format!("fill=\"#{r:02x}{g:02x}{b:02x}\"")
    });
    assert!(
        html.contains("aria-label=\"Café 12\"") && html.contains(&light),
        "{html}"
    );
    assert!(html.contains("<p>&lt;oi&gt;</p>") && !html.contains("Sumir"));
    assert!(html.contains("Espelho parou por um erro."));
}

/// A janela atende o pedido do plugin enquanto a exportação espera em outra
/// thread, como no app: no teste, o executor do GPUI tem uma thread só.
#[gpui_kit::test]
fn an_exported_block_can_read_the_notes(cx: &mut TestAppContext) {
    let config = mirror("\"notes:read\"");
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", ""), ("b.md", "")]);
    let nota = VaultPath::new("nota.md").unwrap();
    let result = shell.read_with(cx, |shell, cx| {
        shell.block_exporters(cx)[MIRROR]("pede", &nota)
    });
    let BlockResult::Later(run) = result else {
        panic!("a exportação esperaria na janela");
    };
    let waiting = std::thread::spawn(run);
    until(cx, |_| waiting.is_finished());
    let BlockResult::Several(parts) = waiting.join().unwrap() else {
        panic!("sem partes");
    };
    let [BlockResult::Text { text, .. }] = parts.as_slice() else {
        panic!("era um texto");
    };
    assert_eq!(text, r#"{"ok":["b.md","nota.md"]}"#);
}
