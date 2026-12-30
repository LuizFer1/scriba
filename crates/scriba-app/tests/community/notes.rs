//! O que um plugin alcança das notas: o que ele lê, o que ele muda e o que a
//! pessoa pode desfazer.

use scriba_app::app::settings;
use scriba_core::vault::VaultPath;
use serde_json::{Value, json};

use super::blocks::{MIRROR, click, mirror, note, open_with, shown, wait_for};
use super::*;

/// Faz os pedidos num comando do plugin e devolve as respostas: o valor, ou o
/// tipo do erro.
fn ask(cx: &mut VisualTestContext, requests: Value) -> Vec<Value> {
    let id = requests.to_string();
    assert_eq!(
        call(cx, MIRROR, Message::Command { id }).unwrap().error,
        None
    );
    let answers = call(cx, MIRROR, Message::Status).unwrap().status.unwrap();
    let answers: Vec<Value> = serde_json::from_str(&answers).unwrap();
    let plain = |answer: Value| match answer.get("ok") {
        Some(value) => value.clone(),
        None => answer["error"]["kind"].clone(),
    };
    answers.into_iter().map(plain).collect()
}

fn read(path: &str) -> Value {
    json!({"ask": "notes.read", "path": path})
}

fn edit(path: &str, before: &str, text: &str) -> Value {
    json!({"ask": "notes.edit", "path": path, "before": before, "text": text})
}

fn create(path: &str) -> Value {
    json!({"ask": "notes.create", "path": path, "text": "nova\n"})
}

fn trash(path: &str) -> Value {
    json!({"ask": "notes.trash", "path": path})
}

/// Quem altera as notas de um vault com `Secreta` excluída.
fn writer<'a>(
    cx: &'a mut TestAppContext,
    notes: &[(&str, &str)],
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let (dir, shell, cx) = open_with(&mirror("\"notes:write\""), cx, notes);
    configure(&shell, cx, |config| {
        config.excluded_folders = vec!["Secreta".into()]
    });
    (dir, shell, cx)
}

pub fn configure(
    shell: &Shell,
    cx: &mut VisualTestContext,
    change: impl FnOnce(&mut scriba_core::vault::VaultConfig),
) {
    let store = shell.read_with(cx, |shell, _| shell.store().clone());
    store.update(cx, |store, cx| store.update_config(change, cx));
    settle(cx);
}

pub fn text_of(shell: &Shell, cx: &mut VisualTestContext) -> String {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.text().to_owned())
}

/// Espera o aviso das mudanças, com `title`.
fn told(cx: &mut VisualTestContext, title: &'static str) {
    cx.executor().advance_clock(Duration::from_millis(500));
    until(cx, |cx| cx.debug_bounds(title).is_some());
    settle(cx);
}

fn undo(cx: &mut VisualTestContext) {
    let at = cx.debug_bounds("plugin-undo").unwrap().center();
    cx.simulate_click(at, gpui_kit::Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn a_plugin_sees_only_the_visible_notes(cx: &mut TestAppContext) {
    let notes = [
        ("a.md", "alfa"),
        ("b/c.md", "alfa beta"),
        ("Secreta/x.md", "alfa"),
        (".oculta/y.md", "alfa"),
        ("foto.png", "alfa"),
    ];
    let (_dir, _shell, cx) = writer(cx, &notes);
    let search = json!({"ask": "notes.search", "query": "alfa", "limit": 1});
    let all = json!({"ask": "notes.search", "query": "alfa", "limit": 99});
    let answers = ask(cx, json!([{"ask": "notes.list"}, all, search]));
    assert_eq!(answers[0], json!(["a.md", "b/c.md"]));
    let mut found: Vec<_> = answers[1].as_array().unwrap().clone();
    found.sort_by_key(ToString::to_string);
    assert_eq!(found, [json!("a.md"), json!("b/c.md")]);
    assert_eq!(answers[2].as_array().unwrap().len(), 1);
}

#[gpui_kit::test]
fn another_name_for_a_note_does_not_reach_it(cx: &mut TestAppContext) {
    let (dir, _shell, cx) = writer(cx, &[("b/c.md", "x"), ("Secreta/x.md", "s")]);
    for path in [
        "Secreta/x.md",
        "secreta/x.md",
        "Secreta./x.md",
        "b/../Secreta/x.md",
        "B/c.md",
        "./b/c.md",
        "b//c.md",
        "b/c.md ",
        "b/c",
        "",
        ".scriba/config.json",
    ] {
        let answers = ask(cx, json!([read(path), edit(path, "s", "!"), trash(path)]));
        assert_eq!(answers, ["not_found"; 3], "{path}");
    }
    assert_eq!(content(&dir, "Secreta/x.md"), "s");
}

#[gpui_kit::test]
fn a_new_note_stays_out_of_the_excluded_folders(cx: &mut TestAppContext) {
    let (dir, _shell, cx) = writer(cx, &[("Pasta/a.md", "x"), ("Secreta/x.md", "s")]);
    for (path, expected) in [
        ("Secreta/n.md", "denied"),
        ("SECRETA/n.md", "denied"),
        (".scriba/n.md", "denied"),
        ("Pasta/n.txt", "denied"),
        ("../n.md", "invalid"),
        ("Pasta/a?.md", "invalid"),
        ("Pasta/a.md", "conflict"),
    ] {
        assert_eq!(ask(cx, json!([create(path)])), [expected], "{path}");
    }
    if cfg!(windows) {
        assert_eq!(ask(cx, json!([create("Secreta./n.md")])), ["denied"]);
        // A resposta é o caminho que vale para os outros pedidos.
        let made = ask(cx, json!([create("pasta/n.md"), read("Pasta/n.md")]));
        assert_eq!(made, ["Pasta/n.md", "nova\n"]);
    }
    assert_eq!(ask(cx, json!([create("Outra/n.md")])), ["Outra/n.md"]);
    assert_eq!(content(&dir, "Outra/n.md"), "nova\n");
    assert!(!dir.path().join("Secreta/n.md").exists());
}

#[gpui_kit::test]
fn an_open_note_is_read_and_changed_in_the_editor(cx: &mut TestAppContext) {
    let (dir, shell, cx) = writer(cx, &[("a.md", "um\n")]);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.update(|window, cx| {
        use gpui_kit::Focusable as _;
        window.focus(&editor.focus_handle(cx), cx);
        editor.update(cx, |editor, cx| editor.select(0..0, cx));
    });
    type_text(cx, "x");
    assert_eq!(content(&dir, "a.md"), "um\n", "ainda não foi gravado");
    let answers = ask(
        cx,
        json!([
            read("a.md"),
            edit("a.md", "um\n", "velho"),
            edit("a.md", "xum\n", "dois\n")
        ]),
    );
    assert_eq!(answers, [json!("xum\n"), json!("conflict"), Value::Null]);
    assert_eq!(text_of(&shell, cx), "dois\n");
    keys(cx, "ctrl-z");
    assert_eq!(text_of(&shell, cx), "xum\n");
    cx.executor().advance_clock(Duration::from_millis(500));
    settle(cx);
    assert!(cx.debug_bounds("plugin-changed").is_none());
}

#[gpui_kit::test]
fn changes_to_closed_notes_can_be_undone(cx: &mut TestAppContext) {
    let notes = [("a.md", "a\n"), ("b.md", "b\r\n"), ("c.md", "c\n")];
    let (dir, _shell, cx) = writer(cx, &notes);
    let changes = json!([
        edit("b.md", "b\r\n", "b1\r\n"),
        edit("b.md", "b1\r\n", "b2\r\n"),
        edit("c.md", "c\n", "c1\n"),
        create("d.md")
    ]);
    ask(cx, changes);
    assert_eq!(content(&dir, "b.md"), "b2\r\n");
    told(cx, "plugin-changed-Espelho alterou 3 notas");
    assert!(cx.debug_bounds("plugin-changed-b, c, d").is_some());
    // Mudou depois do plugin: não é dele para desfazer.
    std::fs::write(dir.path().join("c.md"), "da pessoa\n").unwrap();
    undo(cx);
    assert_eq!(content(&dir, "b.md"), "b\r\n");
    assert_eq!(content(&dir, "c.md"), "da pessoa\n");
    assert!(!dir.path().join("d.md").exists());
    let left = "plugin-undone-Mudaram depois e ficaram como estão: c";
    assert!(cx.debug_bounds(left).is_some());
}

#[gpui_kit::test]
fn a_trashed_note_comes_back(cx: &mut TestAppContext) {
    let (dir, shell, cx) = writer(cx, &[("a.md", "a\n"), ("b/c.md", "c\n")]);
    open_note(&shell, cx, "b/c.md");
    assert_eq!(ask(cx, json!([trash("b/c.md")])), [Value::Null]);
    assert!(!dir.path().join("b/c.md").exists());
    assert_eq!(tabs(&shell, cx).len(), 1);
    told(cx, "plugin-changed-Espelho mandou uma nota para a lixeira");
    undo(cx);
    assert_eq!(content(&dir, "b/c.md"), "c\n");
    assert_eq!(ask(cx, json!([read("b/c.md")])), ["c\n"]);
}

#[gpui_kit::test]
fn the_daily_note_follows_the_vault(cx: &mut TestAppContext) {
    let (dir, shell, cx) = writer(cx, &[("a.md", "a"), ("Modelo.md", "# {{title}}\n")]);
    configure(&shell, cx, |config| {
        config.daily_folder = "Dias".into();
        config.daily_format = "---".into();
        config.daily_template = "Modelo".into();
    });
    let daily = |create: bool| json!({"ask": "notes.daily", "create": create});
    assert_eq!(ask(cx, json!([daily(false)])), ["Dias/---.md"]);
    assert!(!dir.path().join("Dias").exists());
    let answers = ask(cx, json!([daily(true), read("Dias/---.md"), daily(true)]));
    assert_eq!(answers, ["Dias/---.md", "# ---\n", "Dias/---.md"]);
    configure(&shell, cx, |config| config.daily_folder = "Secreta".into());
    assert_eq!(ask(cx, json!([daily(true)])), ["denied"]);
}

#[gpui_kit::test]
fn drawing_a_block_reads_the_notes(cx: &mut TestAppContext) {
    let text = note(MIRROR, "pede");
    let config = mirror("\"notes:read\"");
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", &text), ("b.md", "")]);
    wait_for(&shell, cx, r#"{"ok":["b.md","nota.md"]}"#);
}

#[gpui_kit::test]
fn the_reading_time_follows_the_note(cx: &mut TestAppContext) {
    let config = Config::with(&["tempo-de-leitura"]);
    let text = note("leitura", "");
    let (_dir, shell, cx) = open_with(&config, cx, &[("nota.md", &text)]);
    // `Nota`, a cerca com o nome do bloco e `fim`.
    wait_for(&shell, cx, "3 palavras");
    let path = vault_path("nota.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell
            .edit_note(&path, |text| format!("{text}mais duas\n"), window, cx)
            .unwrap();
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_for(&shell, cx, "5 palavras");
    assert!(!shown(&shell, cx).contains("3 palavras"));
}

#[gpui_kit::test]
fn another_vault_starts_the_plugin_again(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = writer(cx, &[("a.md", "x")]);
    let turn = |cx: &mut VisualTestContext| {
        let block = scriba_plugin_api::Block::new(MIRROR, "a");
        let content = call(cx, MIRROR, Message::Block(block)).unwrap().content;
        serde_json::to_value(content).unwrap()["parts"][0]["text"].clone()
    };
    assert_eq!((turn(cx), turn(cx)), (json!("a #1"), json!("a #2")));
    let other = vault(&[("z.md", "z")]);
    let root = other.path().to_owned();
    let mode = scriba_app::workspace::panels::VaultMode::Normal;
    on_shell(&shell, cx, |shell, window, cx| {
        shell.switch_vault(root, mode, None, window, cx)
    });
    assert_eq!(turn(cx), json!("a #1"));
    assert_eq!(ask(cx, json!([{"ask": "notes.list"}])), [json!(["z.md"])]);
    assert!(cx.update(|_, cx| !settings(cx).plugins.is_empty()));
}

/// A busca roda na janela: uma pergunta enorme a deixaria parada.
#[gpui_kit::test]
fn a_search_has_a_size(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = writer(cx, &[("a.md", "alfa")]);
    let search = |query: String| json!({"ask": "notes.search", "query": query, "limit": 9});
    let long = format!("alfa{}", " -zq".repeat(1000));
    let answers = ask(cx, json!([search("alfa".into()), search(long)]));
    assert_eq!(answers, [json!(["a.md"]), json!("too_large")]);
}

/// Aberta por outro nome, a nota de uma pasta excluída não pareceria uma.
#[gpui_kit::test]
fn a_link_opens_the_note_by_its_real_name(cx: &mut TestAppContext) {
    let link = r#"{"parts": [{"type": "link", "label": "Outra", "target": "PASTA/outra.md"}]}"#;
    let notes = [("nota.md", &*note(MIRROR, link)), ("Pasta/outra.md", "x")];
    let (dir, shell, cx) = open_with(&mirror(""), cx, &notes);
    // Só onde o disco aceita os dois nomes.
    if !dir.path().join("PASTA/outra.md").exists() {
        return;
    }
    wait_for(&shell, cx, "Outra");
    settle(cx);
    click(cx, "plugin-link");
    let open = shell.read_with(cx, |shell, _| shell.active_path());
    assert_eq!(open, VaultPath::new("Pasta/outra.md").ok());
}
