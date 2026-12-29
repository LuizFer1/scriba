//! O tocador dos áudios embutidos na nota, sobre um vault temporário e com uma
//! saída de som de mentira, que "toca" só o que o teste deixa. Gravar pelo app,
//! com um microfone de mentira, está em `audio/record.rs`, e uma reunião, em
//! `audio/meeting.rs`, com a falta do som do computador em `audio/outputs.rs` e a do microfone em
//! `audio/mute.rs`;
//! fechar, recuperar e os avisos, em `audio/leaving.rs`; transcrever, em
//! `audio/transcribe.rs`, com o texto que não se perde em
//! `audio/transcribe_kept.rs` e as telas em `audio/transcribe_models.rs` e
//! `audio/transcribe_player.rs`; de quem é cada fala, em `audio/speakers.rs`.

#[path = "audio/leaving.rs"]
mod leaving;
#[path = "audio/meeting.rs"]
mod meeting;
#[path = "audio/mute.rs"]
mod mute;
#[path = "audio/outputs.rs"]
mod outputs;
#[path = "audio/record.rs"]
mod record;
#[path = "audio/speakers.rs"]
mod speakers;
#[path = "audio/transcribe.rs"]
mod transcribe;
#[path = "audio/transcribe_kept.rs"]
mod transcribe_kept;
#[path = "audio/transcribe_meeting.rs"]
mod transcribe_meeting;
#[path = "audio/transcribe_models.rs"]
mod transcribe_models;
#[path = "audio/transcribe_player.rs"]
mod transcribe_player;
#[path = "audio/transcribe_voices.rs"]
mod transcribe_voices;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use gpui_kit::base::Root;
use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    App, AppContext as _, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext,
    Window, point, px, size,
};
use scriba_app::app;
use scriba_app::plugins::{turn_off, turn_on};
use scriba_app::settings::Settings;
use scriba_app::workspace::Workspace;
use scriba_app::workspace::note_view::NoteMode;
use scriba_plugin_audio::install;
use scriba_plugin_audio::testing::{Deck, FakeOutput};
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

/// Quadros por segundo dos WAV dos testes.
const RATE: u32 = 8_000;

/// `seconds` de silêncio em WAV, mono e 16 bits.
pub(crate) fn wav(seconds: u32) -> Vec<u8> {
    wav_of(seconds, 1)
}

/// Como [`wav`], com `channels` canais.
fn wav_of(seconds: u32, channels: u8) -> Vec<u8> {
    let frame = 2 * channels;
    let data = RATE * u32::from(frame) * seconds;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend([1, 0, channels, 0]);
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * u32::from(frame)).to_le_bytes());
    bytes.extend([frame, 0, 16, 0]);
    bytes.extend(b"data");
    bytes.extend(data.to_le_bytes());
    bytes.resize(bytes.len() + data as usize, 0);
    bytes
}

const NOTE: &str = "# Nota\n\n![[a.wav]]\n\n![[c.wav|Entrevista]]\n\nver [[b]]\n";

struct Rig<'a> {
    dir: TempDir,
    shell: Shell,
    cx: &'a mut VisualTestContext,
    deck: Arc<Deck>,
}

/// A janela com `a.md`, cujo texto é `note`, aberta; os WAV duram 20 s.
fn rig<'a>(cx: &'a mut TestAppContext, note: &str) -> Rig<'a> {
    let dir = vault(&[
        ("a.md", note),
        ("b.md", "# B\n\n![[c.wav]]\n\nfim\n"),
        ("sub/d.md", "# D\n\n![](d.wav)\n\nfim\n"),
    ]);
    for name in ["a.wav", "c.wav", "sub/d.wav"] {
        std::fs::write(dir.path().join(name), wav(20)).unwrap();
    }
    std::fs::write(dir.path().join("x.ogg"), "isto não é som").unwrap();
    let settings = Settings {
        plugins: [("audio".to_owned(), true)].into(),
        ..pt_br_settings()
    };
    let (shell, cx) = testing::open(cx, scriba_app::init, settings, dir.path());
    let deck: Arc<Deck> = Arc::default();
    cx.update(|_, cx| install(Arc::new(FakeOutput(deck.clone())), cx));
    open_note(&shell, cx, "a.md");
    Rig {
        dir,
        shell,
        cx,
        deck,
    }
}

impl Rig<'_> {
    /// Espera o que depende da thread do tocador, que anda no tempo de verdade.
    pub(crate) fn until(&mut self, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            self.cx.executor().advance_clock(Duration::from_millis(100));
            settle(self.cx);
            if done(self) {
                return;
            }
            assert!(Instant::now() < deadline, "não aconteceu: {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    pub(crate) fn shows(&mut self, selector: &'static str) {
        self.until(selector, |rig| rig.cx.debug_bounds(selector).is_some());
    }

    /// Um diálogo ou aviso que fecha ainda é desenhado por um instante.
    pub(crate) fn leaves(&mut self, selector: &'static str) {
        self.until(selector, |rig| rig.cx.debug_bounds(selector).is_none());
    }

    pub(crate) fn click(&mut self, selector: &'static str) {
        // Um aviso chega deslizando: espera ele parar.
        let mut last = None;
        self.until(selector, |rig| {
            let bounds = rig.cx.debug_bounds(selector);
            bounds.is_some() && std::mem::replace(&mut last, bounds) == bounds
        });
        let bounds = last.expect(selector);
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        settle(self.cx);
    }

    /// Aperta e solta a tecla: os botões só agem ao soltar.
    pub(crate) fn press(&mut self, key: &'static str) {
        keys(self.cx, key);
        let keystroke = Keystroke::parse(key).unwrap();
        self.cx.simulate_event(KeyUpEvent { keystroke });
        settle(self.cx);
    }

    /// Deixa a saída tocar os primeiros `seconds` segundos.
    fn let_play(&self, seconds: u32) {
        let frames = u64::from(RATE * seconds);
        self.deck.allowed.store(frames, Ordering::SeqCst);
    }

    /// Quais saídas abertas até agora ainda estão abertas.
    fn open_tapes(&self) -> Vec<bool> {
        let tapes = self.deck.tapes.lock().unwrap();
        tapes.iter().map(|tape| tape.open).collect()
    }

    fn silent(&mut self) {
        self.until("o som parar", |rig| {
            rig.open_tapes().iter().all(|open| !open)
        });
    }

    fn sounding(&mut self) {
        self.until("o som sair", |rig| rig.open_tapes().contains(&true));
    }

    fn start(&mut self) {
        self.click("audio-play-a.wav");
        self.shows("audio-playing-a.wav");
        self.sounding();
    }

    fn file(&self, name: &str) -> std::path::PathBuf {
        self.dir.path().join(Path::new(name))
    }
}

#[gpui_kit::test]
fn the_player_shows_stopped_playing_and_paused(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.shows("audio-stopped-a.wav");
    rig.shows("audio-time-0:00 / 0:20");
    // O nome é o do arquivo; com rótulo, o rótulo.
    rig.shows("audio-name-a.wav");
    rig.shows("audio-name-Entrevista");
    assert!(rig.open_tapes().is_empty(), "nada toca sem pedir");

    rig.let_play(4);
    rig.start();
    rig.shows("audio-time-0:04 / 0:20");

    rig.click("audio-play-a.wav");
    rig.shows("audio-paused-a.wav");
    rig.shows("audio-time-0:04 / 0:20");
    rig.silent();

    rig.click("audio-play-a.wav");
    rig.shows("audio-playing-a.wav");
    rig.sounding();
}

#[gpui_kit::test]
fn the_bar_seeks_by_click_and_by_arrows(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.shows("audio-time-0:00 / 0:20");
    let bar = rig.cx.debug_bounds("audio-bar-a.wav").expect("barra");
    let at = point(bar.left() + bar.size.width * 0.52, bar.center().y);
    rig.cx.simulate_click(at, Modifiers::default());
    settle(rig.cx);
    rig.shows("audio-playing-a.wav");
    rig.shows("audio-time-0:10 / 0:20");

    // O clique deixa o foco na barra.
    rig.press("right");
    rig.shows("audio-time-0:15 / 0:20");
    rig.press("left");
    rig.press("left");
    rig.shows("audio-time-0:05 / 0:20");
    rig.press("space");
    rig.shows("audio-paused-a.wav");
    rig.silent();
    rig.press("right");
    rig.shows("audio-time-0:10 / 0:20");
    rig.shows("audio-paused-a.wav");
    rig.press("space");
    rig.shows("audio-playing-a.wav");
    // O texto da nota não mudou.
    assert_eq!(content(&rig.dir, "a.md"), NOTE);
}

#[gpui_kit::test]
fn only_one_audio_plays(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.let_play(4);
    rig.start();
    rig.shows("audio-time-0:04 / 0:20");

    rig.click("audio-play-c.wav");
    rig.shows("audio-playing-c.wav");
    rig.shows("audio-stopped-a.wav");
    rig.until("trocar de saída", |rig| rig.open_tapes() == [false, true]);
}

#[gpui_kit::test]
fn an_audio_right_below_a_sentence_has_its_player(cx: &mut TestAppContext) {
    let note = "# Nota\n\nA reunião de hoje:\n![[a.wav]]\nFim.\n";
    let mut rig = rig(cx, note);
    rig.shows("audio-stopped-a.wav");
    rig.start();
    // O cursor passa pela linha do áudio, e o texto não muda.
    keys(rig.cx, "ctrl-home down down down down");
    type_text(rig.cx, "O ");
    let shell = rig.shell.clone();
    let text = shell.read_with(rig.cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.unwrap(), note.replace("Fim.", "O Fim."));
}

#[gpui_kit::test]
fn a_missing_or_broken_file_says_so(cx: &mut TestAppContext) {
    let note = "# Nota\n\n![[falta.wav]]\n\n![[x.ogg]]\n\nfim\n";
    let mut rig = rig(cx, note);
    rig.shows("audio-missing-falta.wav");
    rig.shows("audio-unplayable-x.ogg");
    assert!(rig.cx.debug_bounds("audio-play-falta.wav").is_none());
    assert!(rig.open_tapes().is_empty());
}

#[gpui_kit::test]
fn an_output_that_fails_is_told(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.deck.broken.store(true, Ordering::SeqCst);
    // A segunda falha é igual à primeira, e é dita de novo.
    for told in 1..=2 {
        rig.click("audio-play-a.wav");
        rig.until("o aviso", |rig| {
            let shown = |window: &mut Window, cx: &mut App| window.notifications(cx).len();
            rig.cx.update(shown) == told
        });
        rig.shows("audio-stopped-a.wav");
    }
}

#[gpui_kit::test]
fn a_player_inside_an_embedded_note_does_not_play(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "# Nota\n\n![[b]]\n\nfim\n");
    rig.click("audio-play-c.wav");
    rig.cx.executor().advance_clock(Duration::from_secs(1));
    settle(rig.cx);
    assert!(rig.open_tapes().is_empty());
}

#[gpui_kit::test]
fn a_file_is_looked_for_from_the_note_that_embeds_it(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "# Nota\n\n![[d]]\n\nfim\n");
    rig.shows("audio-stopped-d.wav");
    rig.shows("audio-time-0:00 / 0:20");
}

#[gpui_kit::test]
fn a_replaced_file_gets_its_new_length(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "# Nota\n\n![[a.wav]]\n\n![[x.ogg]]\n\nfim\n");
    rig.shows("audio-time-0:00 / 0:20");
    rig.shows("audio-unplayable-x.ogg");
    std::fs::write(rig.file("a.wav"), wav(65)).unwrap();
    std::fs::write(rig.file("x.ogg"), wav(3)).unwrap();
    refresh(&rig.shell.clone(), rig.cx);
    rig.shows("audio-time-0:00 / 1:05");
    rig.shows("audio-stopped-x.ogg");
}

#[gpui_kit::test]
fn turning_the_plugin_off_stops_the_sound(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.start();

    rig.cx.update(|_, cx| turn_off(cx, "audio"));
    settle(rig.cx);
    rig.silent();
    assert!(rig.cx.debug_bounds("audio-play-a.wav").is_none());

    rig.cx.update(|_, cx| drop(turn_on(cx, "audio")));
    settle(rig.cx);
    rig.shows("audio-stopped-a.wav");
}

#[gpui_kit::test]
fn the_sound_goes_on_off_screen_and_stops_with_the_tab(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.start();

    // O link troca a nota na mesma aba, que não fechou.
    click_text(&rig.shell, rig.cx, "b]]", Modifiers::default());
    assert_eq!(tabs(&rig.shell, rig.cx), ["b.md"]);
    rig.cx.executor().advance_clock(Duration::from_secs(2));
    settle(rig.cx);
    assert_eq!(rig.open_tapes(), [true]);

    keys(rig.cx, "ctrl-w");
    rig.silent();
}

#[gpui_kit::test]
fn closing_the_tab_stops_the_sound(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.start();
    keys(rig.cx, "ctrl-w");
    rig.silent();
}

#[gpui_kit::test]
fn closing_the_window_that_plays_stops_the_sound(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    let folder = rig.dir.path().to_owned();
    let mut app = rig.cx.cx.clone();
    let mut slot = None;
    let (_, second) = app.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        slot = Some(workspace.clone());
        Root::new(workspace, window, cx)
    });
    let shell: Shell = slot.take().expect("segunda janela");
    second.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(second);
    open_note(&shell, second, "b.md");
    drop(shell);
    let play = second.debug_bounds("audio-play-c.wav").expect("botão");
    second.simulate_click(play.center(), Modifiers::default());
    rig.sounding();

    second.update(|window, _| window.remove_window());
    rig.silent();
    // A outra janela segue tocando o que quiser.
    rig.start();
}

#[gpui_kit::test]
fn deleting_the_file_stops_the_sound(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.start();
    std::fs::remove_file(rig.file("a.wav")).unwrap();
    rig.silent();
    assert!(rig.cx.debug_bounds("audio-playing-a.wav").is_none());
}

#[gpui_kit::test]
fn the_speed_is_chosen_by_keyboard_and_kept_for_all(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    rig.click("audio-bar-a.wav");
    rig.shows("audio-playing-a.wav");
    // Da barra, Tab chega à velocidade.
    rig.press("tab");
    rig.press("enter");
    for _ in 0..4 {
        rig.press("down");
    }
    rig.press("enter");

    let speed = |rig: &mut Rig| rig.cx.update(|_, cx| app::settings(cx).audio.speed);
    assert_eq!(speed(&mut rig), 1.5);
    // Recomeça de onde estava, a 1,5×: 3 s que saem são 4,5 s do arquivo.
    rig.until("a saída nova", |rig| rig.open_tapes() == [false, true]);
    rig.let_play(3);
    rig.shows("audio-time-0:14 / 0:20");
    // O outro áudio usa a mesma.
    rig.click("audio-play-c.wav");
    rig.shows("audio-playing-c.wav");
    assert_eq!(speed(&mut rig), 1.5);
}

#[gpui_kit::test]
fn tab_reaches_the_player_in_reading_mode(cx: &mut TestAppContext) {
    let mut rig = rig(cx, NOTE);
    on_shell(&rig.shell, rig.cx, |shell, window, cx| {
        shell.set_mode(NoteMode::Reading, window, cx);
        shell.focus_active(window, cx);
    });
    rig.shows("audio-stopped-a.wav");
    rig.press("tab");
    rig.press("space");
    rig.shows("audio-playing-a.wav");
    // Do botão à barra.
    rig.press("tab");
    rig.press("right");
    rig.shows("audio-time-0:05 / 0:20");
    rig.press("shift-tab");
    rig.press("enter");
    rig.shows("audio-paused-a.wav");
    let top = rig.cx.debug_bounds("audio-play-a.wav").expect("botão");
    assert!(top.size.width == px(32.), "o botão do canvas");
}

#[gpui_kit::test]
fn in_a_narrow_column_nothing_covers_the_time(cx: &mut TestAppContext) {
    let mut rig = rig(cx, "# Nota\n\n![[a.wav]]\n\n![[x.ogg]]\n\nfim\n");
    rig.shows("audio-time-0:00 / 0:20");
    for width in [656., 760., 1200.] {
        rig.cx.simulate_resize(size(px(width), px(900.)));
        settle(rig.cx);
        let mut bounds = |selector| rig.cx.debug_bounds(selector).expect(selector);
        let (time, speed) = (
            bounds("audio-time-0:00 / 0:20"),
            bounds("audio-speed-a.wav"),
        );
        let card = bounds("audio-stopped-a.wav");
        assert!(!time.intersects(&speed), "{width}: {time:?} {speed:?}");
        assert!(
            speed.right() <= card.right() && speed.bottom() <= card.bottom(),
            "{width}"
        );
    }
}
