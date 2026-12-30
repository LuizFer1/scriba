//! O que não deixa uma gravação se perder: fechar, sair e trocar de vault salvam
//! antes, o que sobrou de uma queda é oferecido de volta, e cada problema com o
//! microfone é dito.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use gpui_kit::{TestAppContext, VisualTestContext};
use scriba_app::plugins::is_on;
use scriba_app::workspace::panels::VaultMode;
use scriba_plugin_audio::pending::{self, Target};
use scriba_plugin_audio::testing::{broken_input, computer};
use scriba_plugin_audio::{InputError, install_inputs};
use scriba_shell::testing::{self, *};
use scriba_shell::views::host;
use scriba_shell::workspace::switch_plugin;

use super::record::{NOTE, Recording, flacs, notices, rig};
use super::wav;

/// Avança o relógio do teste no ritmo do de verdade até `done`, sem depender da
/// janela, que pode já ter fechado.
fn until(cx: &mut TestAppContext, what: &str, mut done: impl FnMut(&mut TestAppContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        cx.executor().advance_clock(Duration::from_millis(10));
        cx.run_until_parked();
        if done(cx) {
            return;
        }
        assert!(Instant::now() < deadline, "não aconteceu: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn closed(cx: &mut TestAppContext) -> bool {
    cx.update(|cx| cx.windows().is_empty())
}

fn temporaries(recording: &Recording) -> usize {
    std::fs::read_dir(recording.pending.path()).unwrap().count()
}

/// A nota com a gravação onde o cursor estava.
fn saved_at_the_cursor(recording: &Recording) {
    let found = flacs(recording.rig.dir.path());
    assert_eq!(found.len(), 1, "{found:?}");
    let name = found[0].file_name().unwrap().to_string_lossy();
    let text = format!("# Nota\n\num\n\n![[{name}]]\n\ndois\n");
    assert_eq!(recording.on_disk(), text);
    assert_eq!(temporaries(recording), 0, "temporários apagados");
}

#[gpui_kit::test]
fn closing_the_window_saves_first_without_asking(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let mut app = recording.rig.cx.cx.clone();

    assert!(!recording.rig.cx.simulate_close(), "não fecha já");
    assert!(!has_dialog(recording.rig.cx));
    until(&mut app, "a janela fechar", closed);
    saved_at_the_cursor(&recording);
}

#[gpui_kit::test]
fn quitting_from_the_tray_saves_first(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let mut app = recording.rig.cx.cx.clone();

    recording.rig.cx.update(|_, cx| cx.defer(host::quit));
    until(&mut app, "a janela fechar", closed);
    saved_at_the_cursor(&recording);
}

#[gpui_kit::test]
fn the_quit_command_saves_first(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        shell.quit(window, cx);
    });
    assert!(!has_dialog(recording.rig.cx));
    recording.saved();
    saved_at_the_cursor(&recording);
}

fn switch_to(recording: &mut Recording, root: PathBuf) {
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        shell.switch_vault(root, VaultMode::Normal, None, window, cx);
    });
}

fn open_root(recording: &mut Recording) -> PathBuf {
    let shell = recording.rig.shell.clone();
    let cx: &mut VisualTestContext = recording.rig.cx;
    cx.update(|_, cx| shell.read(cx).fs(cx).expect("vault").root().to_owned())
}

#[gpui_kit::test]
fn switching_vaults_saves_into_the_old_one_first(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let other = vault(&[("a.md", "outra\n")]);
    switch_to(&mut recording, other.path().to_owned());
    assert!(!has_dialog(recording.rig.cx));
    recording.saved();
    saved_at_the_cursor(&recording);
    recording.rig.until("o outro vault abrir", |rig| {
        let shell = rig.shell.clone();
        rig.cx.update(|_, cx| {
            let fs = shell.read(cx).fs(cx);
            fs.is_some_and(|fs| fs.root().file_name() == other.path().file_name())
        })
    });
    assert_eq!(content(&other, "a.md"), "outra\n");
    assert!(flacs(other.path()).is_empty());
}

#[gpui_kit::test]
fn a_driver_that_hangs_holds_the_window_for_ten_seconds(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    recording.feed.stall();
    let mut app = recording.rig.cx.cx.clone();

    assert!(!recording.rig.cx.simulate_close());
    app.executor().advance_clock(Duration::from_secs(9));
    app.run_until_parked();
    assert!(!closed(&mut app));
    app.executor().advance_clock(Duration::from_secs(2));
    app.run_until_parked();
    assert!(closed(&mut app));
    // O som fica para recuperar na próxima abertura.
    assert_eq!(pending::list(recording.pending.path()).len(), 1);
}

#[gpui_kit::test]
fn a_recording_that_ends_late_still_reaches_its_vault(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    recording.feed.stall();
    let other = vault(&[("a.md", "outra\n")]);
    switch_to(&mut recording, other.path().to_owned());
    wait(recording.rig.cx, 11);
    testing::open_note(&recording.rig.shell, recording.rig.cx, "a.md");

    // O driver volta, já com o outro vault aberto.
    drop(recording.feed);
    let pending = recording.pending.path().to_owned();
    recording.rig.until("os temporários saírem", |_| {
        std::fs::read_dir(&pending).unwrap().count() == 0
    });
    let found = flacs(recording.rig.dir.path());
    let name = found[0].file_name().unwrap().to_string_lossy();
    // Sem o índice daquele vault, o link sai com o caminho.
    let text = content(&recording.rig.dir, "a.md");
    assert_eq!(text, format!("{NOTE}\n![[./{name}]]\n\n"));
    assert_eq!(content(&other, "a.md"), "outra\n");
    assert!(flacs(other.path()).is_empty());
    // De volta ao vault de antes, o link toca.
    let player = format!("audio-stopped-./{name}");
    let root = recording.rig.dir.path().to_owned();
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        shell.switch_vault(root, VaultMode::Normal, None, window, cx);
    });
    testing::open_note(&shell, recording.rig.cx, "a.md");
    recording.rig.shows(player.leak());
}

/// Deixa uma gravação de 2 s, como a de um Scriba que caiu, e reabre o vault.
fn crashed(recording: &mut Recording, vault_of_it: Option<PathBuf>) -> PathBuf {
    crashed_with(recording, vault_of_it, &wav(2))
}

pub(super) fn crashed_with(
    recording: &mut Recording,
    vault_of_it: Option<PathBuf>,
    sound: &[u8],
) -> PathBuf {
    let root = open_root(recording);
    let target = Target {
        vault: vault_of_it.unwrap_or_else(|| root.clone()),
        note: "a.md".to_owned(),
        position: 0,
    };
    let folder = recording.pending.path();
    let (path, mut file) = pending::create(folder, target, SystemTime::now()).unwrap();
    std::io::Write::write_all(&mut file, sound).unwrap();
    drop(file);
    reopen(recording);
    path
}

fn reopen(recording: &mut Recording) {
    let root = open_root(recording);
    let other = vault(&[("o.md", "o\n")]);
    switch_to(recording, other.path().to_owned());
    switch_to(recording, root);
}

#[gpui_kit::test]
fn a_recording_left_behind_is_recovered_at_the_end_of_its_note(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    crashed(&mut recording, None);
    recording.rig.shows("recording-ask");
    recording.rig.click("recording-recover");
    let embed = recording.saved();
    assert_eq!(recording.on_disk(), format!("{NOTE}\n{embed}\n\n"));
    assert!(!has_dialog(recording.rig.cx));
}

#[gpui_kit::test]
#[ignore = "manda arquivos para a lixeira do sistema"]
fn a_recording_left_behind_can_be_thrown_away(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let left = crashed(&mut recording, None);
    recording.rig.click("recording-discard");
    assert!(!left.exists());
    assert_eq!(temporaries(&recording), 0);
    assert!(flacs(recording.rig.dir.path()).is_empty());
    assert_eq!(recording.on_disk(), NOTE);
}

#[gpui_kit::test]
fn without_an_answer_the_question_comes_back(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let left = crashed(&mut recording, None);
    recording.rig.shows("recording-ask");
    keys(recording.rig.cx, "escape");
    assert!(!has_dialog(recording.rig.cx));
    assert!(left.exists());

    reopen(&mut recording);
    recording.rig.shows("recording-ask");
}

#[gpui_kit::test]
fn another_vault_is_not_asked_about_it(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let elsewhere = recording.pending.path().join("outro");
    crashed(&mut recording, Some(elsewhere));
    assert!(!has_dialog(recording.rig.cx));
}

#[gpui_kit::test]
fn switching_vaults_with_the_question_open_asks_only_once(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    crashed(&mut recording, None);
    recording.rig.shows("recording-ask");
    let root = open_root(&mut recording);
    let other = vault(&[("o.md", "o\n")]);
    switch_to(&mut recording, other.path().to_owned());
    assert!(!has_dialog(recording.rig.cx));
    switch_to(&mut recording, root);
    recording.rig.click("recording-recover");
    recording.saved();
    assert!(!has_dialog(recording.rig.cx));
}

#[gpui_kit::test]
fn recovering_while_another_records_says_so_and_keeps_it(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let left = crashed(&mut recording, None);
    recording.rig.shows("recording-ask");
    let shell = recording.rig.shell.clone();
    open_note(&shell, recording.rig.cx, "a.md");
    on_shell(&shell, recording.rig.cx, |workspace, window, cx| {
        scriba_app::commands::shell::run(workspace, "audio.record", window, cx)
    });
    recording.rig.shows("status-recording");
    recording.rig.click("recording-recover");
    assert_eq!(notices(&mut recording.rig), 1);
    assert!(left.exists());
}

#[gpui_kit::test]
fn a_note_opened_on_its_own_is_asked_about_too(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    crashed(&mut recording, None);
    keys(recording.rig.cx, "escape");
    let root = recording.rig.dir.path().to_owned();
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        shell.switch_vault(root, VaultMode::Standalone, None, window, cx);
    });
    recording.rig.shows("recording-ask");
}

/// Recupera depois de trocar o `.json`: o áudio ganha uma nota só dele.
fn recovered_on_its_own(cx: &mut TestAppContext, damage: impl Fn(&str) -> String) {
    let mut recording = rig(cx);
    let json = crashed(&mut recording, None).with_extension("json");
    keys(recording.rig.cx, "escape");
    let meta = std::fs::read_to_string(&json).unwrap();
    std::fs::write(&json, damage(&meta)).unwrap();
    reopen(&mut recording);
    recording.rig.click("recording-recover");
    let embed = recording.saved();
    let name = embed.trim_start_matches("![[").trim_end_matches(".flac]]");
    assert_eq!(
        content(&recording.rig.dir, &format!("{name}.md")),
        format!("{embed}\n\n")
    );
    assert_eq!(recording.on_disk(), NOTE);
}

#[gpui_kit::test]
fn an_unreadable_target_still_recovers_the_sound(cx: &mut TestAppContext) {
    recovered_on_its_own(cx, |_| "?".to_owned());
}

#[gpui_kit::test]
fn a_target_outside_the_vault_still_recovers_the_sound(cx: &mut TestAppContext) {
    recovered_on_its_own(cx, |meta| {
        let changed = meta.replace("\"note\":\"", "\"note\":\"../");
        assert_ne!(changed, meta);
        changed
    });
}

/// Pede para gravar num microfone que não abre.
fn refused(recording: &mut Recording, error: InputError) {
    let folder = recording.pending.path().to_owned();
    let (microphone, computer) = (broken_input(error), computer().0);
    recording
        .rig
        .cx
        .update(|_, cx| install_inputs(microphone, computer, folder, cx));
    run_from_palette(recording.rig.cx, "cmd.audio_record");
    recording.rig.until("o aviso", |rig| notices(rig) > 0);
    assert_eq!(notices(&mut recording.rig), 1);
    assert_eq!(temporaries(recording), 0);
    assert_eq!(recording.on_disk(), NOTE);
}

#[gpui_kit::test]
fn no_microphone_is_told(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    refused(&mut recording, InputError::NoDevice);
}

#[gpui_kit::test]
fn a_refused_microphone_leads_to_the_settings(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    refused(&mut recording, InputError::Denied);
    if cfg!(windows) {
        recording.rig.click("open-microphone-settings");
        assert_eq!(
            recording.rig.cx.cx.opened_url().as_deref(),
            Some("ms-settings:privacy-microphone")
        );
    } else {
        let button = recording.rig.cx.debug_bounds("open-microphone-settings");
        assert!(button.is_none());
    }
}

fn switch_off(recording: &mut Recording) {
    recording
        .rig
        .cx
        .update(|window, cx| switch_plugin("audio", false, window, cx));
    settle(recording.rig.cx);
}

fn plugin_on(recording: &mut Recording) -> bool {
    recording.rig.cx.update(|_, cx| is_on(cx, "audio"))
}

#[gpui_kit::test]
fn turning_the_plugin_off_while_recording_asks(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    switch_off(&mut recording);
    recording.rig.click("plugin-ask-cancel");
    assert!(plugin_on(&mut recording));
    recording.rig.shows("status-recording");

    switch_off(&mut recording);
    recording.rig.click("plugin-ask-ok");
    assert!(!plugin_on(&mut recording));
    recording.saved();
    saved_at_the_cursor(&recording);
}

#[gpui_kit::test]
fn turning_the_plugin_off_without_recording_does_not_ask(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    switch_off(&mut recording);
    assert!(!has_dialog(recording.rig.cx));
    assert!(!plugin_on(&mut recording));
}
