//! A fila de transcrições e os modelos, com quem transcreve e quem entrega os
//! modelos de mentira: em que ordem começam, e onde o texto entra na nota.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gpui_kit::{App, Context, Entity, Global, TestAppContext};
use scriba_app::app;
use scriba_plugin_audio::testing::{Counter, Dictated, Shelf, Typist, models};
use scriba_plugin_audio::transcribe::{
    Desk as Shared, DownloadError, Event, Failure, Library, Model, Outcome, Queue, Request, Stage,
    State, Store, Ticket, Tools, install_transcriber,
};
use scriba_shell::plugins::turn_off;
use scriba_shell::testing::*;
use tempfile::TempDir;

use super::{Rig, rig as player_rig};

const NOTE: &str = "# Nota\n\n![[a.wav]]\n\n![[c.wav]]\n\nfim\n";

/// Os avisos do fim de cada transcrição.
#[derive(Default)]
struct Told(Vec<String>);

impl Global for Told {}

fn tell(ticket: &Ticket, outcome: Outcome, cx: &mut App) {
    let file = &ticket.request.file;
    let told = match outcome {
        Outcome::Placed(attached) => format!("{file} em {}", attached.note),
        Outcome::Silent => format!("{file} sem fala"),
        Outcome::Refused(_, text) => format!("{file} recusado: {text}"),
    };
    cx.default_global::<Told>().0.push(told);
}

struct Desk<'a> {
    rig: Rig<'a>,
    queue: Entity<Queue>,
    library: Entity<Library>,
    models: &'static [Model; 2],
    shelf: Arc<Shelf>,
    typist: Arc<Typist>,
    _folder: TempDir,
}

/// Com `a.md` aberta e nenhum modelo baixado.
fn bare<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    let rig = player_rig(cx, NOTE);
    let folder = tempfile::tempdir().unwrap();
    let (shelf, typist) = (Arc::<Shelf>::default(), Arc::<Typist>::default());
    let models = models();
    let store = Store {
        folder: folder.path().to_owned(),
        source: Arc::new(Counter(shelf.clone())),
        free: |_| None,
        silence: Duration::from_secs(60),
    };
    let tools = Tools {
        store,
        models,
        transcriber: typist.clone(),
        able: true,
        free_memory: || None,
    };
    let Shared { library, queue, .. } = rig.cx.update(|_, cx| {
        cx.set_global(Told::default());
        install_transcriber(tools, cx);
        Shared::shared(tell, cx).expect("instalado")
    });
    Desk {
        rig,
        queue,
        library,
        models,
        shelf,
        typist,
        _folder: folder,
    }
}

/// Com o modelo recomendado pronto.
fn desk<'a>(cx: &'a mut TestAppContext) -> Desk<'a> {
    let mut desk = bare(cx);
    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    let light = &desk.models[0];
    desk.download(light);
    desk.becomes(light, State::Ready);
    desk
}

impl Desk<'_> {
    fn download(&mut self, model: &'static Model) {
        let library = self.library.clone();
        let start = |library: &mut Library, cx: &mut Context<Library>| library.download(model, cx);
        self.rig.cx.update(|_, cx| library.update(cx, start));
    }

    fn state(&mut self, model: &Model) -> State {
        let library = self.library.clone();
        self.rig.cx.update(|_, cx| library.read(cx).state(model))
    }

    fn becomes(&mut self, model: &'static Model, wanted: State) {
        let library = self.library.clone();
        self.rig.until(&format!("{wanted:?}"), |rig| {
            rig.cx.update(|_, cx| library.read(cx).state(model)) == wanted
        });
    }

    /// Pede a transcrição de `file`, embutido na nota em foco.
    fn ask(&mut self, file: &str) {
        let (shell, queue) = (self.rig.shell.clone(), self.queue.clone());
        on_shell(&shell, self.rig.cx, |shell, window, cx| {
            let tab = shell.active_tab_id().unwrap();
            let embed = format!("![[{file}]]");
            let ends = shell.active_text().unwrap().find(&embed).unwrap() + embed.len();
            let place = (&vault_path(file), ends);
            let request = Request::new(shell, tab, place, window, cx).unwrap();
            queue.update(cx, |queue, cx| queue.push(request, cx));
        });
    }

    /// Muda o pedido de `a.wav`.
    fn change(&mut self, change: impl FnOnce(&mut Queue, &Path, &mut Context<Queue>)) {
        let (queue, audio) = (self.queue.clone(), self.audio("a.wav"));
        self.rig
            .cx
            .update(|_, cx| queue.update(cx, |queue, cx| change(queue, &audio, cx)));
        settle(self.rig.cx);
    }

    /// O caminho como o app o conhece.
    fn audio(&mut self, file: &str) -> PathBuf {
        let (shell, file) = (self.rig.shell.clone(), vault_path(file));
        self.rig.cx.update(|_, cx| {
            let fs = shell.read(cx).fs(cx).unwrap();
            fs.absolute(&file).unwrap()
        })
    }

    /// A fase, o que já saiu e a porcentagem de `file`.
    fn ticket(&mut self, file: &str) -> Option<(Stage, String, u8)> {
        let (queue, audio) = (self.queue.clone(), self.audio(file));
        self.rig.cx.update(|_, cx| {
            let ticket = queue.read(cx).of(&audio)?;
            Some((ticket.stage.clone(), ticket.text.clone(), ticket.percent()))
        })
    }

    /// A transcrição número `n` já começou.
    fn started(&mut self, n: usize) -> Dictated {
        let typist = self.typist.clone();
        self.rig.until("começar", |_| typist.started().len() >= n);
        assert_eq!(typist.started().len(), n);
        typist.started().swap_remove(n - 1)
    }

    fn told(&mut self) -> Vec<String> {
        settle(self.rig.cx);
        self.rig.cx.update(|_, cx| cx.global::<Told>().0.clone())
    }

    /// O texto da nota em foco, salvo ou não.
    fn text(&mut self) -> String {
        let shell = self.rig.shell.read_with(self.rig.cx, |shell, _| {
            shell.active_text().map(str::to_owned)
        });
        shell.expect("nota em foco")
    }

    fn on_disk(&self, note: &str) -> String {
        content(&self.rig.dir, note)
    }
}

/// Ouve o áudio inteiro, de 20 s, em dois blocos.
fn dictate(typing: &Dictated) {
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    typing.hears("Segunda.", 20);
    typing.say(Event::Done);
}

const WRITTEN: &str = "![[a.wav]]\n\nPrimeira frase.\n\nSegunda.\n\n![[c.wav]]";

#[gpui_kit::test]
fn the_text_enters_below_its_audio_in_one_edit(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    assert!(typing.is_alive());
    assert_eq!(desk.ticket("a.wav").unwrap().0, Stage::Loading);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    settle(desk.rig.cx);
    let halfway = (Stage::Hearing, "Primeira frase.".to_owned(), 50);
    assert_eq!(desk.ticket("a.wav"), Some(halfway));
    // Quem escreve enquanto isso não é interrompido.
    keys(desk.rig.cx, "ctrl-end");
    type_text(desk.rig.cx, "mais");

    typing.hears("Segunda.", 20);
    typing.say(Event::Done);
    settle(desk.rig.cx);
    let written = NOTE.replace("![[a.wav]]\n\n![[c.wav]]", WRITTEN);
    assert_eq!(desk.on_disk("a.md"), format!("{written}mais"));
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    assert_eq!(desk.ticket("a.wav"), None);
    assert!(!typing.is_alive());

    // O cursor seguiu no fim, e um Ctrl+Z tira o texto inteiro.
    type_text(desk.rig.cx, "!");
    assert_eq!(desk.text(), format!("{written}mais!"));
    keys(desk.rig.cx, "ctrl-z");
    keys(desk.rig.cx, "ctrl-z");
    assert_eq!(desk.text(), format!("{NOTE}mais"));
}

#[gpui_kit::test]
fn the_text_finds_a_note_that_was_closed_or_renamed(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    let shell = desk.rig.shell.clone();
    rename(&shell, desk.rig.cx, "a.md", "z", false);
    dictate(&typing);
    assert_eq!(desk.told(), ["a.wav em z.md"]);
    assert!(desk.on_disk("z.md").contains(WRITTEN));

    desk.ask("c.wav");
    let typing = desk.started(2);
    open_note(&shell, desk.rig.cx, "b.md");
    keys(desk.rig.cx, "ctrl-shift-tab");
    keys(desk.rig.cx, "ctrl-w");
    dictate(&typing);
    assert_eq!(desk.told().last().unwrap(), "c.wav em z.md");
    let below = "![[c.wav]]\n\nPrimeira frase.\n\nSegunda.\n\nfim\n";
    assert!(desk.on_disk("z.md").ends_with(below));
}

#[gpui_kit::test]
fn a_note_that_is_gone_hands_the_text_back(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    let shell = desk.rig.shell.clone();
    open_note(&shell, desk.rig.cx, "b.md");
    std::fs::remove_file(desk.rig.dir.path().join("a.md")).unwrap();
    dictate(&typing);
    assert_eq!(desk.told(), ["a.wav recusado: Primeira frase.\n\nSegunda."]);
    assert!(!desk.rig.dir.path().join("a.md").exists());
}

#[gpui_kit::test]
fn one_at_a_time_and_an_audio_without_speech_changes_nothing(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    for file in ["a.wav", "c.wav", "a.wav"] {
        desk.ask(file);
    }
    let first = desk.started(1);
    assert_eq!(desk.ticket("c.wav").unwrap().0, Stage::Waiting);
    let queue = desk.queue.clone();
    assert_eq!(desk.rig.cx.update(|_, cx| queue.read(cx).waiting()), 1);
    first.say(Event::Loaded(Duration::from_secs(20)));
    first.hears("", 20);
    first.say(Event::Done);

    let second = desk.started(2);
    assert_eq!(second.job.audio, desk.audio("c.wav"));
    assert_eq!(desk.told(), ["a.wav sem fala"]);
    assert_eq!(desk.on_disk("a.md"), NOTE);
}

#[gpui_kit::test]
fn cancelling_keeps_what_was_heard_until_the_answer(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    desk.ask("c.wav");
    let typing = desk.started(1);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    settle(desk.rig.cx);
    desk.change(|queue, audio, cx| queue.cancel(audio, cx));
    assert!(!typing.is_alive());
    // O que ainda chegar do processo encerrado não conta.
    typing.hears("Tarde.", 20);
    let stopped = (Stage::Stopped(None), "Primeira frase.".to_owned(), 50);
    let next = desk.started(2);
    assert_eq!(desk.ticket("a.wav"), Some(stopped));
    assert_eq!(desk.on_disk("a.md"), NOTE);

    // Cancelar sem nada ouvido não deixa nada para responder.
    let queue = desk.queue.clone();
    let audio = desk.audio("c.wav");
    desk.rig
        .cx
        .update(|_, cx| queue.update(cx, |queue, cx| queue.cancel(&audio, cx)));
    settle(desk.rig.cx);
    assert!(!next.is_alive());
    assert_eq!(desk.ticket("c.wav"), None);

    desk.change(|queue, audio, cx| queue.keep(audio, cx));
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    let kept = "![[a.wav]]\n\nPrimeira frase.\n\n![[c.wav]]";
    assert!(desk.on_disk("a.md").contains(kept));
}

#[gpui_kit::test]
fn a_failure_waits_for_the_person_and_starts_over(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    typing.say(Event::Loaded(Duration::from_secs(20)));
    typing.hears("Primeira frase.", 10);
    typing.say(Event::Failed(Failure::Lost));
    settle(desk.rig.cx);
    let stage = Stage::Stopped(Some(Failure::Lost));
    let stopped = (stage, "Primeira frase.".to_owned(), 50);
    assert_eq!(desk.ticket("a.wav"), Some(stopped));

    desk.change(|queue, audio, cx| queue.retry(audio, cx));
    dictate(&desk.started(2));
    assert_eq!(desk.told(), ["a.wav em a.md"]);
    assert!(desk.on_disk("a.md").contains(WRITTEN));
}

#[gpui_kit::test]
fn the_request_waits_for_the_model_and_follows_the_choices(cx: &mut TestAppContext) {
    let mut desk = bare(cx);
    desk.rig.cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            let transcription = &mut settings.audio.transcription;
            transcription.model = Some("precise".to_owned());
            transcription.language = Some("es".to_owned());
            transcription.clean = true;
        });
    });
    desk.ask("a.wav");
    assert_eq!(desk.ticket("a.wav").unwrap().0, Stage::Waiting);
    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    let precise = &desk.models[1];
    desk.download(precise);
    let typing = desk.started(1);
    assert_eq!(desk.state(precise), State::Ready);
    let library = desk.library.clone();
    let file = desk.rig.cx.update(|_, cx| library.read(cx).file(precise));
    assert_eq!(Some(typing.job.model), file);
    assert_eq!(typing.job.language, "es");
    assert!(typing.job.clean);
}

#[gpui_kit::test]
fn an_unknown_choice_falls_back_to_the_light_model_and_the_app_language(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.rig.cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            let transcription = &mut settings.audio.transcription;
            transcription.model = Some("huge".to_owned());
            transcription.language = Some("xx".to_owned());
        });
    });
    desk.ask("a.wav");
    let typing = desk.started(1);
    assert_eq!(typing.job.language, "pt");
    assert!(!typing.job.clean);
}

#[gpui_kit::test]
fn a_download_stops_goes_on_and_can_be_erased(cx: &mut TestAppContext) {
    let mut desk = bare(cx);
    let light = &desk.models[0];
    assert_eq!(desk.state(light), State::Missing { received: 0 });
    desk.shelf.allowed.store(2_000_000, Ordering::SeqCst);
    desk.download(light);
    desk.becomes(
        light,
        State::Downloading {
            received: 2_000_000,
        },
    );
    let library = desk.library.clone();
    desk.rig.cx.update(|_, cx| library.read(cx).cancel(light));
    let half = State::Missing {
        received: 2_000_000,
    };
    desk.becomes(light, half);

    desk.shelf.broken.store(true, Ordering::SeqCst);
    desk.download(light);
    desk.becomes(light, State::Failed(DownloadError::Interrupted));
    desk.shelf.allowed.store(usize::MAX, Ordering::SeqCst);
    desk.download(light);
    desk.becomes(light, State::Ready);

    let erase = |library: &mut Library, cx: &mut Context<Library>| library.remove(light, cx);
    let erased = desk.rig.cx.update(|_, cx| library.update(cx, erase));
    assert!(erased.is_ok());
    assert_eq!(desk.state(light), State::Missing { received: 0 });
}

#[gpui_kit::test]
fn keeping_all_places_what_was_heard_of_each_one(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let first = desk.started(1);
    first.say(Event::Loaded(Duration::from_secs(20)));
    first.hears("Primeira frase.", 10);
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
fn turning_the_plugin_off_ends_the_transcription_and_the_download(cx: &mut TestAppContext) {
    let mut desk = desk(cx);
    desk.ask("a.wav");
    let typing = desk.started(1);
    desk.shelf.allowed.store(1_000_000, Ordering::SeqCst);
    let precise = &desk.models[1];
    desk.download(precise);
    let received = 1_000_000;
    desk.becomes(precise, State::Downloading { received });

    desk.rig.cx.update(|_, cx| turn_off(cx, "audio"));
    settle(desk.rig.cx);
    assert!(!typing.is_alive());
    assert_eq!(desk.ticket("a.wav"), None);
    desk.becomes(precise, State::Missing { received });
}
