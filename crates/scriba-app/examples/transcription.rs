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
//! `done`, `later` (acaba em 8 s), `fails-later`, `low-memory`. Os "modelos"
//! ocupam 1,7 GB em `PASTA_DE_CONFIG/models`: apague a pasta depois.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_app::app;
use scriba_app::settings::Settings;
use scriba_app::workspace::Workspace;
use scriba_plugin_audio::testing::{Deck, Dictated, FakeOutput, Typist};
use scriba_plugin_audio::transcribe::{
    Body, Event, Failure, Job, LIGHT, MODELS, Model, PRECISE, Running, Source, Store, Tools,
    Transcriber, VOICES,
};
use scriba_plugin_audio::{duration, install, install_transcriber, tell};

/// O que já veio de um download, dos 335 MB do Leve.
const RECEIVED: u64 = 134_000_000;
const SPEECH: [&str; 2] = [
    "A capa vai ser em papel fosco, e o miolo em noventa gramas. O que falta é a data de \
     entrega, porque a gráfica está com muito pedido no fim do ano.",
    "Se a prova impressa chegar até sexta, dá para aprovar na segunda e receber tudo antes \
     do dia quinze. O frete fica por conta deles.",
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
        if self.scene == "loading" {
            return Ok(running);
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
        _ => MODELS
            .iter()
            .try_for_each(|model| file(model.file(folder), model.bytes)),
    }
}

fn tools(scene: &str, folder: PathBuf) -> Tools {
    let broken = scene == "interrupted";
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
    let arriving = match scene.as_str() {
        "downloading" | "interrupted" | "damaged" => Some(&MODELS[0]),
        "checking" | "no-space" => Some(&MODELS[1]),
        _ => None,
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            scriba_app::init(cx, Settings::load(&config), Some(config));
            install(Arc::new(FakeOutput(Arc::<Deck>::default())), cx);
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
