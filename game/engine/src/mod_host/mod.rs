//! Integer-only Mod ABI. Each invocation gets a fresh store and temporary outbox.
use crate::{
    packs::{Locked, Script},
    schedule::ScheduleError,
};
use wasmi::{
    Caller, Config, Engine, Error, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
    TypedFunc,
};
use wasmparser::{Parser, Payload};

pub const ABI: i32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Denied,
    Inactive,
    Queue(ScheduleError),
    InvalidModule,
    Abi,
    InvalidCommand,
    Trap,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl wasmi::errors::HostError for Fault {}

struct Frame {
    limits: StoreLimits,
    timers: Vec<(u64, u8)>,
}

fn schedule(mut caller: Caller<'_, Frame>, delay: i32, value: i32) -> Result<(), Error> {
    if !(1..=1200).contains(&delay) || !(0..=255).contains(&value) {
        return Err(Error::host(Fault::InvalidCommand));
    }
    caller.data_mut().timers.push((delay as u64, value as u8));
    Ok(())
}

type Handler = TypedFunc<(i64, i32), ()>;

/// Supplied only by the trusted host after confirming this exact artifact and
/// verifying that scripts/main.wasm is part of its content digest.
pub struct Approval<'a> {
    pub package: &'a Locked,
    pub capabilities: &'a [&'a str],
    pub wasm: &'a [u8],
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Signal {
    pub target: Locked,
    pub value: u8,
}

pub(crate) struct Program {
    module: Module,
    linker: Linker<Frame>,
}

impl Program {
    pub(crate) fn authorize(
        package: &Locked,
        script: &Script,
        approvals: &[Approval<'_>],
    ) -> Result<Self, Fault> {
        let mut matches = approvals.iter().filter(|grant| grant.package == package);
        let grant = matches.next().ok_or(Fault::Denied)?;
        let requested = &script.capabilities;
        if matches.next().is_some()
            || requested.len() != grant.capabilities.len()
            || !requested.iter().all(|c| {
                matches!(c.as_str(), "events" | "schedule")
                    && grant.capabilities.contains(&c.as_str())
            })
            || !requested.iter().any(|c| c == "events")
        {
            return Err(Fault::Denied);
        }
        Self::compile(grant.wasm, grant.capabilities)
    }

    fn compile(bytes: &[u8], capabilities: &[&str]) -> Result<Self, Fault> {
        // Loading or probing the ABI must never execute guest code.
        for part in Parser::new(0).parse_all(bytes) {
            if matches!(
                part.map_err(|_| Fault::InvalidModule)?,
                Payload::StartSection { .. }
            ) {
                return Err(Fault::Abi);
            }
        }
        let mut config = Config::default();
        config.floats(false).consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|_| Fault::InvalidModule)?;
        for import in module.imports() {
            if import.module() != "cv1"
                || import.name() != "schedule"
                || !capabilities.contains(&import.name())
            {
                return Err(Fault::Denied);
            }
        }
        let mut linker = Linker::new(&engine);
        linker
            .func_wrap("cv1", "schedule", schedule)
            .map_err(|_| Fault::Abi)?;
        let program = Self { module, linker };
        program.instantiate()?;
        Ok(program)
    }

    fn instantiate(&self) -> Result<(Store<Frame>, Handler), Fault> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(1 << 20)
            .memories(1)
            .tables(1)
            .table_elements(1024)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            self.module.engine(),
            Frame {
                limits,
                timers: Vec::new(),
            },
        );
        store.limiter(|frame| &mut frame.limits);
        store.set_fuel(100_000).map_err(|_| Fault::Trap)?;
        let instance = self
            .linker
            .instantiate_and_start(&mut store, &self.module)
            .map_err(|_| Fault::InvalidModule)?;
        let version = instance.get_global(&store, "cv_abi").ok_or(Fault::Abi)?;
        if version.ty(&store).mutability().is_mut() || version.get(&store).i32() != Some(ABI) {
            return Err(Fault::Abi);
        }
        let handler = instance
            .get_typed_func(&store, "on_signal")
            .map_err(|_| Fault::Abi)?;
        Ok((store, handler))
    }

    pub fn signal(&self, tick: u64, value: u8) -> Result<Vec<(u64, u8)>, Fault> {
        let (mut store, handler) = self.instantiate()?;
        handler
            .call(&mut store, (tick as i64, i32::from(value)))
            .map_err(|e| e.downcast_ref::<Fault>().copied().unwrap_or(Fault::Trap))?;
        Ok(store.into_data().timers)
    }
}

#[cfg(test)]
mod tests;
