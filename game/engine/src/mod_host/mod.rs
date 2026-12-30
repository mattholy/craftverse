//! Integer-only Mod ABI. Each invocation gets a fresh store and temporary outbox.
use wasmi::{
    Caller, Config, Engine, Error, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
    TypedFunc,
};
use wasmparser::{Parser, Payload};

pub const ABI: i32 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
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

pub struct Program {
    module: Module,
    linker: Linker<Frame>,
}

impl Program {
    pub fn compile(bytes: &[u8]) -> Result<Self, Fault> {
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
