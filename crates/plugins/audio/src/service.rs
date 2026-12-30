//! A gravação do app, uma de cada vez, só do microfone ou de uma reunião: começa
//! na nota em foco e, ao parar, vira FLAC na pasta de anexos e entra na nota onde
//! o cursor estava.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use jiff::civil::DateTime;
use scriba_core::dates::format_date;
use scriba_core::vault::VaultPath;
use scriba_shell::app::{self, AppState};
use scriba_shell::editor::{Anchor, EditorMode};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{Question, is_on};
use scriba_shell::settings::SoundDevice;
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Attached, Deferred, Place, Workspace, attach_to_disk, clock};

use crate::blocks::{NowPlaying, system_devices};
use crate::computer::ComputerSound;
use crate::input::{Input, InputError, Microphone};
use crate::live::Faults;
use crate::mix::ALL_OUTPUTS;
use crate::pending::{self, Target};
use crate::recorder::{Missing, RecordError, Recorder, Status};
use crate::sources::Source;
use crate::wav::WavReader;
use crate::{flac, live, notices, screens};

/// Só no Windows se ouve o que o computador toca. Os testes do app não usam
/// aparelho nenhum, e valem em qualquer sistema.
pub(crate) const MEETINGS: bool = cfg!(any(windows, test, feature = "test-support"));

/// De onde o som vem e onde fica o que ainda não virou nota.
#[derive(Clone)]
struct Inputs {
    microphone: Arc<dyn Input>,
    computer: Arc<dyn Input>,
    folder: PathBuf,
}

impl Global for Inputs {}

/// Grava o que `microphone` e `computer` ouvem, com os temporários em `folder`,
/// no lugar dos aparelhos do sistema e da pasta de dados.
pub fn install_inputs(
    microphone: Arc<dyn Input>,
    computer: Arc<dyn Input>,
    folder: PathBuf,
    cx: &mut App,
) {
    cx.set_global(Inputs {
        microphone,
        computer,
        folder,
    });
}

fn inputs(cx: &App) -> Option<Inputs> {
    if let Some(installed) = cx.try_global::<Inputs>() {
        return Some(installed.clone());
    }
    if !system_devices() {
        return None;
    }
    Some(Inputs {
        microphone: Arc::new(Microphone),
        computer: Arc::new(ComputerSound),
        folder: app::config_folder(cx)?.join("recordings"),
    })
}

/// Por onde se ouve neste app.
pub(crate) fn microphone(cx: &App) -> Option<Arc<dyn Input>> {
    inputs(cx).map(|inputs| inputs.microphone)
}

/// Por onde se ouve o que o computador toca.
pub(crate) fn computer(cx: &App) -> Option<Arc<dyn Input>> {
    inputs(cx).map(|inputs| inputs.computer)
}

/// Onde ficam os temporários das gravações.
pub(crate) fn folder(cx: &App) -> Option<PathBuf> {
    inputs(cx).map(|inputs| inputs.folder)
}

/// O que a barra de status mostra de uma gravação em andamento.
pub(crate) struct Live {
    recorder: Recorder,
    /// O nome da nota em que começou.
    pub note: String,
    pub paused: bool,
    pub duration: Duration,
    /// De 0 a 5.
    pub level: u8,
    /// Ouve todas as saídas do computador.
    all_outputs: bool,
}

#[derive(Default)]
pub(crate) enum Stage {
    #[default]
    Idle,
    Recording(Live),
    Saving,
}

/// O que se guarda do começo de uma gravação até ela entrar na nota.
pub(crate) struct Take {
    pub wav: PathBuf,
    pub vault: PathBuf,
    pub mode: VaultMode,
    pub note: VaultPath,
    /// `None` numa gravação recuperada, que vai para o fim da nota.
    pub anchor: Option<Anchor>,
    /// O nome do arquivo, sem a extensão.
    pub name: String,
    pub window: AnyWindowHandle,
    pub workspace: WeakEntity<Workspace>,
}

/// Como uma gravação acabou.
#[derive(Default)]
pub(crate) struct End {
    /// Quanto ela disse ter; sem essa palavra, vale o que ficou no WAV.
    pub duration: Option<Duration>,
    pub failure: Option<RecordError>,
    pub meeting: bool,
    /// Numa reunião, nada se ouviu do computador.
    pub silent: bool,
    /// Nada se ouviu do microfone.
    pub mute: bool,
}

/// A gravação que entrou numa nota.
pub(crate) struct Saved {
    pub attached: Attached,
    pub bytes: usize,
    pub duration: Duration,
}

#[derive(Default)]
pub(crate) struct Recording {
    pub stage: Stage,
    /// Quem espera a gravação acabar; soltar o remetente avisa.
    waiting: Vec<async_channel::Sender<()>>,
}

struct Shared(Entity<Recording>);

impl Global for Shared {}

impl Recording {
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let recording = cx.new(|cx: &mut Context<Self>| {
            cx.observe_global::<AppState>(|this, cx| {
                if !is_on(cx, "audio") {
                    this.stop(cx);
                }
            })
            .detach();
            Self::default()
        });
        cx.set_global(Shared(recording.clone()));
        recording
    }

    fn set(&mut self, stage: Stage, cx: &mut Context<Self>) {
        if matches!(stage, Stage::Idle) {
            self.waiting.clear();
        }
        self.stage = stage;
        // A barra de status de todas as janelas mostra a gravação.
        cx.refresh_windows();
    }

    /// Para; o que foi gravado segue para a nota. Sem gravação, não faz nada.
    pub(crate) fn stop(&mut self, cx: &mut Context<Self>) {
        if let Stage::Recording(live) = &self.stage {
            live.recorder.stop();
            self.set(Stage::Saving, cx);
        }
    }

    fn hears_all(&self) -> bool {
        matches!(&self.stage, Stage::Recording(live) if live.all_outputs)
    }

    pub(crate) fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        let Stage::Recording(live) = &mut self.stage else {
            return;
        };
        if live.paused {
            live.recorder.resume();
        } else {
            live.recorder.pause();
        }
        live.paused = !live.paused;
        cx.refresh_windows();
    }

    /// Passa a ouvir todas as saídas do computador; `false` se já não há
    /// gravação.
    pub(crate) fn hear_all(&mut self) -> bool {
        let Stage::Recording(live) = &mut self.stage else {
            return false;
        };
        live.recorder.hear_all();
        live.all_outputs = true;
        true
    }

    /// Começa a gravar para a nota em foco, que precisa estar em edição. Numa
    /// reunião (`meeting`), também o que o computador toca.
    fn start(
        &mut self,
        meeting: bool,
        workspace: &Workspace,
        handle: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = workspace
            .active_editor(cx)
            .filter(|editor| editor.read(cx).mode() != EditorMode::Reading);
        let note = workspace.active_path().filter(VaultPath::is_note);
        let fs = workspace.fs(cx);
        let (Some(editor), Some(note), Some(fs)) = (editor, note, fs) else {
            window.push_notification(Notification::warning(t("audio.needs_note")), cx);
            return;
        };
        let Some(inputs) = inputs(cx) else {
            notices::fail("audio.error.record", window, cx);
            return;
        };
        let vault = fs.root().to_owned();
        let position = editor.read(cx).cursor();
        let target = Target {
            vault: vault.clone(),
            note: note.as_str().to_owned(),
            position,
        };
        let audio = &app::settings(cx).audio;
        let source = |input, pinned: Option<&SoundDevice>| Source {
            input,
            device: pinned.map(|device| device.id.clone()),
        };
        let microphone = source(inputs.microphone, audio.microphone.as_ref());
        let computer = meeting.then(|| source(inputs.computer, audio.output.as_ref()));
        let output = computer
            .as_ref()
            .and_then(|source| source.device.as_deref());
        let all_outputs = output == Some(ALL_OUTPUTS);
        let started =
            pending::create(&inputs.folder, target, SystemTime::now()).and_then(|(wav, file)| {
                let recorder = Recorder::start(microphone, computer, file).inspect_err(|_| {
                    let _ = pending::remove(&wav);
                })?;
                Ok((wav, recorder))
            });
        let Ok((wav, recorder)) = started else {
            notices::fail("audio.error.record", window, cx);
            return;
        };
        NowPlaying::shared(cx).update(cx, |playing, cx| playing.pause(cx));
        let take = Take {
            wav,
            vault,
            mode: workspace.vault().read(cx).mode,
            anchor: Some(editor.update(cx, |editor, _| editor.anchor())),
            name: recording_name(clock::now(), meeting),
            window: window.window_handle(),
            workspace: handle,
            note,
        };
        let status = recorder.status();
        let live = Live {
            recorder,
            note: take.note.stem().to_owned(),
            paused: false,
            duration: Duration::ZERO,
            level: 0,
            all_outputs,
        };
        self.set(Stage::Recording(live), cx);
        Self::follow(take, meeting, status, cx);
    }

    /// Acompanha a gravação até o fim e então a põe na nota.
    fn follow(
        take: Take,
        meeting: bool,
        status: async_channel::Receiver<Status>,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            // Sem o fim, a thread caiu no meio: também é uma falha.
            let died = InputError::Other("the recorder stopped".into());
            let mut end = End {
                failure: Some(RecordError::Input(died)),
                meeting,
                ..End::default()
            };
            let mut faults = Faults::new(meeting);
            while let Ok(status) = status.recv().await {
                match status {
                    Status::Progress {
                        duration: so_far,
                        level,
                    } => {
                        let heard = |this: &mut Self, cx: &mut Context<Self>| {
                            if let Stage::Recording(live) = &mut this.stage {
                                (live.duration, live.level) = (so_far, level);
                                cx.refresh_windows();
                            }
                        };
                        if this.update(cx, heard).is_err() {
                            return;
                        }
                    }
                    Status::Computer(Some(Missing::Silent)) => end.silent = true,
                    Status::Microphone(Some(Missing::Silent)) => end.mute = true,
                    Status::Computer(_) | Status::Microphone(_) => {
                        let all = this.read_with(cx, |this, _| this.hears_all());
                        let all = all.unwrap_or_default();
                        let _ = take.window.update(cx, |_, window, cx| match status {
                            Status::Computer(missing) => faults.computer(missing, all, window, cx),
                            Status::Microphone(missing) => {
                                faults.microphone(missing.is_some(), all, window, cx);
                            }
                            _ => {}
                        });
                    }
                    Status::Ended { duration, error } => {
                        (end.duration, end.failure) = (Some(duration), error);
                        break;
                    }
                }
            }
            conclude(this, take, end, cx).await;
        })
        .detach();
    }

    /// Põe na nota uma gravação que sobrou. `None` com outra em andamento.
    pub(crate) fn recover(&mut self, take: Take, cx: &mut Context<Self>) -> Option<Task<()>> {
        if !matches!(self.stage, Stage::Idle) {
            return None;
        }
        self.set(Stage::Saving, cx);
        Some(cx.spawn(async move |this, cx| conclude(this, take, End::default(), cx).await))
    }
}

/// O nome do arquivo de uma gravação começada em `at`, sem a extensão.
pub(crate) fn recording_name(at: DateTime, meeting: bool) -> String {
    let date = format_date("YYYY-MM-DD HH.mm", at);
    let date = [("date", date.as_str())];
    let name = if meeting {
        tf("audio.meeting_name", &date)
    } else {
        tf("audio.recording_name", &date)
    };
    name.to_string()
}

/// Também quando ela acaba sozinha (o microfone sumiu, o disco encheu): salva,
/// libera a próxima e avisa.
async fn conclude(this: WeakEntity<Recording>, take: Take, end: End, cx: &mut AsyncApp) {
    let _ = this.update(cx, |this, cx| this.set(Stage::Saving, cx));
    let _ = take
        .window
        .update(cx, |_, window, cx| live::clear_all(window, cx));
    let saved = save(&take, end.duration, cx).await;
    let _ = this.update(cx, |this, cx| this.set(Stage::Idle, cx));
    let _ = take.window.update(cx, |_, window, cx| {
        notices::tell(&take, saved, &end, window, cx);
    });
}

/// Compacta e põe na nota; só então os temporários são apagados. `None` se não
/// havia som: não há o que guardar. `heard` é o [`End::duration`].
async fn save(
    take: &Take,
    heard: Option<Duration>,
    cx: &mut AsyncApp,
) -> Result<Option<Saved>, ()> {
    let failed = |error: &dyn std::fmt::Debug| {
        eprintln!(
            "scriba: a gravação ficou em {}: {error:?}",
            take.wav.display()
        );
    };
    let duration = match heard {
        Some(duration) => duration,
        None => WavReader::open(&take.wav)
            .map_err(|error| failed(&error))?
            .duration(),
    };
    if duration.is_zero() {
        let _ = pending::remove(&take.wav);
        return Ok(None);
    }
    let wav = take.wav.clone();
    let encoded = cx.background_executor().spawn(async move {
        let flac = wav.with_extension("flac");
        flac::encode(&wav, &flac)?;
        let bytes = std::fs::read(&flac);
        let _ = std::fs::remove_file(&flac);
        bytes
    });
    let bytes = encoded.await.map_err(|error| failed(&error))?;
    let item = Deferred {
        place: Place {
            vault: &take.vault,
            mode: take.mode,
            note: &take.note,
            anchor: take.anchor.as_ref(),
        },
        name: &take.name,
        extension: "flac",
        bytes: &bytes,
    };
    let in_window = take.window.update(cx, |_, window, cx| {
        let attach = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
            workspace.attach(&item, window, cx)
        };
        take.workspace.update(cx, attach).ok()
    });
    let attached = match in_window.ok().flatten() {
        Some(attached) => attached,
        None => attach_to_disk(&item),
    };
    let attached = attached.map_err(|error| failed(&error))?;
    if let Err(error) = pending::remove(&take.wav) {
        failed(&error);
    }
    Ok(Some(Saved {
        attached,
        bytes: bytes.len(),
        duration,
    }))
}

/// `audio.record`: começa a gravar; gravando, para.
pub(crate) fn record(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    start_or_stop(false, workspace, window, cx);
}

/// `audio.record_meeting`: como [`record`], com o som do computador.
pub(crate) fn record_meeting(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    start_or_stop(true, workspace, window, cx);
}

/// Gravando, qualquer um dos dois comandos para o que estiver em andamento.
fn start_or_stop(
    meeting: bool,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let handle = cx.weak_entity();
    Recording::shared(cx).update(cx, |recording, cx| match recording.stage {
        Stage::Idle => recording.start(meeting, workspace, handle, window, cx),
        Stage::Recording(_) => recording.stop(cx),
        // A anterior ainda está entrando na nota.
        Stage::Saving => {}
    });
}

/// `audio.pause`: pausa a gravação, ou continua.
pub(crate) fn pause(_: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>) {
    Recording::shared(cx).update(cx, |recording, cx| recording.toggle_pause(cx));
}

/// Antes de fechar, sair ou trocar de vault: para, e avisa quando a gravação
/// tiver entrado na nota.
pub(crate) fn leaving(cx: &mut App) -> Option<Task<()>> {
    let recording = cx.try_global::<Shared>()?.0.clone();
    recording.update(cx, |recording, cx| {
        recording.stop(cx);
        if matches!(recording.stage, Stage::Idle) {
            return None;
        }
        let (waiting, done) = async_channel::bounded::<()>(1);
        recording.waiting.push(waiting);
        Some(cx.spawn(async move |_, _| {
            // Só termina quando o remetente é solto.
            let _ = done.recv().await;
        }))
    })
}

/// Se não há gravação em andamento nem sendo salva.
pub(crate) fn idle(cx: &App) -> bool {
    cx.try_global::<Shared>()
        .is_none_or(|shared| matches!(shared.0.read(cx).stage, Stage::Idle))
}

/// Desligar o plugin transcrevendo ou gravando pergunta antes. Com os dois, a
/// pergunta é a da transcrição: a gravação para e entra na nota de todo jeito.
pub(crate) fn ask_before_off(cx: &App) -> Option<Question> {
    screens::before_off(cx).or_else(|| ask_recording(cx))
}

fn ask_recording(cx: &App) -> Option<Question> {
    let recording = cx.try_global::<Shared>()?.0.read(cx);
    let Stage::Recording(live) = &recording.stage else {
        return None;
    };
    Some(Question {
        title: t("audio.off.title"),
        text: tf("audio.off.text", &[("note", &live.note)]),
        ok: t("audio.off.ok"),
        strong: Some(live.note.clone().into()),
        other: None,
    })
}
