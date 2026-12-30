//! Plugins que entram e saem com a janela aberta.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::{
    AppContext as _, Context, Global, IntoElement, ParentElement as _, Render, Window, div,
};
use scriba_shell::commands::shell::{Commands, run};
use scriba_shell::guests::{Guest, GuestCommand, GuestView, Words, join, leave};
use scriba_shell::i18n::t;
use scriba_shell::plugins::{is_on, title, turn_off, turn_on};
use scriba_shell::workspace::panels::{PanelContext, view};

use super::*;

const ID: &str = "community.probe";
const VIEW: &str = "community.probe.panel";

#[derive(Default)]
struct Ran(u32);

impl Global for Ran {}

/// Guarda com que id foi construída: um construtor só serve a todas.
struct Panel(&'static str, &'static str);

impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(self.1)
    }
}

fn words(text: &str) -> Words {
    Words {
        pt_br: text.to_owned(),
        en: format!("{text} (en)"),
    }
}

fn guest(keys: Option<&str>, build: BuildPanel) -> Guest {
    Guest {
        id: ID.to_owned(),
        title: words("Prova"),
        commands: vec![GuestCommand {
            id: "count".to_owned(),
            title: words("Contar"),
            keys: keys.map(str::to_owned),
            run: Rc::new(|_, _, cx| cx.default_global::<Ran>().0 += 1),
        }],
        views: vec![GuestView {
            id: "panel".to_owned(),
            title: words("Painel"),
            icon: IconName::File,
            placement: Placement::Main,
            build,
        }],
    }
}

type BuildPanel = fn(&PanelContext, &mut Window, &mut App) -> gpui_kit::AnyView;

fn first(context: &PanelContext, _: &mut Window, cx: &mut App) -> gpui_kit::AnyView {
    cx.new(|_| Panel(context.view, "um")).into()
}

fn second(context: &PanelContext, _: &mut Window, cx: &mut App) -> gpui_kit::AnyView {
    cx.new(|_| Panel(context.view, "dois")).into()
}

fn enter(cx: &mut VisualTestContext, guest: Guest) {
    cx.update(|_, cx| join(cx, guest));
    settle(cx);
}

fn switch(cx: &mut VisualTestContext, on: bool) {
    cx.update(|_, cx| {
        if on {
            turn_on(cx, ID);
        } else {
            turn_off(cx, ID);
        }
    });
    settle(cx);
}

fn ran(cx: &mut VisualTestContext) -> u32 {
    cx.update(|_, cx| cx.default_global::<Ran>().0)
}

fn shortcut(cx: &mut VisualTestContext, command: &str) -> Option<String> {
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        keymap.keys_for(command).map(str::to_owned)
    })
}

#[gpui_kit::test]
fn a_guest_is_off_until_the_person_turns_it_on(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, pt_br_settings(), dir.path());
    enter(cx, guest(Some("ctrl-alt-l"), first));
    assert!(!cx.update(|_, cx| is_on(cx, ID)));
    keys(cx, "ctrl-alt-l");
    assert_eq!(ran(cx), 0);

    switch(cx, true);
    keys(cx, "ctrl-alt-l");
    assert_eq!(ran(cx), 1);

    switch(cx, false);
    keys(cx, "ctrl-alt-l");
    assert_eq!(ran(cx), 1);
}

#[gpui_kit::test]
fn the_view_of_a_guest_knows_its_id_and_closes_when_it_leaves(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, pt_br_settings(), dir.path());
    open_note(&shell, cx, "a.md");
    let note = shell.read_with(cx, |shell, _| shell.active_tab_id());
    enter(cx, guest(None, first));
    switch(cx, true);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view(VIEW, window, cx)
    });
    let panel = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, cx| {
            let panel = shell.panel::<Panel>(VIEW)?;
            Some((panel.read(cx).0, panel.read(cx).1))
        })
    };
    assert_eq!(panel(cx), Some((VIEW, "um")));
    assert_eq!(t(VIEW), "Painel");

    cx.update(|_, cx| leave(cx, ID));
    settle(cx);
    assert_eq!(panel(cx), None);
    assert!(cx.update(|_, cx| view(cx, VIEW).is_none()));
    assert_eq!(shell.read_with(cx, |shell, _| shell.active_tab_id()), note);
    assert_eq!(t(VIEW), VIEW, "os textos saem junto");
}

#[gpui_kit::test]
fn joining_again_replaces_what_the_window_had_built(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, pt_br_settings(), dir.path());
    enter(cx, guest(None, first));
    switch(cx, true);
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view(VIEW, window, cx)
    });
    enter(cx, guest(None, second));
    // A escolha da pessoa continua, e a aba é da versão nova.
    assert!(cx.update(|_, cx| is_on(cx, ID)));
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view(VIEW, window, cx)
    });
    let shown = shell.read_with(cx, |shell, cx| {
        shell.panel::<Panel>(VIEW).map(|panel| panel.read(cx).1)
    });
    assert_eq!(shown, Some("dois"));
}

#[gpui_kit::test]
fn a_guest_does_not_take_a_shortcut_in_use(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, pt_br_settings(), dir.path());
    let before = shortcut(cx, "file.save");
    enter(cx, guest(before.as_deref(), first));
    switch(cx, true);
    assert!(before.is_some());
    assert_eq!(shortcut(cx, "file.save"), before);
    assert_eq!(shortcut(cx, "community.probe.count"), None);
}

#[gpui_kit::test]
fn the_texts_of_a_guest_never_replace_ours(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, pt_br_settings(), dir.path());
    enter(cx, guest(None, first));
    assert_eq!(title(ID), "Prova");
    assert_eq!(t("community.probe.count"), "Contar");
    // Um id escolhido para cair em cima de um texto da base.
    let ours = t("view.files");
    let mut thief = guest(None, first);
    thief.id = "view".to_owned();
    thief.commands[0].id = "files".to_owned();
    enter(cx, thief);
    assert_eq!(t("view.files"), ours);
}

#[gpui_kit::test]
fn each_view_of_a_guest_is_a_command_that_opens_it(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, pt_br_settings(), dir.path());
    enter(cx, guest(None, first));
    switch(cx, true);
    on_shell(&shell, cx, |shell, window, cx| run(shell, VIEW, window, cx));
    assert!(shell.read_with(cx, |shell, _| shell.panel::<Panel>(VIEW).is_some()));
}

#[gpui_kit::test]
fn a_right_view_of_a_guest_is_in_a_menu_and_not_among_the_tabs(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, pt_br_settings(), dir.path());
    let mut side = guest(None, first);
    side.views[0].placement = Placement::Right;
    enter(cx, side);
    switch(cx, true);
    on_shell(&shell, cx, |shell, _, cx| {
        if !shell.right_open() {
            shell.toggle_right_sidebar(cx);
        }
    });
    settle(cx);
    assert!(cx.debug_bounds("right-community.probe.panel").is_none());
    let menu = cx.debug_bounds("right-guests").unwrap();
    cx.simulate_click(menu.center(), Modifiers::default());
    settle(cx);
    keys(cx, "down");
    keys(cx, "enter");
    settle(cx);
    let right = shell.read_with(cx, |shell, _| shell.open_right_view());
    assert_eq!(right, Some(VIEW));
}
