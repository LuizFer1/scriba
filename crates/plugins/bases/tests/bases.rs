//! O `.base` como aba, numa tela de mentira, só com o plugin de Bases.

use std::path::{Path, PathBuf};

use gpui_kit::{App, Modifiers, TestAppContext, VisualTestContext};
use scriba_plugin_bases::{BaseView, PLUGIN};
use scriba_shell::app;
use scriba_shell::settings::Settings;
use scriba_shell::testing::{self, *};
use scriba_shell::workspace::note_view::NoteMode;

fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &[PLUGIN]);
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, init, settings, folder)
}

const BASE: &str = "filters:\n  and:\n    - 'file.ext == \"md\"'\n";

fn mode(shell: &Shell, cx: &mut VisualTestContext) -> NoteMode {
    cx.update(|_, cx| shell.read(cx).mode(cx))
}

#[gpui_kit::test]
fn opening_a_base_creates_a_source_tab_with_its_text(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE), ("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "x.base");
    assert_eq!(tabs(&shell, cx), ["x.base"]);
    assert_eq!(mode(&shell, cx), NoteMode::Source);
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some(BASE));
}

#[gpui_kit::test]
fn clicking_a_base_link_opens_its_tab(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE), ("a.md", "# A\n\nveja [[x.base]]\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    click_text(&shell, cx, "x.base", Modifiers::default());
    assert_eq!(active(&shell, cx).as_deref(), Some("x.base"));
}

#[gpui_kit::test]
fn a_base_tab_comes_back_with_the_vault_and_bytes_stay_intact(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "x.base");
    let other = vault(&[]);
    for folder in [other.path(), dir.path()] {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_external(folder, window, cx));
        });
        settle(cx);
    }
    assert_eq!(tabs(&shell, cx), ["x.base"]);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    assert_eq!(content(&dir, "x.base"), BASE);
}

#[gpui_kit::test]
fn open_external_accepts_a_base_inside_the_vault(cx: &mut TestAppContext) {
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let file = dir.path().join("x.base");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_external(&file, window, cx)
    });
    assert_eq!(tabs(&shell, cx), ["x.base"]);
}

#[gpui_kit::test]
fn base_new_from_the_palette_creates_the_template_and_opens_it_as_source(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    run_from_palette(cx, "cmd.base_new");
    settle(cx);
    let name = format!("{}.base", scriba_shell::i18n::t("note.untitled"));
    let text = content(&dir, &name);
    let view = scriba_shell::i18n::t("base.default_view");
    assert_eq!(
        text,
        format!("views:\n  - type: table\n    name: {view}\n    order: [file.name]\n")
    );
    assert!(scriba_features::bases::parse(&text).is_ok());
    assert_eq!(active(&shell, cx).as_deref(), Some(name.as_str()));
    assert_eq!(mode(&shell, cx), NoteMode::Source);
    let base = shell.read_with(cx, |shell, cx| {
        let base = shell.active_custom::<BaseView>();
        base.map(|b| b.read(cx).shows_text())
    });
    assert_eq!(base, Some(true));
    run_from_palette(cx, "cmd.base_new");
    settle(cx);
    let second = format!("{} 2.base", scriba_shell::i18n::t("note.untitled"));
    assert_eq!(active(&shell, cx).as_deref(), Some(second.as_str()));
}
