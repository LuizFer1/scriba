//! Uma memória do plugin, do nascimento à primeira falha.

use std::time::Instant;

use scriba_plugin_api::{Call, Reply};
use wasmi::{
    Error, Linker, Memory, Module, Store, TrapCode, TypedFunc, TypedResumableCall, WasmParams,
    WasmResults,
};

use super::state::{self, State};
use super::{Failure, Limits, unfit};

/// Entre duas olhadas no relógio: poucos milissegundos.
const SLICE: u64 = 2_000_000;
/// A maior resposta de uma chamada.
const REPLY: usize = 4 << 20;

pub struct Instance {
    store: Store<State>,
    memory: Memory,
    alloc: TypedFunc<u32, u32>,
    call: TypedFunc<(u32, u32), u64>,
}

impl Instance {
    /// O estado volta se não der certo, para tentar de novo.
    pub fn new(module: &Module, state: State) -> Result<Self, (Failure, Box<State>)> {
        let mut store = Store::new(module.engine(), state);
        store.limiter(|state| &mut state.limits);
        match Self::exports(module, &mut store) {
            Ok((memory, alloc, call)) => Ok(Self {
                store,
                memory,
                alloc,
                call,
            }),
            Err(error) => Err((unfit(error), Box::new(store.into_data()))),
        }
    }

    #[allow(clippy::type_complexity)]
    fn exports(
        module: &Module,
        store: &mut Store<State>,
    ) -> Result<(Memory, TypedFunc<u32, u32>, TypedFunc<(u32, u32), u64>), Error> {
        store.set_fuel(SLICE)?;
        let mut linker = Linker::new(module.engine());
        state::link(&mut linker)?;
        let instance = linker.instantiate_and_start(&mut *store, module)?;
        let memory = instance
            .get_memory(&*store, "memory")
            .ok_or_else(|| Error::new("no exported memory"))?;
        let alloc = instance.get_typed_func(&*store, "scriba_alloc")?;
        let call = instance.get_typed_func(&*store, "scriba_call")?;
        Ok((memory, alloc, call))
    }

    pub fn into_state(self) -> Box<State> {
        Box::new(self.store.into_data())
    }

    pub fn call(&mut self, call: &Call, limits: Limits) -> Result<Reply, Failure> {
        let input = serde_json::to_vec(call).map_err(crashed)?;
        let size = u32::try_from(input.len()).map_err(crashed)?;
        self.store.data_mut().begin(limits, &call.message);
        self.store.data().check(Instant::now())?;
        let address = self.run(self.alloc, size)?;
        self.memory
            .write(&mut self.store, address as usize, &input)
            .map_err(crashed)?;
        let packed = self.run(self.call, (address, size))?;
        let (start, size) = ((packed >> 32) as usize, packed as u32 as usize);
        if size > REPLY {
            return Err(crashed("the reply is too large"));
        }
        let reply = start
            .checked_add(size)
            .and_then(|end| self.memory.data(&self.store).get(start..end))
            .ok_or_else(|| crashed("the reply is outside the memory"))?;
        serde_json::from_slice(reply).map_err(crashed)
    }

    /// Roda aos poucos: acabado o combustível de uma fatia, confere o relógio.
    fn run<P: WasmParams, R: WasmResults>(
        &mut self,
        function: TypedFunc<P, R>,
        params: P,
    ) -> Result<R, Failure> {
        self.store.set_fuel(SLICE).map_err(failure)?;
        let mut step = function
            .call_resumable(&mut self.store, params)
            .map_err(failure)?;
        loop {
            step = match step {
                TypedResumableCall::Finished(result) => return Ok(result),
                TypedResumableCall::HostTrap(trap) => {
                    let failure = self.store.data_mut().failure.take();
                    return Err(failure.unwrap_or_else(|| crashed(trap.host_error())));
                }
                TypedResumableCall::OutOfFuel(paused) => {
                    self.store.data().check(Instant::now())?;
                    let fuel = SLICE.max(paused.required_fuel());
                    self.store.set_fuel(fuel).map_err(failure)?;
                    paused.resume(&mut self.store).map_err(failure)?
                }
            }
        }
    }
}

fn failure(error: Error) -> Failure {
    match error.as_trap_code() {
        Some(TrapCode::GrowthOperationLimited | TrapCode::OutOfSystemMemory) => Failure::Memory,
        _ => crashed(error),
    }
}

fn crashed(why: impl ToString) -> Failure {
    Failure::Crashed(why.to_string())
}
