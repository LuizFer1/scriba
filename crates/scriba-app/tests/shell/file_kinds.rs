//! Um tipo de arquivo registrado por fora, sem nada de Bases.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyView, App, Context, IntoElement, Render, Styled as _, Window, div,
    prelude::InteractiveElement as _,
};
use scriba_app::plugins::{BASE, Registrar};
use scriba_app::views::export::html_to;
use scriba_app::workspace::file_kinds::{FileKind, FileView, file_kinds, register_file_kind};

use super::*;

struct Fake;

impl Render for Fake {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().debug_selector(|| "xyz-view".to_owned()).size_full()
    }
}

struct FakeView(Entity<Fake>);

impl FileView for FakeView {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn shows_text(&self, _: &App) -> bool {
        false
    }

    fn toggle_source(&self, _: &mut App) {}

    fn focus(&self, _: &mut Window, _: &mut App) {}
}

const XYZ: FileKind = FileKind {
    extension: "xyz",
    icon: IconName::Network,
    open: |_, _, _, cx| Box::new(FakeView(cx.new(|_| Fake))),
    embed: |content| format!("embutido: {content}"),
};

/// O vault aberto depois de registrar `.xyz`, como um plugin faria.
fn open_with_xyz<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Shell, &'a mut VisualTestContext) {
    cx.update(|cx| register_file_kind(&mut Registrar::new(BASE, cx), XYZ));
    open(cx, Settings::default(), dir.path())
}

#[gpui_kit::test]
fn a_registered_kind_has_its_icon_and_opens_its_own_view(cx: &mut TestAppContext) {
    let dir = vault(&[("a.XYZ", "conteúdo"), ("outro.abc", "")]);
    let (shell, cx) = open_with_xyz(cx, &dir);
    let tree = shell.read_with(cx, |shell, cx| shell.vault().read(cx).notes());
    assert_eq!(tree, [vault_path("a.XYZ")]);
    let icon = cx.update(|_, cx| file_kinds(cx).icon(&vault_path("a.XYZ")));
    assert!(icon == IconName::Network);

    open_note(&shell, cx, "a.XYZ");
    assert_eq!(tabs(&shell, cx), ["a.XYZ"]);
    assert!(cx.debug_bounds("xyz-view").is_some());
    shell.read_with(cx, |shell, cx| {
        assert!(shell.active_custom::<Fake>().is_some());
        assert_eq!(shell.mode(cx), NoteMode::Source);
        assert!(shell.active_editor(cx).is_none());
    });
    on_shell(&shell, cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Live, window, cx)
    });
    shell.read_with(cx, |shell, cx| assert_eq!(shell.mode(cx), NoteMode::Source));
}

#[gpui_kit::test]
fn renaming_keeps_the_registered_extension(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz", "conteúdo")]);
    let (shell, cx) = open_with_xyz(cx, &dir);
    open_note(&shell, cx, "a.xyz");
    rename(&shell, cx, "a.xyz", "b", false);
    assert_eq!(tabs(&shell, cx), ["b.xyz"]);
    assert_eq!(content(&dir, "b.xyz"), "conteúdo");
}

#[gpui_kit::test]
fn an_embed_shows_what_the_kind_says(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz", "conteúdo"), ("nota.md", "![[a.xyz]]\n")]);
    let (shell, cx) = open_with_xyz(cx, &dir);
    open_note(&shell, cx, "nota.md");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let note = vault_path("nota.md");
    let result = shell.read_with(cx, |shell, cx| html_to(shell, &note, &dest, cx));
    assert!(result.is_ok());
    let html = std::fs::read_to_string(&dest).unwrap();
    assert!(html.contains("embutido: conteúdo"), "{html}");
}
