//! A gravação do app, uma de cada vez: começa na nota em foco e, ao parar, vira
//! FLAC na pasta de anexos e entra na nota onde o cursor estava.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Icon, WindowExt as _};
use gpui_kit::*;
use scriba_core::dates::format_date;
use scriba_core::vault::VaultPath;
use scriba_shell::app::{self, AppState};
use scriba_shell::editor::{Anchor, EditorMode};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::is_on;
use scriba_shell::workspace::panels::VaultMode;
use scriba_shell::workspace::{Attached, Deferred, Workspace, attach_to_disk, clock};

use crate::blocks::{NowPlaying, system_devices};
use crate::input::{Input, Microphone};
use crate::pending::{self, Target};
use crate::recorder::{Recorder, Status};
use crate::wav::WavReader;
use crate::{flac, view};

/// De onde o som vem e onde fica o que ainda não virou nota.
#[derive(Clone)]
struct Microphones {
    input: Arc<dyn Input>,
    folder: PathBuf,
}

impl Global for Microphones {}

/// Grava o que `input` ouve, com os temporários em `folder`, no lugar do
/// microfone do sistema e da pasta de dados.
pub fn install_input(input: Arc<dyn Input>, folder: PathBuf, cx: &mut App) {
    cx.set_global(Microphones { input, folder });
}

fn microphones(cx: &App) -> Option<Microphones> {
    if let Some(installed) = cx.try_global::<Microphones>() {
        return Some(installed.clone());
    }
    if !system_devices() {
        return None;
    }
    Some(Microphones {
        input: Arc::new(Microphone),
        folder: app::config_folder(cx)?.join("recordings"),
    })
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
}

#[derive(Default)]
pub(crate) enum Stage {
    #[default]
    Idle,
    Recording(Live),
    Saving,
}

/// O que se guarda do começo de uma gravação até ela entrar na nota.
struct Take {
    wav: PathBuf,
    vault: PathBuf,
    mode: VaultMode,
    note: VaultPath,
    anchor: Anchor,
    /// O nome do arquivo, sem a extensão.
    name: String,
    window: AnyWindowHandle,
    workspace: WeakEntity<Workspace>,
}

/// A gravação que entrou numa nota.
struct Saved {
    attached: Attached,
    bytes: usize,
    duration: Duration,
}

#[derive(Default)]
pub(crate) struct Recording {
    pub stage: Stage,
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

    /// Começa a gravar para a nota em foco, que precisa estar em edição.
    fn start(
        &mut self,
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
        let Some(Microphones { input, folder }) = microphones(cx) else {
            fail("audio.error.record", window, cx);
            return;
        };
        let vault = fs.root().to_owned();
        let position = editor.read(cx).cursor();
        let target = Target {
            vault: vault.clone(),
            note: note.as_str().to_owned(),
            position,
        };
        let started =
            pending::create(&folder, target, SystemTime::now()).and_then(|(wav, file)| {
                let recorder = Recorder::start(input, None, file).inspect_err(|_| {
                    let _ = pending::remove(&wav);
                })?;
                Ok((wav, recorder))
            });
        let Ok((wav, recorder)) = started else {
            fail("audio.error.record", window, cx);
            return;
        };
        NowPlaying::shared(cx).update(cx, |playing, cx| playing.pause(cx));
        let date = format_date("YYYY-MM-DD HH.mm", clock::now());
        let take = Take {
            wav,
            vault,
            mode: workspace.vault().read(cx).mode,
            anchor: editor.update(cx, |editor, _| editor.anchor()),
            name: tf("audio.recording_name", &[("date", &date)]).to_string(),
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
        };
        self.set(Stage::Recording(live), cx);
        Self::follow(take, status, cx);
    }

    /// Acompanha a gravação até o fim e então a põe na nota.
    fn follow(take: Take, status: async_channel::Receiver<Status>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut ended = None;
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
                    Status::Ended { duration, error } => {
                        ended = Some((duration, error));
                        break;
                    }
                }
            }
            // Também quando ela acaba sozinha: o microfone sumiu, o disco encheu.
            let _ = this.update(cx, |this, cx| this.set(Stage::Saving, cx));
            // Sem o fim, a thread caiu no meio: também é uma falha.
            let failed = ended.as_ref().is_none_or(|(_, error)| error.is_some());
            let saved = save(&take, ended.map(|(duration, _)| duration), cx).await;
            let _ = this.update(cx, |this, cx| this.set(Stage::Idle, cx));
            let _ = take.window.update(cx, |_, window, cx| {
                tell(&take, saved, failed, window, cx);
            });
        })
        .detach();
    }
}

/// Compacta e põe na nota; só então os temporários são apagados. `None` se não
/// havia som: não há o que guardar. `heard` é quanto a gravação disse ter; sem
/// essa palavra, vale o que ficou no WAV.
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
        vault: &take.vault,
        mode: take.mode,
        note: &take.note,
        anchor: &take.anchor,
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

fn fail(key: &str, window: &mut Window, cx: &mut App) {
    window.push_notification(Notification::error(t(key)).title(t("error.title")), cx);
}

/// Os avisos do fim de uma gravação.
fn tell(
    take: &Take,
    saved: Result<Option<Saved>, ()>,
    failed: bool,
    window: &mut Window,
    cx: &mut App,
) {
    if failed {
        fail("audio.error.record", window, cx);
    }
    match saved {
        Ok(Some(saved)) => tell_saved(take, saved, window, cx),
        Ok(None) => {}
        Err(()) => fail("audio.error.save", window, cx),
    }
}

fn tell_saved(take: &Take, saved: Saved, window: &mut Window, cx: &mut App) {
    let note = saved.attached.note;
    let title = tf("audio.saved_in", &[("note", note.stem())]);
    let length = view::spelled(saved.duration);
    let message = format!("{length} · {}", view::size(saved.bytes));
    let (workspace, vault) = (take.workspace.clone(), take.vault.clone());
    let (mode, after) = (take.mode, saved.attached.after);
    let notification = Notification::new()
        .icon(Icon::new(IconName::Mic))
        .title(title)
        .message(message)
        .action(move |_, _, cx| {
            let (workspace, vault, note) = (workspace.clone(), vault.clone(), note.clone());
            Button::new("show-recording")
                .debug_selector(|| "show-recording".to_owned())
                .outline()
                .label(t("audio.show_in_note"))
                .on_click(cx.listener(move |notification, _, window, cx| {
                    notification.dismiss(window, cx);
                    let _ = workspace.update(cx, |workspace, cx| {
                        let open = workspace.fs(cx).is_some_and(|fs| fs.root() == vault);
                        if open {
                            workspace.open_at(&note, Some(after..after), window, cx);
                        } else {
                            let (vault, note) = (vault.clone(), Some(note.clone()));
                            workspace.switch_vault(vault, mode, note, window, cx);
                        }
                    });
                }))
        });
    window.push_notification(notification, cx);
}

/// `audio.record`: começa a gravar; gravando, para.
pub(crate) fn record(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let handle = cx.weak_entity();
    Recording::shared(cx).update(cx, |recording, cx| match recording.stage {
        Stage::Idle => recording.start(workspace, handle, window, cx),
        Stage::Recording(_) => recording.stop(cx),
        // A anterior ainda está entrando na nota.
        Stage::Saving => {}
    });
}

/// `audio.pause`: pausa a gravação, ou continua.
pub(crate) fn pause(_: &mut Workspace, _: &mut Window, cx: &mut Context<Workspace>) {
    Recording::shared(cx).update(cx, |recording, cx| recording.toggle_pause(cx));
}
