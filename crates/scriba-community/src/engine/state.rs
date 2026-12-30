//! O que o motor guarda ao lado da memória do plugin, e a porta por onde ele
//! faz os pedidos.

use std::time::Instant;

use scriba_plugin_api::{Answer, Error as Refusal, ErrorKind, Message, Request};
use wasmi::{Caller, Error, Extern, Linker, Memory, StoreLimits, StoreLimitsBuilder};

use super::{Failure, Host, Limits, Stop};

const MEMORY: usize = 64 << 20;
const TABLE: usize = 100_000;
/// Pedidos por chamada, e quantos deles podem gravar.
const REQUESTS: u32 = 1_000;
const WRITES: u32 = 100;
/// O maior pedido e a maior resposta a um pedido.
const EXCHANGE: usize = 8 << 20;

pub struct State {
    pub limits: StoreLimits,
    host: Box<dyn Host>,
    stop: Stop,
    /// Até quando o plugin pode rodar; cada espera por um pedido adia.
    own: Instant,
    /// Até quando a chamada inteira pode durar.
    until: Instant,
    requests: u32,
    writes: u32,
    /// A resposta que `host_read` vai copiar.
    answer: Vec<u8>,
    /// O que encerrou a chamada no meio de um pedido.
    pub failure: Option<Failure>,
}

impl State {
    pub fn new(host: Box<dyn Host>, stop: Stop) -> Self {
        let limits = StoreLimitsBuilder::new()
            .memories(1)
            .tables(1)
            .instances(1)
            .memory_size(MEMORY)
            .table_elements(TABLE)
            .trap_on_grow_failure(true)
            .build();
        let now = Instant::now();
        Self {
            limits,
            host,
            stop,
            own: now,
            until: now,
            requests: 0,
            writes: 0,
            answer: Vec::new(),
            failure: None,
        }
    }

    pub fn begin(&mut self, limits: Limits, message: &Message) {
        let now = Instant::now();
        self.own = now + limits.own;
        self.until = now + limits.total;
        self.requests = 0;
        self.writes = 0;
        self.answer = Vec::new();
        self.failure = None;
        self.host.begin(message);
    }

    pub fn check(&self, now: Instant) -> Result<(), Failure> {
        if self.stop.is_set() {
            Err(Failure::Stopped)
        } else if now > self.own.min(self.until) {
            Err(Failure::Time)
        } else {
            Ok(())
        }
    }

    fn respond(&mut self, request: &[u8]) -> Vec<u8> {
        let asked = Instant::now();
        let answer = self.answer(request).unwrap_or_else(Answer::Error);
        self.own += asked.elapsed();
        match serde_json::to_vec(&answer) {
            Ok(bytes) if bytes.len() <= EXCHANGE => bytes,
            _ => refusal(ErrorKind::TooLarge),
        }
    }

    fn answer(&mut self, request: &[u8]) -> Result<Answer, Refusal> {
        self.requests += 1;
        if self.requests > REQUESTS {
            return Err(Refusal::new(ErrorKind::Limited, ""));
        }
        let request: Request = serde_json::from_slice(request)?;
        if request == Request::Unknown {
            return Err(Refusal::new(ErrorKind::Unsupported, ""));
        }
        if writes(&request) {
            self.writes += 1;
            if self.writes > WRITES {
                return Err(Refusal::new(ErrorKind::Limited, ""));
            }
        }
        Ok(self.host.answer(request, self.until))
    }
}

fn writes(request: &Request) -> bool {
    matches!(
        request,
        Request::NotesCreate { .. }
            | Request::NotesEdit { .. }
            | Request::NotesTrash { .. }
            | Request::NotesDaily { create: true }
            | Request::StoreSet { .. }
    )
}

fn refusal(kind: ErrorKind) -> Vec<u8> {
    serde_json::to_vec(&Answer::Error(Refusal::new(kind, ""))).unwrap_or_default()
}

/// As duas únicas funções que um plugin importa.
pub fn link(linker: &mut Linker<State>) -> Result<(), Error> {
    linker.func_wrap("scriba", "host_call", host_call)?;
    linker.func_wrap("scriba", "host_read", host_read)?;
    Ok(())
}

fn host_call(mut caller: Caller<'_, State>, address: u32, size: u32) -> Result<u32, Error> {
    // Um plugin que só pede quase não gasta combustível: o relógio vem aqui.
    if let Err(failure) = caller.data().check(Instant::now()) {
        let error = Error::new(failure.to_string());
        caller.data_mut().failure = Some(failure);
        return Err(error);
    }
    let memory = memory(&caller)?;
    let (start, size) = (address as usize, size as usize);
    let request = memory
        .data(&caller)
        .get(start..start.saturating_add(size))
        .ok_or_else(|| Error::new("a request is outside the memory"))?;
    let answer = if size > EXCHANGE {
        refusal(ErrorKind::TooLarge)
    } else {
        let request = request.to_vec();
        caller.data_mut().respond(&request)
    };
    let size = answer.len() as u32;
    caller.data_mut().answer = answer;
    Ok(size)
}

fn host_read(mut caller: Caller<'_, State>, address: u32) -> Result<(), Error> {
    let memory = memory(&caller)?;
    let answer = std::mem::take(&mut caller.data_mut().answer);
    memory
        .write(&mut caller, address as usize, &answer)
        .map_err(|_| Error::new("an answer does not fit the memory"))
}

fn memory(caller: &Caller<'_, State>) -> Result<Memory, Error> {
    caller
        .get_export("memory")
        .and_then(Extern::into_memory)
        .ok_or_else(|| Error::new("no exported memory"))
}
