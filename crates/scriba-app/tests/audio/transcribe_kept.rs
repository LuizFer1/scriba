//! O texto de uma transcrição não se perde nem entra na nota errada: a nota que
//! mudou de nome, sumiu ou virou outra, e o que para no meio.

use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui_kit::TestAppContext;
use scriba_plugin_audio::testing::Dictated;
use scriba_plugin_audio::transcribe::{Event, Failure, Stage, State, choose};
use scriba_shell::testing::*;
use scriba_shell::workspace::fs::FsError;
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Place, insert_below_on_disk};

use super::transcribe::{Desk, NOTE, bare_with, desk, dictate, tell};

const TEXT: &str = "Primeira frase.\n\nSegunda.";

/// Fecha a nota em foco.
fn close(desk: &mut Desk) {
    keys(desk.rig.cx, "ctrl-w");
    settle(desk.rig.cx);
}

/// Ouve só a metade dos 20 s.
fn half(typing: &Dictated) {
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
}

fn clipboard(desk: &mut Desk) -> Option<String> {
    let item = desk.rig.cx.update(|_, cx| cx.read_from_clipboard());
    item.and_then(|item| item.text())
}

/// A fase de `file` e o que já saiu.
fn left(desk: &mut Desk, file: &str) -> Option<(Stage, String)> {
    settle(desk.rig.cx);
    desk.ticket(file).map(|(stage, text, _)| (stage, text))
}

#[gpui_kit::test]
fn the_text_goes_to_the_closed_note_that_was_renamed(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    close(&mut desk);
    let shell = desk.rig.shell.clone();
    rename(&shell, desk.rig.cx, "a.md", "z", false);
    // Outra nota com o nome antigo não recebe nada.
    std::fs::write(desk.rig.dir.path().join("a.md"), NOTE).unwrap();
    dictate(&typing);
    assert_eq!(desk.told(), ["a.wav em z.md"]);
    assert_eq!(desk.on_disk("a.md"), NOTE);
    assert!(desk.on_disk("z.md").contains(TEXT));
}

#[gpui_kit::test]
fn an_audio_that_was_renamed_is_still_heard(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    desk.ask("c.wav");
    let first = desk.started(1);
    let shell = desk.rig.shell.clone();
    for (file, name) in [("a.wav", "x.wav"), ("c.wav", "y.wav")] {
        rename(&shell, desk.rig.cx, file, name, false);
    }
    // O tocador do nome novo mostra o mesmo pedido.
    assert_eq!(desk.ticket("x.wav").unwrap().0, Stage::Loading);
    dictate(&first);
    let second = desk.started(2);
    assert_eq!(second.job.audio, desk.audio("y.wav"));
    dictate(&second);
    assert_eq!(desk.told(), ["x.wav em a.md", "y.wav em a.md"]);
    let text = format!("![[x.wav]]\n\n{TEXT}\n\n![[y.wav]]\n\n{TEXT}\n");
    assert!(desk.on_disk("a.md").contains(&text));
}

/// O áudio é ouvido com `a.md` fechada, já trocada pelo texto `other`.
fn refused(cx: &mut TestAppContext, other: Option<&str>) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    close(&mut desk);
    let note = desk.rig.dir.path().join("a.md");
    std::fs::remove_file(&note).unwrap();
    if let Some(text) = other {
        std::fs::write(&note, text).unwrap();
    }
    dictate(&typing);
    assert_eq!(desk.told(), [format!("a.wav recusado: {TEXT}")]);
    assert_eq!(std::fs::read_to_string(&note).ok().as_deref(), other);
    let waiting = Some((Stage::Refused, TEXT.to_owned()));
    assert_eq!(left(&mut desk, "a.wav"), waiting);
    // Ouvir outra vez daria o mesmo texto.
    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    assert_eq!(left(&mut desk, "a.wav"), waiting);

    desk.change(|queue, audio, cx| queue.copy(audio, cx));
    assert_eq!(clipboard(&mut desk).as_deref(), Some(TEXT));
    assert_eq!(left(&mut desk, "a.wav"), None);
}

#[gpui_kit::test]
fn the_text_of_a_note_that_is_gone_waits_to_be_copied(cx: &mut TestAppContext) {
    refused(cx, None);
}

#[gpui_kit::test]
fn another_note_in_the_same_place_does_not_receive_the_text(cx: &mut TestAppContext) {
    refused(cx, Some("# Outra\n\nsem áudio\n"));
}

/// Apaga `text` da nota em foco, como quem o seleciona e recorta.
fn cut(desk: &mut Desk, text: &str) {
    let shell = desk.rig.shell.clone();
    on_shell(&shell, desk.rig.cx, |shell, _, cx| {
        let at = shell.active_text().unwrap().find(text).unwrap();
        let tab = shell.tab(shell.active_tab_id().unwrap()).unwrap();
        let editor = tab.note().unwrap().view.read(cx).editor().clone();
        editor.update(cx, |editor, cx| editor.select(at..at + text.len(), cx));
    });
    keys(desk.rig.cx, "backspace");
}

#[gpui_kit::test]
fn an_audio_taken_out_of_the_open_note_does_not_leave_its_text_there(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    cut(&mut desk, "![[a.wav]]\n\n");
    assert_eq!(desk.text(), NOTE.replace("![[a.wav]]\n\n", ""));
    dictate(&typing);
    assert_eq!(desk.told(), [format!("a.wav recusado: {TEXT}")]);
    assert_eq!(desk.text(), NOTE.replace("![[a.wav]]\n\n", ""));
}

#[gpui_kit::test]
fn the_text_goes_below_an_audio_that_left_and_came_back(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    cut(&mut desk, "![[a.wav]]");
    keys(desk.rig.cx, "ctrl-z");
    assert_eq!(desk.text(), NOTE);
    dictate(&typing);
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    let text = NOTE.replace("![[a.wav]]", &format!("![[a.wav]]\n\n{TEXT}"));
    assert_eq!(desk.text(), text);
}

#[test]
fn of_two_audios_with_one_name_the_folder_decides() {
    let two = "![[1/voz.wav]]\n\n![](../2/Voz.wav)\n\n![[outra voz.wav]]\n";
    let dir = vault(&[("a.md", two)]);
    let note = vault_path("a.md");
    let place = Place {
        vault: dir.path(),
        mode: VaultMode::Normal,
        note: &note,
        anchor: None,
    };
    let elsewhere = insert_below_on_disk(&place, &vault_path("3/voz.wav"), "x");
    assert!(matches!(elsewhere, Err(FsError::NotFound)));
    assert_eq!(content(&dir, "a.md"), two);
    insert_below_on_disk(&place, &vault_path("2/voz.wav"), "x").unwrap();
    let written = two.replace("Voz.wav)\n", "Voz.wav)\n\nx\n");
    assert_eq!(content(&dir, "a.md"), written);
}

#[gpui_kit::test]
fn a_new_attempt_keeps_the_text_until_it_goes_further(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    half(&typing);
    typing.say(Event::Failed(Failure::Lost));
    settle(desk.rig.cx);

    // Cancelada antes de ouvir algo, e parada antes de chegar aonde já esteve.
    let kept = "Primeira frase.".to_owned();
    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    desk.started(2);
    desk.change(|queue, audio, cx| {
        assert!(queue.has_text());
        queue.cancel(audio, cx);
    });
    let cancelled = Some((Stage::Stopped(None), kept.clone()));
    assert_eq!(left(&mut desk, "a.wav"), cancelled);
    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    let typing = desk.started(3);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira.", 5);
    typing.say(Event::Failed(Failure::Lost));
    let stopped = Some((Stage::Stopped(Some(Failure::Lost)), kept));
    assert_eq!(left(&mut desk, "a.wav"), stopped);
    assert_eq!(desk.ticket("a.wav").unwrap().2, 50);

    // Fechar no começo de outra ainda põe na nota o da primeira.
    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    desk.started(4);
    desk.change(|queue, _, cx| queue.keep_all(cx));
    let written = "![[a.wav]]\n\nPrimeira frase.\n\n![[c.wav]]";
    assert!(desk.on_disk("a.md").contains(written));
}

#[gpui_kit::test]
fn keeping_all_places_what_was_heard_of_each_one(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let first = desk.started(1);
    half(&first);
    first.say(Event::Failed(Failure::Lost));
    settle(desk.rig.cx);
    desk.ask("c.wav");
    let second = desk.started(2);
    second.say(Event::Loaded(Duration::from_secs(20)));
    second.hears("Outra.", 5);
    settle(desk.rig.cx);

    desk.change(|queue, _, cx| {
        assert!(queue.unsaved().is_some());
        queue.keep_all(cx);
        assert!(queue.unsaved().is_none());
    });
    let kept = "![[a.wav]]\n\nPrimeira frase.\n\n![[c.wav]]\n\nOutra.\n\nfim\n";
    assert!(desk.on_disk("a.md").ends_with(kept));
    assert!(!second.is_alive());
}

#[gpui_kit::test]
fn in_another_vault_the_text_still_goes_to_its_note(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    let other = vault(&[("a.md", NOTE)]);
    let (shell, root) = (desk.rig.shell.clone(), other.path().to_owned());
    on_shell(&shell, desk.rig.cx, |shell, window, cx| {
        shell.switch_vault(root, VaultMode::Normal, None, window, cx);
    });
    settle(desk.rig.cx);
    assert!(typing.is_alive());
    dictate(&typing);
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    assert!(desk.on_disk("a.md").contains(TEXT));
    assert_eq!(content(&other, "a.md"), NOTE);
}

#[gpui_kit::test]
fn without_the_file_of_the_model_the_request_waits_for_one(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    let light = &desk.models[0];
    let library = desk.library.clone();
    let file = desk.rig.cx.update(|_, cx| library.read(cx).file(light));
    std::fs::remove_file(file.unwrap()).unwrap();
    typing.say(Event::Failed(Failure::Model("x".into())));
    let waiting = Some((Stage::Waiting, String::new()));
    assert_eq!(left(&mut desk, "a.wav"), waiting);
    assert_eq!(desk.state(light), State::Missing { received: 0 });
    // Nada é baixado sem a pessoa pedir.
    assert_eq!(desk.told(), ["a.wav parou"]);
    desk.change(|queue, audio, cx| queue.fetch(audio, cx));
    dictate(&desk.started(2));
    assert_eq!(desk.told().last().unwrap(), "a.wav em a.md");
}

#[gpui_kit::test]
fn who_still_waits_keeps_the_download_going(cx: &mut TestAppContext) {
    let mut desk = bare_with(cx, NOTE, tell, |_| {});
    desk.has(0);
    desk.shelf.allowed.store(0, Ordering::SeqCst);
    let precise = &desk.models[1];
    desk.rig.cx.update(|_, cx| choose(precise, cx));
    desk.ask("a.wav");
    desk.ask("c.wav");
    desk.change(|queue, audio, cx| queue.cancel(audio, cx));
    let coming = State::Downloading { received: 0 };
    assert_eq!(desk.state(precise), coming);
    // Quem volta atrás antes de ele parar segue com o mesmo.
    let library = desk.library.clone();
    desk.rig.cx.update(|_, cx| {
        library.update(cx, |library, cx| {
            library.cancel(precise);
            assert!(library.download(precise, cx));
            assert!(!library.download(precise, cx));
        });
    });
    assert_eq!(desk.state(precise), coming);
    // O último a desistir é que para o download.
    let (queue, audio) = (desk.queue.clone(), desk.audio("c.wav"));
    desk.rig
        .cx
        .update(|_, cx| queue.update(cx, |queue, cx| queue.cancel(&audio, cx)));
    desk.becomes(precise, State::Missing { received: 0 });
}
