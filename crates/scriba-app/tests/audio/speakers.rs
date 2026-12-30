//! Os nomes de quem fala numa reunião transcrita: o botão "Quem falou" do
//! tocador, o diálogo que ouve e troca, e o comando que corrige uma fala só.

use gpui_kit::{TestAppContext, px, size};
use scriba_app::commands::shell::run;
use scriba_plugin_audio::tell;
use scriba_shell::testing::*;

use super::transcribe::{Desk, bare_with};
use super::transcribe_models::hidden;

const NOTE: &str = "# Nota

![[a.wav]]

**Eu** (0:01): Oi.

**Participante 1** (0:03): Uma fala mais longa do que a outra.

**Participante 2** (0:08): Combinado.

**Participante 1** (0:12): Tchau.

![[c.wav]]

fim
";

fn desk<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    let mut desk = bare_with(cx, NOTE, tell, |_| {});
    desk.has(0);
    desk
}

/// Escreve `name` no lugar do que está no campo `at`.
fn name(desk: &mut Desk, at: usize, name: &str) {
    desk.rig.click(format!("speakers-name-{at}").leak());
    keys(desk.rig.cx, "ctrl-a");
    match name.is_empty() {
        true => keys(desk.rig.cx, "backspace"),
        false => type_text(desk.rig.cx, name),
    }
}

/// Põe o cursor no começo de `words` e roda o comando.
fn change_at(desk: &mut Desk, words: &str) {
    let shell = desk.rig.shell.clone();
    on_shell(&shell, desk.rig.cx, |shell, window, cx| {
        let at = shell.active_text().unwrap().find(words).unwrap();
        let editor = shell.active_editor(cx).unwrap();
        editor.update(cx, |editor, cx| editor.select(at..at, cx));
        run(shell, "audio.change_speaker", window, cx);
    });
    settle(desk.rig.cx);
}

#[gpui_kit::test]
fn the_player_offers_the_names_only_with_speeches_below(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.shows("audio-speakers-a.wav");
    assert!(hidden(&mut desk, "audio-transcribe-a.wav"));
    desk.rig.shows("audio-transcribe-c.wav");
    assert!(hidden(&mut desk, "audio-speakers-c.wav"));
}

#[gpui_kit::test]
fn the_names_change_everywhere_in_one_edit(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-speakers-a.wav");
    desk.rig.shows("speakers-count-1-2 falas");
    desk.rig.shows("speakers-count-2-1 fala");
    // A primeira voz sem nome já está pronta para receber um.
    type_text(desk.rig.cx, "Ana *Maria*");
    name(&mut desk, 0, "Luiz");
    // Sem nome, fica como estava.
    name(&mut desk, 2, "");
    desk.rig.click("speakers-ok");
    desk.rig.leaves("speakers");
    let named = NOTE
        .replace("**Participante 1**", "**Ana Maria**")
        .replace("**Eu**", "**Luiz**");
    assert_eq!(desk.text(), named);
    assert_eq!(desk.on_disk("a.md"), named);
    keys(desk.rig.cx, "ctrl-z");
    assert_eq!(desk.text(), NOTE);
}

#[gpui_kit::test]
fn the_same_name_joins_two_voices(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.click("audio-speakers-a.wav");
    name(&mut desk, 1, "Ana");
    assert!(hidden(&mut desk, "speakers-same-2"));
    name(&mut desk, 2, " Ana ");
    desk.rig.shows("speakers-same-2");
    assert!(hidden(&mut desk, "speakers-same-1"));
    desk.rig.press("enter");
    desk.rig.leaves("speakers");
    assert_eq!(desk.text().matches("**Ana** (").count(), 3);

    desk.rig.click("audio-speakers-a.wav");
    desk.rig.shows("speakers-count-1-3 falas");
    desk.rig.click("speakers-cancel");
    desk.rig.leaves("speakers");
}

#[gpui_kit::test]
fn each_voice_plays_its_longest_speech_and_stops(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.let_play(4);
    desk.rig.click("audio-speakers-a.wav");
    desk.rig.click("speakers-play-1");
    desk.rig.shows("speakers-pause-1");
    desk.rig.shows("audio-time-0:07 / 0:20");
    // A fala seguinte começa em 0:08.
    desk.rig.let_play(6);
    desk.rig.shows("speakers-play-1");
    desk.rig.silent();

    // Outra voz toma o lugar, e fechar cala.
    desk.rig.let_play(2);
    desk.rig.click("speakers-play-2");
    desk.rig.shows("speakers-pause-2");
    desk.rig.shows("speakers-play-1");
    desk.rig.sounding();
    desk.rig.click("speakers-cancel");
    desk.rig.silent();
}

/// "Eu" e as oito vozes que o modelo separa.
#[gpui_kit::test]
fn every_voice_fits_in_the_dialog(cx: &mut TestAppContext) {
    let speech = |voice| format!("**Participante {voice}** (0:0{voice}): Oi.\n\n");
    let speeches: String = (1..=8).map(speech).collect();
    let note = format!("# Nota\n\n![[a.wav]]\n\n**Eu** (0:00): Oi.\n\n{speeches}");
    let mut desk = bare_with(cx, &note, tell, |_| {});
    desk.has(0);
    let bottom = |desk: &mut Desk, name| desk.rig.cx.debug_bounds(name).unwrap().bottom();
    desk.rig.cx.simulate_resize(size(px(1280.), px(1000.)));
    desk.rig.click("audio-speakers-a.wav");
    desk.rig.shows("speakers-ok");
    let save = desk.rig.cx.debug_bounds("speakers-ok").unwrap().top();
    assert!(bottom(&mut desk, "speakers-name-8") < save);
    // Numa janela baixa, a lista rola, e os botões continuam à vista.
    desk.rig.cx.simulate_resize(size(px(1280.), px(600.)));
    settle(desk.rig.cx);
    assert!(bottom(&mut desk, "speakers-ok") < px(600.));
}

#[gpui_kit::test]
fn the_command_changes_one_speech(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    change_at(&mut desk, "Tchau");
    desk.rig.shows("speaker-quote-0:12 · Tchau.");
    desk.rig.click("speaker-choice-2");
    desk.rig.click("speaker-ok");
    desk.rig.leaves("speaker");
    let changed = NOTE.replace("**Participante 1** (0:12)", "**Participante 2** (0:12)");
    assert_eq!(desk.text(), changed);
    // O cursor seguiu no mesmo lugar do texto.
    type_text(desk.rig.cx, "!");
    assert!(desk.text().contains("(0:12): !Tchau."));
}

#[gpui_kit::test]
fn another_person_gets_a_name(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    change_at(&mut desk, "Combinado");
    desk.rig.shows("speaker-other");
    // Da primeira linha à última; o diálogo ainda pode estar chegando.
    let height = |desk: &mut Desk| {
        let mut top = |row| desk.rig.cx.debug_bounds(row).unwrap().top();
        top("speaker-other") - top("speaker-choice-0")
    };
    let before = height(&mut desk);
    desk.rig.click("speaker-other");
    // O campo só cresce a linha dele: as de cima ficam no lugar.
    assert_eq!(height(&mut desk), before);
    // Sem o nome, não há o que trocar.
    desk.rig.click("speaker-ok");
    desk.rig.shows("speaker");
    type_text(desk.rig.cx, "Bia");
    desk.rig.press("enter");
    desk.rig.leaves("speaker");
    let changed = NOTE.replace("**Participante 2**", "**Bia**");
    assert_eq!(desk.text(), changed);
    // Comprido como o texto novo, o cursor continua antes da mesma palavra.
    type_text(desk.rig.cx, "!");
    assert!(desk.text().contains("(0:08): !Combinado."));
}

#[gpui_kit::test]
fn the_command_needs_a_speech(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    change_at(&mut desk, "fim");
    assert!(!has_dialog(desk.rig.cx));
    desk.rig.until("avisar", |rig| {
        use gpui_kit::component::WindowExt as _;
        rig.cx.update(|window, cx| window.notifications(cx).len()) == 1
    });
}
