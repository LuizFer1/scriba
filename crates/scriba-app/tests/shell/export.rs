use gpui_kit::component::ActiveTheme as _;
use scriba_app::settings::{Appearance, ThemeChoice};
use scriba_app::views::export::{PdfBrowser, html_to};

use super::plugins::turn;
use super::*;

const NOTE: &str = "# Relatório\n\n%%segredo%%\n\nTexto ==realçado== aqui.\n\n![[parte]]\n\n![[foto.png]]\n\n```query\ntag:#x\n```\n\n```tasks\nnot done\n```\n";

/// Um PNG de 1x1 pixel.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52, 0, 0, 0,
    1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1f, 0x15, 0xc4, 0x89, 0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

/// O HTML de `note` como o comando o gravaria em `dest`.
pub(super) fn export_to(
    shell: &Shell,
    cx: &mut VisualTestContext,
    note: &str,
    dest: &Path,
) -> String {
    let note = vault_path(note);
    let writing = shell.read_with(cx, |shell, cx| html_to(shell, &note, dest, cx));
    assert!(cx.foreground_executor().block_test(writing).is_ok());
    std::fs::read_to_string(dest).unwrap()
}

fn files_in(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[gpui_kit::test]
fn export_writes_only_the_destination_with_the_blocks_as_they_are_now(cx: &mut TestAppContext) {
    let dir = vault(&[
        ("nota.md", NOTE),
        ("parte.md", "Trecho embutido.\n"),
        ("a.md", "um #x qualquer\n- [ ] fazer a tarefa\n"),
    ]);
    std::fs::write(dir.path().join("foto.png"), PNG).unwrap();
    let path = dir.path().join("nota.md");
    let (bytes, modified) = (
        std::fs::read(&path).unwrap(),
        std::fs::metadata(&path).unwrap().modified().unwrap(),
    );
    let before = files_in(dir.path());
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let html = export_to(&shell, cx, "nota.md", &dest);
    assert!(html.contains("<mark>"));
    assert!(html.contains("Trecho embutido."));
    assert!(html.contains("data:image/png;base64,"));
    assert!(html.contains("<li>a</li>"), "resultado da query");
    assert!(html.contains("fazer a tarefa"), "resultado do bloco tasks");
    assert!(!html.contains("%%") && !html.contains("segredo"));
    assert!(!html.contains("src=\"http"));
    assert_eq!(std::fs::read(&path).unwrap(), bytes);
    assert_eq!(
        std::fs::metadata(&path).unwrap().modified().unwrap(),
        modified
    );
    assert_eq!(files_in(dir.path()), before);
    assert_eq!(files_in(out.path()), ["nota.html"]);
}

fn export_ready(cx: &mut TestAppContext) -> (TempDir, Shell, &mut VisualTestContext) {
    let dir = vault(&[("nota.md", "# T\n\ncorpo\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "nota.md");
    (dir, shell, cx)
}

fn click_export(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_palette_command_opens_the_dialog_and_escape_closes_it(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = export_ready(cx);
    run_from_palette(cx, "cmd.note_export_html");
    assert!(has_dialog(cx));
    assert!(cx.debug_bounds("export-frontmatter").is_some());
    keys(cx, "escape");
    assert!(!has_dialog(cx));
}

#[gpui_kit::test]
fn confirming_writes_the_chosen_file_and_remembers_the_choice(cx: &mut TestAppContext) {
    let (dir, _shell, cx) = export_ready(cx);
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("saida.html");
    run_from_palette(cx, "cmd.note_export_html");
    click_export(cx, "export-frontmatter");
    click_export(cx, "export-ok");
    let chosen = dest.clone();
    cx.simulate_new_path_selection(move |_| Some(chosen));
    settle(cx);
    assert!(std::fs::read_to_string(&dest).unwrap().contains("corpo"));
    assert!(!has_dialog(cx));
    assert!(cx.update(|_, cx| scriba_app::app::settings(cx).export.include_frontmatter));
    run_from_palette(cx, "cmd.note_export_html");
    assert!(has_dialog(cx));
    assert!(
        !files_in(dir.path())
            .iter()
            .any(|name| name.ends_with(".html"))
    );
}

#[gpui_kit::test]
fn cancelling_the_system_dialog_creates_no_file(cx: &mut TestAppContext) {
    let (dir, _shell, cx) = export_ready(cx);
    run_from_palette(cx, "cmd.note_export_html");
    click_export(cx, "export-ok");
    cx.simulate_new_path_selection(|_| None);
    settle(cx);
    assert!(
        !files_in(dir.path())
            .iter()
            .any(|name| name.ends_with(".html"))
    );
}

fn no_browser(cx: &mut VisualTestContext) {
    cx.update(|_, cx| cx.set_global(PdfBrowser(None)));
}

#[gpui_kit::test]
fn pdf_without_a_browser_warns_before_asking_for_a_destination(cx: &mut TestAppContext) {
    let (dir, _shell, cx) = export_ready(cx);
    no_browser(cx);
    let note = content(&dir, "nota.md");
    let before = files_in(dir.path());
    run_from_palette(cx, "cmd.note_export_pdf");
    click_export(cx, "export-ok");
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
    assert!(!cx.did_prompt_for_new_path());
    assert_eq!(files_in(dir.path()), before);
    assert_eq!(content(&dir, "nota.md"), note);
}

#[gpui_kit::test]
fn pdf_fields_show_only_in_the_pdf_dialog_and_are_remembered(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = export_ready(cx);
    no_browser(cx);
    run_from_palette(cx, "cmd.note_export_html");
    assert!(cx.debug_bounds("export-letter").is_none());
    keys(cx, "escape");
    run_from_palette(cx, "cmd.note_export_pdf");
    for id in ["export-letter", "export-margin", "export-page-numbers"] {
        assert!(cx.debug_bounds(id).is_some(), "{id}");
    }
    click_export(cx, "export-letter");
    click_export(cx, "export-page-numbers");
    click_export(cx, "export-ok");
    let export = cx.update(|_, cx| scriba_app::app::settings(cx).export.clone());
    assert_eq!(export.paper, scriba_app::settings::PaperChoice::Letter);
    assert!(!export.page_numbers);
    assert_eq!(export.margin_mm, 20);
}

/// Desligado com o diálogo aberto ou com o destino ainda por escolher, a
/// exportação termina.
#[gpui_kit::test]
fn an_export_under_way_finishes_when_the_plugin_leaves(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = export_ready(cx);
    let out = tempfile::tempdir().unwrap();
    for (name, off_before_confirm) in [("dialogo.html", true), ("destino.html", false)] {
        run_from_palette(cx, "cmd.note_export_html");
        if off_before_confirm {
            turn(cx, "export", false);
            assert!(has_dialog(cx));
        }
        click_export(cx, "export-ok");
        turn(cx, "export", false);
        let dest = out.path().join(name);
        let chosen = dest.clone();
        cx.simulate_new_path_selection(move |_| Some(chosen));
        settle(cx);
        let html = std::fs::read_to_string(&dest).unwrap();
        assert!(html.contains("corpo") && html.trim_end().ends_with("</html>"));
        turn(cx, "export", true);
    }
    assert_eq!(files_in(out.path()), ["destino.html", "dialogo.html"]);
}

const DIAGRAMS: &str = "```mermaid\nflowchart LR\n  A[Ação] --> B\n```\n\n```mermaid\nsequenceDiagram\n  A->>B: oi\n```\n\n```mermaid\nsequenceDiagram\n  A->>B: oi\n```\n\n```mermaid\nnada disto\n```\n\n```mermaid\nflowchart LR\n  A[\"<script>x()</script>\"] -->|onclick=x| B\n  click A href \"https://evil.example\"\n  click B \"javascript:alert(1)\"\n```\n\n```mermaid\nstateDiagram-v2\n  A --> B\n```\n\n```mermaid\nclassDiagram\n  A <|-- B\n```\n\n```mermaid\n```\n";

/// Exporta `nota.md` com o Mermaid ligado ou não.
fn exported(cx: &mut TestAppContext, mermaid: bool, theme: ThemeChoice) -> String {
    let dir = vault(&[("nota.md", DIAGRAMS)]);
    let settings = Settings {
        plugins: [("mermaid".to_owned(), mermaid)].into(),
        appearance: Appearance {
            theme,
            ..Appearance::default()
        },
        ..Settings::default()
    };
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "nota.md");
    let dark = cx.update(|_, cx| cx.theme().mode.is_dark());
    assert_eq!(dark, theme == ThemeChoice::Dark);
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    export_to(&shell, cx, "nota.md", &dest)
}

/// Os valores de `id="…"` do documento.
fn ids(html: &str) -> Vec<&str> {
    html.split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[gpui_kit::test]
fn diagrams_go_out_as_svg_with_their_own_ids_and_no_address(cx: &mut TestAppContext) {
    let html = exported(cx, true, ThemeChoice::Light);
    let figures = html.matches("<figure class=\"drawing\"").count();
    assert_eq!(figures, 6, "{html}");
    assert_eq!(html.matches("<svg").count(), figures);
    assert!(html.contains("Ação"));
    assert!(!html.contains("language-mermaid") && !html.contains("flowchart LR"));
    assert!(
        html.contains("<p class=\"unavailable\">"),
        "erro vira frase"
    );
    assert!(html.contains("<p class=\"unavailable\">Diagrama vazio.</p>"));
    let found = ids(&html);
    let unique: std::collections::HashSet<_> = found.iter().collect();
    assert!(found.len() >= 3 && unique.len() == found.len(), "{found:?}");
    let without_namespaces: String = html
        .split("xmlns")
        .enumerate()
        .map(|(at, part)| match at {
            0 => part,
            _ => part.splitn(3, '"').nth(2).unwrap_or_default(),
        })
        .collect();
    assert!(!without_namespaces.contains("http"));
    assert!(!html.contains("<script") && !html.contains("javascript:"));
    let attribute = html
        .split('<')
        .filter_map(|tag| tag.split_once('>'))
        .any(|(tag, _)| tag.contains(" on"));
    assert!(!attribute, "atributo de evento");
}

#[gpui_kit::test]
fn a_dark_theme_exports_the_light_diagrams(cx: &mut TestAppContext) {
    let light = exported(&mut cx.clone(), true, ThemeChoice::Light);
    let dark = exported(cx, true, ThemeChoice::Dark);
    let figures = |html: &str| html.split_once("<body>").map(|(_, body)| body.to_owned());
    assert_eq!(figures(&light), figures(&dark));
    assert!(dark.contains("#1a1a1c") && !dark.contains("#ececef"));
}

#[gpui_kit::test]
fn without_the_plugin_diagrams_go_out_as_code(cx: &mut TestAppContext) {
    let html = exported(cx, false, ThemeChoice::Light);
    assert!(html.contains("<pre><code class=\"language-mermaid\">flowchart LR"));
    assert!(!html.contains("<svg") && !html.contains("<figure"));
}
