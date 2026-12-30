//! Os áudios embutidos nas notas: o que está tocando, um só no app inteiro, e a
//! ligação de cada janela com os editores dela.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::app::{self, AppState};
use scriba_shell::editor::{EmbedFile, EmbedRenderer, MarkdownEditor};
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::blocks::{BlockContext, BlockExporter, BlockHost, register_blocks};
use scriba_shell::workspace::panels::VaultModel;

use crate::output::{Output, Speakers};
use crate::player::{PlayError, Playback, Player, duration};
use crate::screens::Spot;
use crate::transcribe::Desk;
use crate::view;

const EXTENSIONS: [&str; 5] = ["flac", "wav", "mp3", "m4a", "ogg"];

/// Se o tocador toca `file`.
pub(crate) fn is_audio(file: &VaultPath) -> bool {
    is_audio_name(file.as_str())
}

pub(crate) fn is_audio_name(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, extension)| {
        let mut known = EXTENSIONS.iter();
        known.any(|one| one.eq_ignore_ascii_case(extension))
    })
}

/// De quanto em quanto tempo se pergunta ao tocador onde ele está.
const TICK: Duration = Duration::from_millis(100);
/// De quanto em quanto tempo se confere se o arquivo ainda existe; parado, é o
/// único trabalho.
const CHECK: Duration = Duration::from_millis(500);

/// Só o executável liga: nenhum teste abre um aparelho de som.
static SYSTEM_DEVICES: AtomicBool = AtomicBool::new(false);

/// Faz o app tocar na saída de som do sistema.
pub fn use_system_devices() {
    SYSTEM_DEVICES.store(true, Ordering::Relaxed);
}

pub(crate) fn system_devices() -> bool {
    SYSTEM_DEVICES.load(Ordering::Relaxed)
}

/// Por onde o som sai neste app.
struct Devices(Arc<dyn Output>);

impl Global for Devices {}

/// Toca por `output`, no lugar da saída do sistema.
pub fn install(output: Arc<dyn Output>, cx: &mut App) {
    cx.set_global(Devices(output));
}

fn output(cx: &App) -> Option<Arc<dyn Output>> {
    match cx.try_global::<Devices>() {
        Some(devices) => Some(devices.0.clone()),
        None if system_devices() => Some(Arc::new(Speakers)),
        None => None,
    }
}

/// A aba que apertou tocar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    pub window: EntityId,
    pub tab: u64,
}

/// O que se sabe da duração de um arquivo.
#[derive(Clone, Debug)]
pub(crate) enum Length {
    Counting,
    Known(Duration),
    Broken(PlayError),
}

/// A versão do arquivo de que uma duração foi contada: a data e o tamanho.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// De onde até onde ouvir; sem fim, até o áudio acabar.
pub(crate) type Stretch = (Duration, Option<Duration>);

/// Um trecho que se ouve sozinho.
struct Part {
    range: Stretch,
    /// O tocador já chegou nele: um aviso de antes do pulo não vale.
    entered: bool,
}

struct Current {
    owner: Owner,
    playback: Playback,
    /// Só este trecho; `None` toca até o fim.
    part: Option<Part>,
}

impl Current {
    /// Se o trecho acaba em `position`.
    fn part_ends(&mut self, position: Duration) -> bool {
        self.part.as_mut().is_some_and(|part| {
            let (from, until) = part.range;
            let over = until.is_some_and(|until| position >= until);
            part.entered |= position >= from && !over;
            part.entered && over
        })
    }
}

/// O tocador do app, um para todas as janelas.
#[derive(Default)]
pub struct NowPlaying {
    player: Option<Player>,
    current: Option<Current>,
    lengths: HashMap<PathBuf, (Length, Stamp)>,
    /// Confere se os arquivos de `lengths` mudaram.
    checking: Option<Task<()>>,
    /// Um aviso de falha que ainda não apareceu na tela.
    failure: Option<String>,
    windows: HashMap<EntityId, Subscription>,
    /// Acompanha o tocador enquanto há um áudio nele.
    watch: Option<Task<()>>,
}

struct Shared(Entity<NowPlaying>);

impl Global for Shared {}

impl NowPlaying {
    pub(crate) fn shared(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let playing = cx.new(|cx: &mut Context<Self>| {
            cx.observe_global::<AppState>(|this, cx| {
                if !is_on(cx, "audio") {
                    this.stop(cx);
                }
            })
            .detach();
            Self::default()
        });
        cx.set_global(Shared(playing.clone()));
        playing
    }

    /// O que está no tocador.
    fn playback(&self) -> Option<&Playback> {
        self.current.as_ref().map(|current| &current.playback)
    }

    /// O estado de `path`, se é ele que está no tocador.
    pub(crate) fn playback_of(&self, path: &Path) -> Option<&Playback> {
        self.playback().filter(|playback| playback.path == path)
    }

    /// A duração de `path`, contada em segundo plano na primeira pergunta.
    pub(crate) fn length(&mut self, path: &Path, cx: &mut Context<Self>) -> Length {
        if let Some((length, _)) = self.lengths.get(path) {
            return length.clone();
        }
        let counting = (Length::Counting, None);
        self.lengths.insert(path.to_owned(), counting);
        let path = path.to_owned();
        cx.spawn(async move |this, cx| {
            let counted = path.clone();
            let (stamp, found) = cx
                .background_executor()
                .spawn(async move { (stamp(&counted), duration(&counted)) })
                .await;
            let length = found.map_or_else(Length::Broken, Length::Known);
            this.update(cx, |this, cx| {
                this.lengths.insert(path, (length, stamp));
                cx.notify();
            })
            .ok();
        })
        .detach();
        Length::Counting
    }

    /// Abrir uma nota dá outra chance ao arquivo que não abriu.
    fn retry(&mut self) {
        self.lengths
            .retain(|_, (length, _)| !matches!(length, Length::Broken(_)));
    }

    /// Algo mudou no vault: esquece a duração dos arquivos trocados.
    fn recheck(&mut self, cx: &mut Context<Self>) {
        let known: Vec<(PathBuf, Stamp)> = self
            .lengths
            .iter()
            .filter(|(_, (length, _))| !matches!(length, Length::Counting))
            .map(|(path, (_, stamp))| (path.clone(), *stamp))
            .collect();
        if known.is_empty() {
            return;
        }
        self.checking = Some(cx.spawn(async move |this, cx| {
            let changed: Vec<PathBuf> = cx
                .background_executor()
                .spawn(async move {
                    let changed = known.into_iter().filter(|(path, old)| stamp(path) != *old);
                    changed.map(|(path, _)| path).collect()
                })
                .await;
            this.update(cx, |this, cx| {
                for path in &changed {
                    this.lengths.remove(path);
                    // Parado, o tocador ainda diria a duração de antes.
                    if this.playback_of(path).is_some_and(|now| !now.playing) {
                        this.stop(cx);
                    }
                }
                if !changed.is_empty() {
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Pausa o que estiver tocando.
    pub(crate) fn pause(&mut self, cx: &mut Context<Self>) {
        if let (Some(current), Some(player)) = (&mut self.current, &self.player) {
            player.pause();
            current.playback.playing = false;
            current.part = None;
            cx.notify();
        }
    }

    /// Toca só o trecho `range` de `path`.
    pub(crate) fn play_part(
        &mut self,
        owner: Owner,
        path: &Path,
        range: Stretch,
        cx: &mut Context<Self>,
    ) {
        self.seek(owner, path, range.0, cx);
        if let Some((current, player)) = self.current_of(path) {
            if !current.playback.playing {
                player.resume();
                current.playback.playing = true;
            }
            let entered = false;
            current.part = Some(Part { range, entered });
        }
    }

    /// O trecho de `path` que está tocando sozinho.
    pub(crate) fn part_of(&self, path: &Path) -> Option<Stretch> {
        let current = self.current.as_ref()?;
        let playing = current.playback.playing && current.playback.path == path;
        let part = current.part.as_ref().filter(|_| playing)?;
        Some(part.range)
    }

    /// Cala o trecho que toca sozinho, se há um.
    pub(crate) fn end_part(&mut self, cx: &mut Context<Self>) {
        if self.current.as_ref().is_some_and(|now| now.part.is_some()) {
            self.pause(cx);
        }
    }

    /// Toca ou pausa `path`.
    pub(crate) fn toggle(&mut self, owner: Owner, path: &Path, cx: &mut Context<Self>) {
        let Some((current, player)) = self.current_of(path) else {
            self.play(owner, path, Duration::ZERO, cx);
            return;
        };
        current.owner = owner;
        if current.playback.playing {
            player.pause();
        } else {
            player.resume();
        }
        current.playback.playing = !current.playback.playing;
        current.part = None;
        cx.notify();
    }

    /// Pula para `to`; o que não está no tocador começa a tocar dali.
    pub(crate) fn seek(&mut self, owner: Owner, path: &Path, to: Duration, cx: &mut Context<Self>) {
        let Some((current, player)) = self.current_of(path) else {
            self.play(owner, path, to, cx);
            return;
        };
        player.seek(to);
        current.owner = owner;
        current.playback.position = to;
        current.part = None;
        cx.notify();
    }

    /// Pula a partir de onde está agora, e não de onde o último desenho viu.
    pub(crate) fn seek_from_here(
        &mut self,
        owner: Owner,
        path: &Path,
        to: impl FnOnce(Duration) -> Duration,
        cx: &mut Context<Self>,
    ) {
        let now = self.playback_of(path);
        let at = now.map_or(Duration::ZERO, |now| now.position);
        self.seek(owner, path, to(at), cx);
    }

    fn current_of(&mut self, path: &Path) -> Option<(&mut Current, &Player)> {
        let current = self.current.as_mut()?;
        let player = self.player.as_ref()?;
        (current.playback.path == path).then_some((current, player))
    }

    fn play(&mut self, owner: Owner, path: &Path, from: Duration, cx: &mut Context<Self>) {
        if self.player.is_none() {
            let Some(output) = output(cx) else {
                return;
            };
            match Player::new(output) {
                Ok(player) => self.player = Some(player),
                Err(error) => self.failure = Some(error.to_string()),
            }
        }
        if let Some(player) = &self.player {
            player.set_speed(app::settings(cx).audio.speed);
            player.play_from(path.to_owned(), from);
            let duration = match self.lengths.get(path) {
                Some((Length::Known(duration), _)) => Some(*duration),
                _ => None,
            };
            let playback = Playback {
                path: path.to_owned(),
                playing: true,
                position: from,
                duration,
                error: None,
            };
            self.current = Some(Current {
                owner,
                playback,
                part: None,
            });
            self.watch = Some(Self::follow_player(cx));
        }
        cx.notify();
    }

    /// Guarda a velocidade, que vale para todos os áudios.
    pub(crate) fn set_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        app::update_settings(cx, |settings| settings.audio.speed = speed);
        if let Some(player) = &self.player {
            player.set_speed(speed);
        }
        cx.notify();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        if self.current.take().is_none() {
            return;
        }
        // Em pausa, o tocador já não segura o arquivo nem a saída.
        if let Some(player) = &self.player {
            player.pause();
        }
        cx.notify();
    }

    fn stop_if(&mut self, gone: impl Fn(Owner) -> bool, cx: &mut Context<Self>) {
        if self.current.as_ref().is_some_and(|c| gone(c.owner)) {
            self.stop(cx);
        }
    }

    fn tab_replaced(&mut self, window: EntityId, from: u64, to: u64) {
        if let Some(current) = &mut self.current
            && current.owner == (Owner { window, tab: from })
        {
            current.owner.tab = to;
        }
    }

    /// Fechar a janela fecha as abas dela.
    fn follow_window(&mut self, window: &Entity<Workspace>, cx: &mut Context<Self>) {
        let id = window.entity_id();
        self.windows.entry(id).or_insert_with(|| {
            cx.observe_release(window, move |this, _, cx| {
                this.windows.remove(&id);
                this.stop_if(|owner| owner.window == id, cx);
            })
        });
    }

    /// O tocador é de outra thread: em vez de ele acordar a interface, ela
    /// pergunta. Também percebe o arquivo apagado, esteja a nota na tela ou não.
    fn follow_player(cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            let Ok(Some(updates)) =
                this.update(cx, |this, _| this.player.as_ref().map(Player::playback))
            else {
                return;
            };
            let mut unchecked = Duration::ZERO;
            loop {
                let Ok(Some((path, playing))) = this.update(cx, |this, _| {
                    let playback = this.playback()?;
                    Some((playback.path.clone(), playback.playing))
                }) else {
                    return;
                };
                let wait = if playing { TICK } else { CHECK };
                cx.background_executor().timer(wait).await;
                unchecked += wait;
                let mut gone = false;
                if unchecked >= CHECK {
                    unchecked = Duration::ZERO;
                    let file = path.clone();
                    gone = cx
                        .background_executor()
                        .spawn(async move { !file.is_file() })
                        .await;
                }
                let told = this.update(cx, |this, cx| {
                    while let Ok(update) = updates.try_recv() {
                        this.heard(update, cx);
                    }
                    if gone && this.playback_of(&path).is_some() {
                        this.lengths.remove(&path);
                        this.stop(cx);
                    }
                });
                if told.is_err() {
                    return;
                }
            }
        })
    }

    fn heard(&mut self, update: Playback, cx: &mut Context<Self>) {
        let Some(current) = &mut self.current else {
            return;
        };
        // O aviso atrasado de um áudio que já saiu não vale.
        if current.playback.path != update.path {
            return;
        }
        let learned = match (&update.error, update.duration) {
            (Some(PlayError::Output(error)), _) => {
                self.failure = Some(error.clone());
                None
            }
            (Some(error), _) => Some(Length::Broken(error.clone())),
            (None, duration) => duration.map(Length::Known),
        };
        if let (Some(learned), Some((length, _))) = (learned, self.lengths.get_mut(&update.path)) {
            *length = learned;
        }
        // A tela só mostra segundos: entre um e outro nada muda.
        let shown = |p: &Playback| (p.playing, p.position.as_secs(), p.duration, p.error.clone());
        let changed = shown(&current.playback) != shown(&update);
        let ended = current.part_ends(update.position);
        current.playback = update;
        if ended {
            self.pause(cx);
        } else if changed {
            cx.notify();
        }
    }

    pub(crate) fn take_failure(&mut self) -> Option<String> {
        self.failure.take()
    }
}

/// Os áudios de uma janela.
pub struct Embeds {
    playing: Entity<NowPlaying>,
    vault: Entity<VaultModel>,
    workspace: WeakEntity<Workspace>,
    /// O rodapé de um tocador muda a altura dele na nota.
    transcriptions: Option<Subscription>,
}

impl Embeds {
    fn window(&self) -> EntityId {
        self.workspace.entity_id()
    }

    /// Acompanha a fila de transcrições, que pode nascer depois da janela.
    fn follow_queue(&mut self, cx: &mut Context<Self>) {
        self.transcriptions =
            Desk::opened(cx).map(|desk| cx.observe(&desk.queue, |_, _, cx| cx.notify()));
    }

    /// Quem desenha os áudios da aba `tab`.
    fn renderer(embeds: &Entity<Self>, tab: u64) -> EmbedRenderer {
        let embeds = embeds.clone();
        Rc::new(move |file: &EmbedFile, _: &mut Window, cx: &mut App| {
            let embeds = embeds.read(cx);
            let fs = embeds.vault.read(cx).fs.as_ref();
            let found = file.path.as_ref().zip(fs);
            let path = found.and_then(|(path, fs)| fs.absolute(path).ok());
            let owner = Owner {
                window: embeds.window(),
                tab,
            };
            let spot = file.path.clone().zip(file.ends).map(|(file, ends)| Spot {
                workspace: embeds.workspace.clone(),
                tab,
                file,
                ends,
            });
            view::audio(embeds.playing.clone(), owner, path, spot, file)
        })
    }
}

pub fn register(cx: &mut Registrar) {
    register_blocks(cx, |context: &BlockContext, cx| {
        let playing = NowPlaying::shared(cx);
        if let Some(window) = context.panel.workspace.upgrade() {
            playing.update(cx, |playing, cx| playing.follow_window(&window, cx));
        }
        Box::new(Host(cx.new(|cx| {
            cx.observe(&playing, |_, _, cx| cx.notify()).detach();
            // O vigia do vault passa pelo índice.
            cx.observe(&context.panel.index, |this: &mut Embeds, _, cx| {
                this.playing.update(cx, |playing, cx| playing.recheck(cx));
            })
            .detach();
            cx.observe_global::<Desk>(Embeds::follow_queue).detach();
            let mut embeds = Embeds {
                playing,
                vault: context.panel.vault.clone(),
                workspace: context.panel.workspace.clone(),
                transcriptions: None,
            };
            embeds.follow_queue(cx);
            embeds
        })))
    });
}

struct Host(Entity<Embeds>);

impl BlockHost for Host {
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        let playing = self.0.read(cx).playing.clone();
        playing.update(cx, |playing, _| playing.retry());
        let renderer = Embeds::renderer(&self.0, tab);
        editor.update(cx, |editor, cx| {
            for extension in self.extensions() {
                editor.set_embed_renderer(extension, renderer.clone());
            }
            cx.observe(&self.0, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn extensions(&self) -> &'static [&'static str] {
        &EXTENSIONS
    }

    fn keep_tabs(&self, tabs: &[u64], cx: &mut App) {
        let embeds = self.0.read(cx);
        let (window, playing) = (embeds.window(), embeds.playing.clone());
        playing.update(cx, |playing, cx| {
            let closed = |owner: Owner| owner.window == window && !tabs.contains(&owner.tab);
            playing.stop_if(closed, cx);
        });
    }

    fn tab_replaced(&self, from: u64, to: u64, cx: &mut App) {
        let embeds = self.0.read(cx);
        let (window, playing) = (embeds.window(), embeds.playing.clone());
        playing.update(cx, |playing, _| playing.tab_replaced(window, from, to));
    }

    /// O HTML exportado leva só o nome do arquivo.
    fn exporters<'a>(&self, _: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        Vec::new()
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
