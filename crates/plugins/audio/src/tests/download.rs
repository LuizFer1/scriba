use std::collections::VecDeque;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::transcribe::{Body, DownloadError, Model, Source, Step, Store};

/// O arquivo do autor, grande o bastante para vir em vários pedaços.
fn original() -> Vec<u8> {
    (0..300_000u32).map(|n| (n % 251) as u8).collect()
}

fn model(bytes: &[u8]) -> &'static Model {
    Box::leak(Box::new(crate::testing::model("test", bytes)))
}

/// Como o servidor responde a um pedido.
enum Answer {
    /// Do ponto pedido até o fim.
    Rest,
    /// Do ponto pedido, caindo depois de tantos bytes.
    Cut(usize),
    /// Do começo, sem saber continuar.
    Start,
    /// Mais do que o arquivo tem.
    TooMuch,
    /// Aceita e não manda nada.
    Mute,
    Refused,
}

struct Server {
    bytes: Vec<u8>,
    answers: Mutex<VecDeque<Answer>>,
    asked: Mutex<Vec<u64>>,
}

struct Never;

impl Read for Never {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        loop {
            std::thread::park();
        }
    }
}

struct Falls;

impl Read for Falls {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        Err(io::ErrorKind::ConnectionReset.into())
    }
}

impl Source for Server {
    fn fetch(&self, _: &str, from: u64) -> io::Result<Body> {
        self.asked.lock().unwrap().push(from);
        let rest = self.bytes[from as usize..].to_vec();
        let answer = self.answers.lock().unwrap().pop_front().unwrap();
        let (from, reader): (_, Box<dyn Read + Send>) = match answer {
            Answer::Rest => (from, Box::new(io::Cursor::new(rest))),
            Answer::Cut(at) => (
                from,
                Box::new(io::Cursor::new(rest[..at].to_vec()).chain(Falls)),
            ),
            Answer::Start => (0, Box::new(io::Cursor::new(self.bytes.clone()))),
            Answer::TooMuch => (from, Box::new(io::Cursor::new([rest, vec![0; 9]].concat()))),
            Answer::Mute => (from, Box::new(Never)),
            Answer::Refused => return Err(io::ErrorKind::ConnectionRefused.into()),
        };
        Ok(Body { from, reader })
    }
}

fn store(
    folder: &Path,
    bytes: &[u8],
    answers: impl Into<VecDeque<Answer>>,
) -> (Store, Arc<Server>) {
    let server = Arc::new(Server {
        bytes: bytes.to_vec(),
        answers: Mutex::new(answers.into()),
        asked: Mutex::default(),
    });
    let store = Store {
        folder: folder.join("models"),
        source: server.clone(),
        free: |_| Some(u64::MAX),
        silence: Duration::from_secs(60),
    };
    (store, server)
}

fn download(store: &Store, model: &'static Model) -> (Result<(), DownloadError>, Vec<Step>) {
    let mut steps = Vec::new();
    let done = store.download(model, &AtomicBool::new(false), &mut |step| steps.push(step));
    (done, steps)
}

#[test]
fn downloads_checks_and_removes() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (store, _) = store(home.path(), &bytes, [Answer::Rest]);
    assert!(!model.is_ready(&store.folder));

    let (done, steps) = download(&store, model);
    assert_eq!(done, Ok(()));
    assert_eq!(steps.first(), Some(&Step::Received(0)));
    assert_eq!(steps[steps.len() - 2], Step::Received(300_000));
    assert_eq!(steps.last(), Some(&Step::Checking));
    assert!(model.is_ready(&store.folder));
    assert_eq!(fs::read(model.file(&store.folder)).unwrap(), bytes);
    assert_eq!(
        fs::read_dir(&store.folder).unwrap().count(),
        1,
        "sem sobras"
    );

    // Pronto, não pede de novo: o servidor não tem outra resposta.
    assert_eq!(download(&store, model).0, Ok(()));
    model.remove(&store.folder).unwrap();
    assert_eq!(fs::read_dir(&store.folder).unwrap().count(), 0);
    model.remove(&store.folder).unwrap();
}

#[test]
fn continues_from_where_the_connection_fell() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let answers = [Answer::Cut(100_000), Answer::Refused, Answer::Rest];
    let (store, server) = store(home.path(), &bytes, answers);
    for _ in 0..2 {
        assert_eq!(download(&store, model).0, Err(DownloadError::Interrupted));
        assert_eq!(model.received(&store.folder), 100_000);
    }
    assert_eq!(download(&store, model).0, Ok(()));
    assert_eq!(*server.asked.lock().unwrap(), [0, 100_000, 100_000]);
    assert_eq!(fs::read(model.file(&store.folder)).unwrap(), bytes);
}

#[test]
fn starts_over_when_the_server_cannot_continue() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (store, _) = store(home.path(), &bytes, [Answer::Cut(100_000), Answer::Start]);
    assert_eq!(download(&store, model).0, Err(DownloadError::Interrupted));
    assert_eq!(download(&store, model).0, Ok(()));
    assert_eq!(fs::read(model.file(&store.folder)).unwrap(), bytes);
}

#[test]
fn throws_away_a_file_that_is_not_the_original() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let mut other = bytes.clone();
    other[7] ^= 1;
    let (wrong, _) = store(home.path(), &other, [Answer::Rest, Answer::TooMuch]);
    for _ in 0..2 {
        assert_eq!(download(&wrong, model).0, Err(DownloadError::Damaged));
        assert_eq!(model.received(&wrong.folder), 0);
        assert!(!model.is_ready(&wrong.folder));
    }
    // Um pedaço de outro arquivo só se descobre no fim, e também sai.
    let (half, _) = store(home.path(), &bytes, [Answer::Cut(100_000)]);
    assert_eq!(download(&half, model).0, Err(DownloadError::Interrupted));
    let (wrong, _) = store(home.path(), &vec![0; bytes.len()], [Answer::Rest]);
    assert_eq!(download(&wrong, model).0, Err(DownloadError::Damaged));
    assert_eq!(model.received(&wrong.folder), 0);
}

#[test]
fn a_leftover_bigger_than_the_model_is_not_continued() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (store, server) = store(home.path(), &bytes, [Answer::Rest]);
    fs::create_dir_all(&store.folder).unwrap();
    let part = model.file(&store.folder).with_extension("part");
    fs::write(part, vec![1; bytes.len() + 1]).unwrap();
    assert_eq!(download(&store, model).0, Ok(()));
    assert_eq!(*server.asked.lock().unwrap(), [0]);
}

#[test]
fn says_how_much_space_is_missing() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (mut store, server) = store(home.path(), &bytes, []);
    store.free = |_| Some(1000);
    let Err(DownloadError::NoSpace { missing }) = download(&store, model).0 else {
        panic!("deveria faltar espaço");
    };
    assert_eq!(missing, 300_000 + (64 << 20) - 1000);
    assert!(server.asked.lock().unwrap().is_empty(), "nem começa");
}

#[test]
fn stops_when_asked_even_with_a_mute_server() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (store, _) = store(home.path(), &bytes, [Answer::Cut(100_000), Answer::Mute]);
    assert_eq!(download(&store, model).0, Err(DownloadError::Interrupted));
    let stop = AtomicBool::new(false);
    let done = store.download(model, &stop, &mut |_| stop.store(true, Ordering::Relaxed));
    assert_eq!(done, Err(DownloadError::Stopped));
    assert_eq!(model.received(&store.folder), 100_000, "guarda o que veio");
}

#[test]
fn gives_up_on_a_server_that_goes_silent() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (mut store, _) = store(home.path(), &bytes, [Answer::Mute]);
    store.silence = Duration::from_millis(300);
    assert_eq!(download(&store, model).0, Err(DownloadError::Interrupted));
}

#[test]
fn two_windows_do_not_download_the_same_model() {
    let (home, bytes) = (tempfile::tempdir().unwrap(), original());
    let model = model(&bytes);
    let (first, _) = store(home.path(), &bytes, [Answer::Rest]);
    let (second, server) = store(home.path(), &bytes, []);
    let mut other = None;
    let done = first.download(model, &AtomicBool::new(false), &mut |step| {
        if step == Step::Checking {
            other = Some(download(&second, model).0);
        }
    });
    assert_eq!((done, other), (Ok(()), Some(Err(DownloadError::Busy))));
    assert!(server.asked.lock().unwrap().is_empty());
    assert_eq!(download(&second, model).0, Ok(()), "já está pronto");
}

#[test]
fn the_real_models_are_pinned() {
    for model in crate::transcribe::MODELS
        .iter()
        .chain([&crate::transcribe::VOICES])
    {
        assert!(model.url.starts_with(&format!("{}/resolve/", model.page)));
        let revision = model.url.split('/').nth_back(1).unwrap();
        assert_eq!(revision.len(), 40, "{}: revisão fixa", model.id);
        assert_eq!(model.sha256.len(), 64);
        assert!(model.memory > model.bytes);
    }
}

/// Fala com a internet: `cargo test -p scriba-plugin-audio -- --ignored`.
#[test]
#[ignore = "usa a internet"]
fn the_author_still_serves_the_pinned_files() {
    let store = Store::system(std::env::temp_dir());
    for model in crate::transcribe::MODELS
        .iter()
        .chain([&crate::transcribe::VOICES])
    {
        let from = model.bytes - 1000;
        let mut body = store.source.fetch(model.url, from).unwrap();
        assert_eq!(body.from, from);
        let mut end = Vec::new();
        body.reader.read_to_end(&mut end).unwrap();
        assert_eq!(end.len(), 1000, "{}", model.id);
    }
}
