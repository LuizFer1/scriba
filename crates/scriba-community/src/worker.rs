//! A thread de um plugin: uma chamada por vez, na ordem em que chegam.

use std::sync::mpsc::{self, Sender};
use std::thread;

use scriba_plugin_api::{Call, Reply};

use crate::{Engine, Failure, Host, Limits, Stop};

type Done = Box<dyn FnOnce(Result<Reply, Failure>) + Send>;

/// Ao sair, encerra a chamada em curso; as que esperavam terminam com
/// [`Failure::Stopped`].
pub struct Worker {
    jobs: Sender<(Call, Done)>,
    stop: Stop,
}

impl Worker {
    /// O arquivo só é carregado na thread: aqui nada demora.
    pub fn start(wasm: Vec<u8>, host: Box<dyn Host>, limits: Limits) -> Self {
        let (jobs, queue) = mpsc::channel::<(Call, Done)>();
        let stop = Stop::default();
        let stopped = stop.clone();
        thread::spawn(move || {
            let mut engine = Engine::new(&wasm, host, limits, stopped);
            drop(wasm);
            for (call, done) in queue {
                done(match &mut engine {
                    Ok(engine) => engine.call(&call),
                    Err(failure) => Err(failure.clone()),
                });
            }
        });
        Self { jobs, stop }
    }

    /// Chama o plugin. `done` roda na thread dele.
    pub fn call(&self, call: Call, done: impl FnOnce(Result<Reply, Failure>) + Send + 'static) {
        // A thread só acaba depois que este lado sai.
        self.jobs.send((call, Box::new(done))).ok();
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.stop();
    }
}
