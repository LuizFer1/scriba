//! Roda um plugin isolado: memória, tempo e pedidos têm limite, e ele só
//! alcança o que o [`Host`] responde.

mod instance;
mod state;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use scriba_plugin_api::{Answer, Call, Message, Reply, Request};
use wasmi::{Config, EnforcedLimits, Module};

use instance::Instance;
use state::State;

/// O maior arquivo WASM aceito.
const FILE: usize = 10 << 20;

/// Quem responde aos pedidos do plugin.
pub trait Host: Send + 'static {
    /// Vai começar uma chamada: os próximos pedidos são dela.
    fn begin(&mut self, _: &Message) {}

    /// Pode esperar até `until`; depois disso a chamada é encerrada.
    fn answer(&mut self, request: Request, until: Instant) -> Answer;
}

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// O tempo do plugin por chamada, sem a espera pelos pedidos.
    pub own: Duration,
    /// O tempo todo de uma chamada.
    pub total: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            own: Duration::from_secs(5),
            total: Duration::from_secs(30),
        }
    }
}

/// Por que o plugin parou. A memória dele é descartada em todos os casos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// O arquivo não é um plugin que esta versão roda.
    Unfit(String),
    /// Passou do tempo.
    Time,
    /// Pediu mais memória que o limite.
    Memory,
    Crashed(String),
    /// Encerrado por fora, com [`Stop`].
    Stopped,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unfit(why) => write!(f, "not a plugin: {why}"),
            Self::Time => f.write_str("out of time"),
            Self::Memory => f.write_str("out of memory"),
            Self::Crashed(why) => write!(f, "crashed: {why}"),
            Self::Stopped => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for Failure {}

/// Encerra, de outra thread, a chamada em curso e as seguintes.
#[derive(Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    fn is_set(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Um plugin pronto para ser chamado, uma chamada por vez.
pub struct Engine {
    module: Module,
    limits: Limits,
    /// A memória em uso, ou só o estado, à espera da próxima.
    live: Live,
}

enum Live {
    Running(Box<Instance>),
    Waiting(Box<State>),
    /// Só enquanto troca de um para o outro.
    Moving,
}

impl Engine {
    pub fn new(
        wasm: &[u8],
        host: Box<dyn Host>,
        limits: Limits,
        stop: Stop,
    ) -> Result<Self, Failure> {
        if wasm.len() > FILE {
            return Err(Failure::Unfit("the file is too large".to_owned()));
        }
        let mut config = Config::default();
        config
            .consume_fuel(true)
            .allow_start_fn(false)
            .wasm_multi_memory(false)
            .enforced_limits(EnforcedLimits::strict());
        let module = Module::new(&wasmi::Engine::new(&config), wasm).map_err(unfit)?;
        let state = State::new(host, stop);
        // Já aqui, para recusar na instalação o que não teria como rodar.
        let instance = Instance::new(&module, state).map_err(|(why, _)| why)?;
        Ok(Self {
            module,
            limits,
            live: Live::Waiting(instance.into_state()),
        })
    }

    /// Chama o plugin. Numa memória nova, [`Message::Start`] vai antes.
    pub fn call(&mut self, call: &Call) -> Result<Reply, Failure> {
        let mut instance = match std::mem::replace(&mut self.live, Live::Moving) {
            Live::Running(instance) => instance,
            Live::Waiting(state) => self.start(*state, call)?,
            Live::Moving => return Err(Failure::Stopped),
        };
        let result = instance.call(call, self.limits);
        self.live = match result {
            Ok(_) => Live::Running(instance),
            Err(_) => Live::Waiting(instance.into_state()),
        };
        result
    }

    fn start(&mut self, state: State, call: &Call) -> Result<Box<Instance>, Failure> {
        let mut instance = match Instance::new(&self.module, state) {
            Ok(instance) => Box::new(instance),
            Err((why, state)) => {
                self.live = Live::Waiting(state);
                return Err(why);
            }
        };
        if call.message == Message::Start {
            return Ok(instance);
        }
        let start = Call {
            message: Message::Start,
            context: call.context.clone(),
        };
        match instance.call(&start, self.limits) {
            Ok(_) => Ok(instance),
            Err(why) => {
                self.live = Live::Waiting(instance.into_state());
                Err(why)
            }
        }
    }
}

fn unfit(error: wasmi::Error) -> Failure {
    Failure::Unfit(error.to_string())
}
