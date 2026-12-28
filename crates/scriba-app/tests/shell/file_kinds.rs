//! Um tipo de arquivo registrado por fora, sem nada de Bases: com extensão
//! própria (`.xyz`) e com sufixo composto, que continua a ser nota (`.xyz.md`).

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyView, App, Context, IntoElement, ParentElement as _, Render, Styled as _, Window, div,
    prelude::InteractiveElement as _,
};
use scriba_app::plugins::{BASE, Registrar};
use scriba_app::workspace::file_kinds::{FileKind, FileView, file_kinds, register_file_kind};
use scriba_app::workspace::note_view::NoteView;

use super::disabled_file::click;
use super::export::export_to;
use super::plugins::{turn, with_plugin_off};
use super::query_blocks::{note_with, shown};
use super::*;

struct Fake {
    note: Entity<NoteView>,
    /// O que a vista ainda não escreveu na nota.
    pending: Option<String>,
    shows_text: bool,
}

impl Render for Fake {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        if self.shows_text {
            return div().size_full().child(self.note.clone());
        }
        div().debug_selector(|| "xyz-view".to_owned()).size_full()
    }
}

struct FakeView(Entity<Fake>);

impl FileView for FakeView {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.0.read(cx).shows_text
    }

    fn toggle_source(&self, cx: &mut App) {
        self.0
            .update(cx, |fake, _| fake.shows_text = !fake.shows_text);
    }

    fn flush(&self, cx: &mut App) {
        self.0.update(cx, |fake, cx| {
            if let Some(text) = fake.pending.take() {
                fake.note.update(cx, |note, cx| note.set_text(&text, cx));
            }
        });
    }

    fn focus(&self, _: &mut Window, _: &mut App) {}
}

const XYZ: FileKind = FileKind {
    suffix: "xyz",
    icon: IconName::Network,
    open: |note, _, _, cx| {
        let note = note.clone();
        Box::new(FakeView(cx.new(|_| Fake {
            note,
            pending: None,
            shows_text: false,
        })))
    },
    embed: |content| format!("embutido: {content}"),
    empty: "novo",
    named_when_off: false,
};

const XYZ_NOTE: FileKind = FileKind {
    suffix: "xyz.md",
    ..XYZ
};

/// O vault aberto com `.xyz.md` registrado como se fosse do plugin `bases`,
/// que se pode desligar.
fn open_with_xyz_note<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    dir: &TempDir,
) -> (Shell, &'a mut VisualTestContext) {
    cx.update(|cx| register_file_kind(&mut Registrar::new("bases", cx), XYZ_NOTE));
    open(cx, settings, dir.path())
}

/// Deixa na vista em foco um texto que ela ainda não escreveu.
fn leave_pending(shell: &Shell, cx: &mut VisualTestContext, text: &str) {
    let fake = shell.read_with(cx, |shell, _| shell.active_custom::<Fake>());
    let fake = fake.expect("vista própria");
    cx.update(|_, cx| fake.update(cx, |fake, _| fake.pending = Some(text.to_owned())));
}

fn active_title(shell: &Shell, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, cx| {
        let tab = shell.active_tab_id().and_then(|id| shell.tab(id));
        tab.expect("aba em foco").title(cx).to_string()
    })
}

fn active_text(shell: &Shell, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, _| shell.active_text().expect("nota").to_owned())
}

#[gpui_kit::test]
fn a_compound_suffix_opens_its_own_view_and_stays_a_note(cx: &mut TestAppContext) {
    let panel = note_with("tag:#x");
    let dir = vault(&[("a.xyz.md", "um #x\n"), ("painel.md", &panel)]);
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    let kinds = cx.update(|_, cx| file_kinds(cx));
    assert!(kinds.icon(&vault_path("a.XYZ.MD")) == IconName::Network);
    // Nas listas, só a nota perde o sufixo.
    let listed = ["p/a.xyz.md", "p/a.md", "p/a.xyz"].map(vault_path);
    let listed = listed.each_ref().map(|path| kinds.listed_name(path));
    assert_eq!(listed, ["a", "a", "a.xyz"]);

    open_note(&shell, cx, "a.xyz.md");
    assert!(cx.debug_bounds("xyz-view").is_some());
    assert_eq!(active_title(&shell, cx), "a");
    shell.read_with(cx, |shell, cx| assert_eq!(shell.mode(cx), NoteMode::Source));

    open_note(&shell, cx, "painel.md");
    let found = shown(&shell, cx, "tag:#x");
    assert_eq!(found, Some(vec!["a.xyz.md".to_owned()]));
}

#[gpui_kit::test]
fn a_compound_suffix_is_hidden_in_an_exported_query(cx: &mut TestAppContext) {
    let panel = note_with("tag:#x");
    let dir = vault(&[("plano.xyz.md", "um #x\n"), ("painel.md", &panel)]);
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    open_note(&shell, cx, "painel.md");
    let out = tempfile::tempdir().unwrap();
    let html = export_to(&shell, cx, "painel.md", &out.path().join("painel.html"));
    assert!(html.contains("plano"), "{html}");
    assert!(!html.contains("plano.xyz"), "{html}");
}

/// O nome aparece sem o sufixo, e o que a busca achou nele não tem o que
/// realçar.
#[gpui_kit::test]
fn searching_for_the_hidden_suffix_still_lists_the_note(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um xyz aqui\n"), ("b.md", "nada\n")]);
    let (_shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    keys(cx, "ctrl-shift-f");
    type_text(cx, "xyz");
    wait(cx, 1);
    assert!(cx.debug_bounds("hit-0").is_some());
}

#[gpui_kit::test]
fn a_compound_suffix_is_hidden_in_suggestions_and_kept_by_a_rename(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "desenho\n"), ("nota.md", "")]);
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    open_note(&shell, cx, "nota.md");
    type_text(cx, "[[a");
    let suggested = shell.read_with(cx, |shell, cx| {
        let editor = shell.active_editor(cx).expect("editor");
        editor.read(cx).completion_items()
    });
    assert_eq!(suggested.first().map(|label| label.as_ref()), Some("a"));
    keys(cx, "enter");
    assert_eq!(active_text(&shell, cx), "[[a.xyz]]");

    open_note(&shell, cx, "a.xyz.md");
    rename(&shell, cx, "a.xyz.md", "b", false);
    assert_eq!(content(&dir, "b.xyz.md"), "desenho\n");
    assert_eq!(content(&dir, "nota.md"), "[[b.xyz]]");
    assert_eq!(active_title(&shell, cx), "b");
}

#[gpui_kit::test]
fn the_longest_suffix_wins(cx: &mut TestAppContext) {
    let dir = vault(&[("c.b.xyz.md", "")]);
    let longer = FileKind {
        suffix: "b.xyz.md",
        icon: IconName::Table,
        ..XYZ
    };
    cx.update(|cx| register_file_kind(&mut Registrar::new(BASE, cx), longer));
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    let icon = cx.update(|_, cx| file_kinds(cx).icon(&vault_path("c.b.xyz.md")));
    assert!(icon == IconName::Table);
    open_note(&shell, cx, "c.b.xyz.md");
    assert_eq!(active_title(&shell, cx), "c");
}

#[gpui_kit::test]
fn a_compound_suffix_of_a_plugin_that_is_off_shows_the_notice(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, with_plugin_off("bases"), &dir);
    open_note(&shell, cx, "a.xyz.md");
    assert!(cx.debug_bounds("disabled-file").is_some());
    assert!(cx.debug_bounds("xyz-view").is_none());
}

/// O disco muda enquanto a vista tem texto: a cópia continua do tipo do arquivo.
fn check_conflict_copy(cx: &mut TestAppContext, suffix: &str) {
    let name = format!("a.{suffix}");
    let dir = vault(&[(&name, "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, manual_save(), &dir);
    open_note(&shell, cx, &name);
    leave_pending(&shell, cx, "dois\n");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.save_active(window, cx)
    });
    assert_eq!(content(&dir, &name), "dois\n");

    // O que só a vista tem também é texto local quando o disco muda.
    std::fs::write(dir.path().join(&name), "de fora\n").unwrap();
    leave_pending(&shell, cx, "meu\n");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.save_active(window, cx)
    });
    assert_eq!(content(&dir, &name), "de fora\n");
    let copy = std::fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .find(|other| *other != name && other.starts_with("a ("))
        .expect("cópia de conflito");
    assert!(copy.ends_with(&format!(").{suffix}")), "{copy}");
    assert_eq!(content(&dir, &copy), "meu\n");
}

#[gpui_kit::test]
fn saving_flushes_the_view_and_a_conflict_copy_keeps_the_suffix(cx: &mut TestAppContext) {
    check_conflict_copy(cx, "xyz.md");
}

#[gpui_kit::test]
fn the_conflict_copy_of_a_file_that_is_no_note_keeps_its_kind(cx: &mut TestAppContext) {
    cx.update(|cx| register_file_kind(&mut Registrar::new("bases", cx), XYZ));
    check_conflict_copy(cx, "xyz");
}

#[gpui_kit::test]
fn switching_to_text_flushes_the_view(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, manual_save(), &dir);
    open_note(&shell, cx, "a.xyz.md");
    leave_pending(&shell, cx, "dois\n");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.toggle_file_source(window, cx)
    });
    assert_eq!(active_text(&shell, cx), "dois\n");
    assert_eq!(content(&dir, "a.xyz.md"), "um\n");
}

#[gpui_kit::test]
fn closing_the_tab_flushes_the_view_before_asking(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, manual_save(), &dir);
    open_note(&shell, cx, "a.xyz.md");
    leave_pending(&shell, cx, "dois\n");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    click(cx, "save");
    assert_eq!(tabs(&shell, cx), Vec::<String>::new());
    assert_eq!(content(&dir, "a.xyz.md"), "dois\n");
}

#[gpui_kit::test]
fn turning_the_plugin_off_flushes_the_view(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    open_note(&shell, cx, "a.xyz.md");
    leave_pending(&shell, cx, "dois\n");
    turn(cx, "bases", false);
    assert!(cx.debug_bounds("disabled-file").is_some());
    assert_eq!(active_text(&shell, cx), "dois\n");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    assert_eq!(content(&dir, "a.xyz.md"), "dois\n");
}

#[gpui_kit::test]
fn quitting_flushes_the_view(cx: &mut TestAppContext) {
    let dir = vault(&[("a.xyz.md", "um\n")]);
    let (shell, cx) = open_with_xyz_note(cx, Settings::default(), &dir);
    open_note(&shell, cx, "a.xyz.md");
    leave_pending(&shell, cx, "dois\n");
    cx.quit();
    assert_eq!(content(&dir, "a.xyz.md"), "dois\n");
}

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
    let html = export_to(&shell, cx, "nota.md", &dest);
    assert!(html.contains("embutido: conteúdo"), "{html}");
}
