//! A janela de verdade com transcrições de mentira, para ver cada estado das
//! telas sem baixar nem rodar um modelo.
//!
//! ```text
//! cargo run -p scriba-app --example transcription -- PASTA_DO_VAULT PASTA_DE_CONFIG CENA
//! ```
//!
//! Cenas dos modelos: `missing`, `ready`, `downloading`, `checking`,
//! `interrupted`, `damaged`, `no-space`, `no-avx`. Com os modelos prontos, o que
//! acontece ao clicar em Transcrever: `loading`, `halfway`, `failing`, `silent`,
//! `done`, `later` (acaba em 8 s), `fails-later`, `low-memory`. Numa reunião, com
//! o modelo de vozes pronto: `voices`, `separating`, `meeting`, `meeting-later` e
//! `unseparated`; ou chegando: `voices-downloading` e `voices-interrupted`. Em
//! `mute`, o microfone que grava não dá som. Os "modelos" ocupam 1,8 GB em
//! `PASTA_DE_CONFIG/models`: apague a pasta depois.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_app::app;
use scriba_app::settings::Settings;
use scriba_app::workspace::Workspace;
use scriba_plugin_audio::testing::{
    COMPUTER_TONE, Deck, Dictated, FakeOutput, RATE, Typist, computer, microphone_at, sound,
};
use scriba_plugin_audio::transcribe::{
    Body, Event, Failure, Job, LIGHT, MODELS, Model, PRECISE, Running, Side, Source, Store, Tools,
    Transcriber, VOICES,
};
use scriba_plugin_audio::{duration, install, install_inputs, install_transcriber, tell};

/// O que já veio de um download, dos 335 MB do Leve.
const RECEIVED: u64 = 134_000_000;
const SPEECH: [&str; 2] = [
    "A capa vai ser em papel fosco, e o miolo em noventa gramas. O que falta é a data de \
     entrega, porque a gráfica está com muito pedido no fim do ano.",
    "Se a prova impressa chegar até sexta, dá para aprovar na segunda e receber tudo antes \
     do dia quinze. O frete fica por conta deles.",
];

/// O que já veio do modelo de vozes, dos 109 MB.
const VOICES_RECEIVED: u64 = 43_600_000;
/// Quem disse o quê numa reunião, com o segundo em que começou.
const TALK: [(Side, u64, &str); 6] = [
    (
        Side::Own,
        12,
        "Conseguiu olhar o relatório que eu mandei ontem?",
    ),
    (
        Side::Voice(1),
        15,
        "Olhei, falta só a parte de custos. A gráfica ficou de mandar o preço do papel fosco \
         até quinta.",
    ),
    (
        Side::Voice(2),
        24,
        "Eu termino essa parte hoje. Se o preço vier diferente, eu aviso no grupo.",
    ),
    (
        Side::Voice(1),
        33,
        "Então a prova impressa pode ficar para segunda. O miolo não muda, continua em noventa \
         gramas.",
    ),
    (Side::Own, 41, "Fechado."),
    (
        Side::Voice(3),
        43,
        "Só confirma o endereço da entrega, porque o depósito mudou no mês passado.",
    ),
];

/// Um servidor que não entrega mais nada: ou emudece, ou a conexão cai.
struct Stalled {
    broken: bool,
}

impl Source for Stalled {
    fn fetch(&self, _: &str, from: u64) -> io::Result<Body> {
        let broken = self.broken;
        let reader = Box::new(Self { broken });
        Ok(Body { from, reader })
    }
}

impl Read for Stalled {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.broken {
                return Err(io::ErrorKind::ConnectionReset.into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Conta de uma vez tudo o que a cena manda.
struct Actor {
    scene: String,
    typist: Typist,
}

impl Transcriber for Actor {
    fn start(&self, job: &Job) -> io::Result<Running> {
        let running = self.typist.start(job)?;
        let total = duration(&job.audio).unwrap_or_default();
        let typing = self.typist.started().pop().expect("acabou de começar");
        match self.scene.as_str() {
            "loading" => return Ok(running),
            "separating" => {
                typing.say(Event::Separating(total.mul_f32(0.401), total));
                return Ok(running);
            }
            "meeting" | "unseparated" => {
                talk(&typing, total, self.scene == "meeting");
                return Ok(running);
            }
            "meeting-later" => {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(8));
                    talk(&typing, total, true);
                });
                return Ok(running);
            }
            _ => {}
        }
        typing.say(Event::Loaded(total));
        if self.scene != "silent" {
            typing.say(Event::Text(SPEECH[0].into(), total.mul_f32(0.4)));
        }
        match self.scene.as_str() {
            "silent" => typing.say(Event::Done),
            "failing" => typing.say(Event::Failed(Failure::Lost)),
            "done" => finish(&typing, total),
            "later" | "fails-later" => {
                let fails = self.scene == "fails-later";
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(8));
                    match fails {
                        true => typing.say(Event::Failed(Failure::Lost)),
                        false => finish(&typing, total),
                    }
                });
            }
            _ => {}
        }
        Ok(running)
    }
}

fn finish(typing: &Dictated, total: Duration) {
    typing.say(Event::Text(SPEECH[1].into(), total));
    typing.say(Event::Done);
}

/// A reunião inteira; sem as vozes (`split`), os outros são um só.
fn talk(typing: &Dictated, total: Duration, split: bool) {
    if !split {
        typing.say(Event::Unseparated);
    }
    typing.say(Event::Loaded(total));
    for (side, from, text) in TALK {
        let side = match side {
            Side::Voice(_) if !split => Side::Others,
            side => side,
        };
        typing.hears_from(side, text, from, total.as_secs());
    }
    typing.say(Event::Done);
}

/// Um microfone mudo e um computador que toca, com o primeiro minuto de uma vez.
fn mute(cx: &mut App, folder: PathBuf) {
    const FRAMES: usize = 16_000;
    let (microphone, feed) = microphone_at(FRAMES as u32);
    let (computer, playing) = computer();
    install_inputs(microphone, computer, folder, cx);
    std::thread::spawn(move || {
        for second in 0..3600 {
            let from = second * RATE as usize;
            playing.push(sound(COMPUTER_TONE, from, RATE as usize));
            feed.push(vec![0.; 2 * FRAMES]);
            if second > 61 {
                std::thread::sleep(Duration::from_secs(1));
            }
        }
    });
}

fn file(path: PathBuf, bytes: u64) -> io::Result<()> {
    File::create(path)?.set_len(bytes)
}

/// Deixa em `folder` o que a cena já tem baixado.
fn prepare(scene: &str, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let part = |model: &Model| model.file(folder).with_extension("part");
    match scene {
        "missing" | "no-space" | "no-avx" => Ok(()),
        "downloading" | "interrupted" => file(part(&LIGHT), RECEIVED),
        "damaged" => file(part(&LIGHT), LIGHT.bytes),
        "checking" => file(part(&PRECISE), PRECISE.bytes),
        _ => {
            for model in &MODELS {
                file(model.file(folder), model.bytes)?;
            }
            match scene {
                "voices-downloading" | "voices-interrupted" => file(part(&VOICES), VOICES_RECEIVED),
                "voices" | "separating" | "meeting" | "meeting-later" | "unseparated" => {
                    file(VOICES.file(folder), VOICES.bytes)
                }
                _ => Ok(()),
            }
        }
    }
}

fn tools(scene: &str, folder: PathBuf) -> Tools {
    let broken = scene.ends_with("interrupted");
    Tools {
        store: Store {
            folder,
            source: Arc::new(Stalled { broken }),
            free: match scene {
                "no-space" => |_| Some(850_000_000),
                _ => |_| None,
            },
            silence: Duration::from_secs(3600),
        },
        models: &MODELS,
        voices: &VOICES,
        transcriber: Arc::new(Actor {
            scene: scene.to_owned(),
            typist: Typist::default(),
        }),
        able: scene != "no-avx",
        free_memory: match scene {
            "low-memory" => || Some(1_100_000_000),
            _ => || None,
        },
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [vault, config, scene] = arguments.as_slice() else {
        eprintln!("uso: transcription VAULT CONFIG CENA");
        return;
    };
    let (vault, config) = (PathBuf::from(vault), PathBuf::from(config));
    let folder = config.join("models");
    if let Err(error) = prepare(scene, &folder) {
        eprintln!("não foi possível preparar os modelos: {error}");
        return;
    }
    let tools = tools(scene, folder);
    let muted = (scene == "mute").then(|| config.join("recordings"));
    let arriving = match scene.as_str() {
        "downloading" | "interrupted" | "damaged" => Some(&MODELS[0]),
        "checking" | "no-space" => Some(&MODELS[1]),
        "voices-downloading" | "voices-interrupted" => Some(&VOICES),
        _ => None,
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            scriba_app::init(cx, Settings::load(&config), Some(config));
            install(Arc::new(FakeOutput(Arc::<Deck>::default())), cx);
            if let Some(folder) = muted {
                mute(cx, folder);
            }
            let desk = install_transcriber(tools, tell, cx);
            if let Some(model) = arriving {
                desk.library
                    .update(cx, |library, cx| library.download(model, cx));
            }
            cx.set_app_identity("app.scriba.Example", "Scriba (exemplo)");
            let options = WindowOptions {
                focus: !app::no_focus(),
                ..gpui_kit::component::TitleBar::window_options()
            };
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                if app::no_focus() {
                    scriba_app::views::park_offscreen(window);
                }
                cx.new(|cx| {
                    let mut workspace = Workspace::new(window, cx);
                    workspace.open_external(&vault, window, cx);
                    workspace
                })
            });
            cx.spawn(async move |cx| {
                if let Err(error) = opened.await {
                    eprintln!("não foi possível abrir a janela: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}
