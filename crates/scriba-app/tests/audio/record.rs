//! Gravar pelo app: o que o microfone de mentira ouve vira FLAC no vault e entra
//! na nota onde o cursor estava quando a gravação começou.

use std::path::PathBuf;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, Modifiers, TestAppContext, Window};
use scriba_app::app;
use scriba_app::plugins::turn_off;
use scriba_app::settings_page::SettingsView;
use scriba_app::workspace::note_view::NoteMode;
use scriba_plugin_audio::testing::{DEVICE_ID, Feed, OUTPUT_ID, Playing, computer, microphone};
use scriba_plugin_audio::{DEVICES_CHECK, InputError, duration, install_inputs};
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

use super::{Rig, rig as player_rig};

pub(super) const NOTE: &str = "# Nota\n\num\n\ndois\n";

pub(super) struct Recording<'a> {
    pub rig: Rig<'a>,
    /// Onde ficam os temporários.
    pub pending: TempDir,
    pub feed: Feed,
    pub playing: Playing,
}

/// A janela com `a.md` aberta e o cursor depois de `um`.
pub(super) fn rig<'a>(cx: &'a mut TestAppContext) -> Recording<'a> {
    rig_with(cx, NOTE)
}

fn rig_with<'a>(cx: &'a mut TestAppContext, note: &str) -> Recording<'a> {
    let mut rig = player_rig(cx, note);
    let pending = tempfile::tempdir().unwrap();
    let ((microphone, feed), (computer, playing)) = (microphone(), computer());
    let folder = pending.path().to_owned();
    rig.cx
        .update(|_, cx| install_inputs(microphone, computer, folder, cx));
    select(&mut rig, note.find("um").unwrap() + 2);
    Recording {
        rig,
        pending,
        feed,
        playing,
    }
}

fn select(rig: &mut Rig, at: usize) {
    let shell = rig.shell.clone();
    let editor = rig.cx.update(|_, cx| shell.read(cx).active_editor(cx));
    let editor = editor.expect("editor");
    editor.update(rig.cx, |editor, cx| editor.select(at..at, cx));
    settle(rig.cx);
}

pub(super) fn flacs(folder: &std::path::Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(flacs(&path));
        } else if path.extension().is_some_and(|e| e == "flac") {
            found.push(path);
        }
    }
    found
}

pub(super) fn notices(rig: &mut Rig) -> usize {
    let shown = |window: &mut Window, cx: &mut App| window.notifications(cx).len();
    rig.cx.update(shown)
}

impl Recording<'_> {
    fn command(&mut self, key: &str) {
        run_from_palette(self.rig.cx, key);
    }

    /// Começa a gravar e ouve um segundo e meio.
    pub(super) fn start(&mut self) {
        self.command("cmd.audio_record");
        self.rig.shows("status-recording");
        self.feed.play(0, 1.5);
        self.rig.shows("recording-time-00:01");
    }

    /// Espera a gravação entrar em alguma nota e devolve o embed dela.
    pub(super) fn saved(&mut self) -> String {
        self.rig.until("os temporários saírem", |rig| {
            rig.cx.debug_bounds("status-saving").is_none()
        });
        self.rig.until("a barra limpar", |rig| {
            rig.cx.debug_bounds("status-recording").is_none() && notices(rig) > 0
        });
        let left = std::fs::read_dir(self.pending.path()).unwrap().count();
        assert_eq!(left, 0, "temporários apagados");
        let found = flacs(self.rig.dir.path());
        assert_eq!(found.len(), 1, "{found:?}");
        let name = found[0].file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("Gravação "), "{name}");
        format!("![[{name}]]")
    }

    /// Espera o tocador do que acabou de ser gravado, parado no começo.
    fn draws_player(&mut self, embed: &str) {
        let name = embed.trim_start_matches("![[").trim_end_matches("]]");
        // Os seletores dos testes são fixos; o nome do arquivo tem a hora.
        self.rig.shows(format!("audio-stopped-{name}").leak());
    }

    fn stop(&mut self) -> String {
        self.rig.click("recording-stop");
        self.saved()
    }

    pub(super) fn on_disk(&self) -> String {
        content(&self.rig.dir, "a.md")
    }
}

/// Abre as configurações nas linhas que têm `query`.
fn settings_row(recording: &mut Recording, query: &str) {
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |workspace, window, cx| {
        scriba_app::commands::shell::run(workspace, "settings.open", window, cx)
    });
    let view = recording.rig.cx.update(|window, cx| {
        shell.update(cx, |workspace, cx| workspace.view("settings", window, cx))
    });
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    recording.rig.cx.update(|window, cx| {
        view.update(cx, |view, cx| view.set_query(query, window, cx));
    });
}

#[gpui_kit::test]
fn a_microphone_plugged_with_the_page_open_joins_the_list(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    settings_row(&mut recording, "microfone");
    recording.rig.shows("audio-microphone");
    recording.feed.plug("wasapi:new", "Microfone novo");
    recording.rig.cx.executor().advance_clock(DEVICES_CHECK);
    settle(recording.rig.cx);
    recording.rig.click("audio-microphone");
    for key in ["down", "down", "down", "enter"] {
        keys(recording.rig.cx, key);
    }
    let chosen = recording
        .rig
        .cx
        .update(|_, cx| app::settings(cx).audio.microphone.clone());
    assert_eq!(
        chosen.map(|chosen| chosen.id).as_deref(),
        Some("wasapi:new")
    );
}

#[gpui_kit::test]
fn the_microphone_picked_in_settings_is_the_one_recorded(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let shell = recording.rig.shell.clone();
    settings_row(&mut recording, "microfone");
    recording.rig.click("audio-microphone");
    // "Padrão do sistema" e, abaixo, o que a entrada lista.
    for key in ["down", "down", "enter"] {
        keys(recording.rig.cx, key);
    }
    let picked = |cx: &App| app::settings(cx).audio.microphone.clone();
    let chosen = recording.rig.cx.update(|_, cx| picked(cx));
    assert_eq!(chosen.map(|chosen| chosen.id).as_deref(), Some(DEVICE_ID));

    open_note(&shell, recording.rig.cx, "a.md");
    recording.start();
    assert_eq!(recording.feed.asked().as_deref(), Some(DEVICE_ID));
}

#[gpui_kit::test]
fn the_output_of_a_meeting_is_picked_in_settings(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    settings_row(&mut recording, "som do computador");
    recording.rig.click("audio-output");
    for key in ["down", "down", "enter"] {
        keys(recording.rig.cx, key);
    }
    let audio = |cx: &App| app::settings(cx).audio.clone();
    let chosen = recording.rig.cx.update(|_, cx| audio(cx));
    let output = chosen.output.map(|output| output.id);
    assert_eq!(output.as_deref(), Some(OUTPUT_ID));
    assert_eq!(chosen.microphone, None);
}

#[gpui_kit::test]
fn the_place_follows_edits_and_ctrl_z_keeps_the_file(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    // Antes e depois do ponto, enquanto grava.
    select(&mut recording.rig, NOTE.find("um").unwrap());
    type_text(recording.rig.cx, "antes ");
    select(&mut recording.rig, NOTE.len() + "antes ".len());
    type_text(recording.rig.cx, "depois");

    let embed = recording.stop();
    let text = format!("# Nota\n\nantes um\n\n{embed}\n\ndois\ndepois");
    assert_eq!(recording.on_disk(), text);
    let file = flacs(recording.rig.dir.path()).remove(0);
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 1.5).abs() < 0.01, "{length}");
    recording.draws_player(&embed);

    keys(recording.rig.cx, "ctrl-z");
    wait(recording.rig.cx, 2);
    assert_eq!(recording.on_disk(), "# Nota\n\nantes um\n\ndois\ndepois");
    assert!(file.is_file(), "o desfazer não apaga o arquivo");
}

#[gpui_kit::test]
fn who_did_not_move_goes_on_where_they_were_writing(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let embed = recording.stop();
    // Sem linha em branco em volta na nota, o embed ganha as dele.
    recording.draws_player(&embed);
    type_text(recording.rig.cx, " e meio");
    wait(recording.rig.cx, 2);
    let text = format!("# Nota\n\num e meio\n\n{embed}\n\ndois\n");
    assert_eq!(recording.on_disk(), text);
}

#[gpui_kit::test]
fn writing_on_the_same_line_leaves_the_embed_whole(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    type_text(recording.rig.cx, " e meio");
    let embed = recording.stop();
    recording.draws_player(&embed);
    type_text(recording.rig.cx, " mais");
    wait(recording.rig.cx, 2);
    let text = format!("# Nota\n\num e meio mais\n\n{embed}\n\ndois\n");
    assert_eq!(recording.on_disk(), text);
}

#[gpui_kit::test]
fn on_an_empty_line_the_cursor_goes_below_the_recording(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    select(&mut recording.rig, NOTE.len());
    recording.start();
    let embed = recording.stop();
    recording.draws_player(&embed);
    type_text(recording.rig.cx, "segue");
    wait(recording.rig.cx, 2);
    assert_eq!(recording.on_disk(), format!("{NOTE}\n{embed}\n\nsegue"));
    recording.draws_player(&embed);
}

#[gpui_kit::test]
fn pausing_leaves_the_sound_out(cx: &mut TestAppContext) {
    let mut recording = rig_with(cx, "um\n\n![[a.wav]]\n\nfim\n");
    // Tocar antes: gravar pausa o que toca.
    recording.rig.let_play(4);
    recording.rig.start();
    recording.rig.shows("audio-time-0:04 / 0:20");
    recording.start();
    recording.rig.shows("audio-paused-a.wav");

    recording.rig.click("recording-pause");
    recording.rig.shows("status-recording-paused");
    recording.feed.play(0, 3.);
    recording.command("cmd.audio_pause");
    recording.rig.shows("status-recording");
    recording.feed.play(0, 1.);
    recording.rig.shows("recording-time-00:02");

    recording.stop();
    let file = flacs(recording.rig.dir.path()).remove(0);
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 2.5).abs() < 0.02, "{length}");
}

#[gpui_kit::test]
fn another_note_in_the_tab_sends_it_to_the_end(cx: &mut TestAppContext) {
    let note = "# Nota\n\num\n\nver [[b]]\n\nfim\n";
    let mut recording = rig_with(cx, note);
    recording.start();
    // O link troca a nota na mesma aba.
    let shell = recording.rig.shell.clone();
    click_text(&shell, recording.rig.cx, "b]]", Modifiers::default());
    assert_eq!(tabs(&shell, recording.rig.cx), ["b.md"]);
    let before = content(&recording.rig.dir, "b.md");

    let embed = recording.stop();
    assert_eq!(recording.on_disk(), format!("{note}\n{embed}\n\n"));
    assert_eq!(content(&recording.rig.dir, "b.md"), before);
    recording.rig.click("show-recording");
    assert_eq!(active(&shell, recording.rig.cx).as_deref(), Some("a.md"));
    recording.draws_player(&embed);
}

#[gpui_kit::test]
fn a_note_in_another_tab_keeps_the_place(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    testing::open_note(&recording.rig.shell, recording.rig.cx, "b.md");
    let embed = recording.stop();
    assert_eq!(
        recording.on_disk(),
        format!("# Nota\n\num\n\n{embed}\n\ndois\n")
    );
    assert_eq!(
        active(&recording.rig.shell, recording.rig.cx).as_deref(),
        Some("b.md")
    );
}

#[gpui_kit::test]
fn a_closed_note_gets_it_at_the_end(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    keys(recording.rig.cx, "ctrl-w");
    // Sem nota na tela, a barra continua e para a gravação.
    recording.rig.shows("status-recording");
    let embed = recording.stop();
    assert_eq!(recording.on_disk(), format!("{NOTE}\n{embed}\n\n"));
}

#[gpui_kit::test]
fn a_deleted_note_gives_way_to_a_new_one(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    std::fs::remove_file(recording.rig.file("a.md")).unwrap();
    refresh(&recording.rig.shell, recording.rig.cx);

    let embed = recording.stop();
    let name = embed.trim_start_matches("![[").trim_end_matches(".flac]]");
    assert_eq!(
        content(&recording.rig.dir, &format!("{name}.md")),
        format!("{embed}\n\n")
    );
    assert!(!recording.rig.file("a.md").exists());
}

#[gpui_kit::test]
fn a_note_deleted_without_notice_gives_way_too(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    std::fs::remove_file(recording.rig.file("a.md")).unwrap();

    let embed = recording.stop();
    let name = embed.trim_start_matches("![[").trim_end_matches(".flac]]");
    assert_eq!(
        content(&recording.rig.dir, &format!("{name}.md")),
        format!("{embed}\n\n")
    );
    assert!(!recording.rig.file("a.md").exists());
}

#[gpui_kit::test]
fn a_renamed_note_keeps_the_place(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    testing::rename(&recording.rig.shell, recording.rig.cx, "a.md", "z", false);

    let embed = recording.stop();
    let text = format!("# Nota\n\num\n\n{embed}\n\ndois\n");
    assert_eq!(content(&recording.rig.dir, "z.md"), text);
}

/// Só no Windows um arquivo somente leitura impede a troca atômica.
#[cfg(windows)]
fn lock(recording: &Recording, locked: bool) {
    let file = recording.rig.file("a.md");
    let mut permissions = std::fs::metadata(&file).unwrap().permissions();
    permissions.set_readonly(locked);
    std::fs::set_permissions(file, permissions).unwrap();
}

#[cfg(windows)]
#[gpui_kit::test]
fn a_save_that_fails_keeps_the_embed_in_the_editor(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    lock(&recording, true);

    let embed = recording.stop();
    let shell = recording.rig.shell.clone();
    let text = recording.rig.cx.update(|_, cx| {
        let editor = shell.read(cx).active_editor(cx).expect("editor");
        editor.read(cx).text().to_owned()
    });
    assert_eq!(text, format!("# Nota\n\num\n\n{embed}\n\ndois\n"));
    assert_eq!(recording.on_disk(), NOTE);
    lock(&recording, false);
}

#[cfg(windows)]
#[gpui_kit::test]
fn a_note_that_could_not_be_saved_is_left_alone(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    lock(&recording, true);
    type_text(recording.rig.cx, " e meio");
    wait(recording.rig.cx, 2);

    let embed = recording.stop();
    let name = embed.trim_start_matches("![[").trim_end_matches(".flac]]");
    assert_eq!(
        content(&recording.rig.dir, &format!("{name}.md")),
        format!("{embed}\n\n")
    );
    assert_eq!(recording.on_disk(), NOTE);
    lock(&recording, false);
}

#[gpui_kit::test]
fn a_recorder_that_dies_keeps_what_it_heard(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    recording.feed.crash();
    let embed = recording.saved();
    assert!(recording.on_disk().contains(&embed));
    let file = flacs(recording.rig.dir.path()).remove(0);
    let length = duration(&file).unwrap().as_secs_f32();
    assert!((length - 1.5).abs() < 0.02, "{length}");
}

#[gpui_kit::test]
fn two_stops_save_once(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    let shell = recording.rig.shell.clone();
    let editor = recording
        .rig
        .cx
        .update(|_, cx| shell.read(cx).active_editor(cx));
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        // O segundo comando chega com a primeira ainda sendo salva.
        for _ in 0..2 {
            scriba_shell::commands::shell::run(shell, "audio.record", window, cx);
        }
    });
    let embed = recording.saved();
    let text = editor
        .expect("editor")
        .read_with(recording.rig.cx, |editor, _| editor.text().to_owned());
    assert_eq!(text.matches(&embed).count(), 1, "{text}");
    assert!(recording.rig.cx.debug_bounds("status-recording").is_none());
}

#[gpui_kit::test]
fn a_microphone_that_goes_away_keeps_what_it_heard(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    recording.feed.fail(InputError::Lost);
    let embed = recording.saved();
    assert!(recording.on_disk().contains(&embed));
    // Um aviso só: parou, e o que se ouviu está na nota.
    assert_eq!(notices(&mut recording.rig), 1);
    assert!(recording.rig.cx.debug_bounds("show-recording").is_some());
}

#[gpui_kit::test]
fn turning_the_plugin_off_saves_the_recording(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.start();
    recording.rig.cx.update(|_, cx| turn_off(cx, "audio"));
    settle(recording.rig.cx);
    let embed = recording.saved();
    assert!(recording.on_disk().contains(&embed));
}

#[gpui_kit::test]
fn recording_needs_a_note_being_edited(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    let shell = recording.rig.shell.clone();
    on_shell(&shell, recording.rig.cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx);
    });
    recording.command("cmd.audio_record");
    assert_eq!(notices(&mut recording.rig), 1);
    assert!(recording.rig.cx.debug_bounds("status-recording").is_none());
    assert_eq!(
        std::fs::read_dir(recording.pending.path()).unwrap().count(),
        0
    );
}

#[gpui_kit::test]
fn a_recording_with_no_sound_leaves_nothing(cx: &mut TestAppContext) {
    let mut recording = rig(cx);
    recording.command("cmd.audio_record");
    recording.rig.click("recording-stop");
    let folder = recording.pending.path().to_owned();
    recording.rig.until("os temporários saírem", |_| {
        std::fs::read_dir(&folder).unwrap().count() == 0
    });
    assert!(flacs(recording.rig.dir.path()).is_empty());
    assert_eq!(recording.on_disk(), NOTE);
}

#[gpui_kit::test]
fn recording_inside_a_list_keeps_the_list_whole(cx: &mut TestAppContext) {
    let note = "# Nota\n\n- um e meio\n\t- dois\n- fim\n";
    let mut recording = rig_with(cx, note);
    recording.start();
    let embed = recording.stop();
    assert_eq!(recording.on_disk(), format!("{note}\n{embed}\n"));
    // Quem estava no meio do item continua nele.
    type_text(recording.rig.cx, "a");
    wait(recording.rig.cx, 2);
    assert!(
        recording
            .on_disk()
            .starts_with("# Nota\n\n- uma e meio\n\t- dois\n")
    );
}
