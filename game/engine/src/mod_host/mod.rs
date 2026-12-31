//! Integer-only Mod ABI. Each invocation gets a fresh store and temporary outbox.
use crate::{
    packs::{Locked, Script},
    schedule::{ScheduleError, Sender},
};
use wasmi::{
    Caller, Config, EnforcedLimits, Engine, Error, Linker, Module, Store, StoreLimits,
    StoreLimitsBuilder, TrapCode, TypedFunc,
};
use wasmparser::{Parser, Payload};

mod state;
pub use state::PrivateState;
use state::Slots;

pub const ABI: i32 = 1;
const MODULE_BYTES: usize = 256 * 1024;
const MEMORY_BYTES: usize = 16 * 65536;
const COMMANDS: usize = 32;
const FUEL: u64 = 100_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Fault {
    Denied,
    Inactive,
    Queue(ScheduleError),
    InvalidModule,
    Abi,
    InvalidCommand,
    StateMismatch,
    InvalidSlot,
    ModuleLimit,
    FuelLimit,
    GrowthLimit,
    CommandLimit,
    Trap,
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl wasmi::errors::HostError for Fault {}

struct Frame {
    at: [i64; 3],
    brightness: Option<bool>,
    limits: StoreLimits,
    timers: Vec<(u64, u8)>,
    slots: Slots,
}

fn schedule(mut caller: Caller<'_, Frame>, delay: i32, value: i32) -> Result<(), Error> {
    if !(1..=1200).contains(&delay) || !(0..=255).contains(&value) {
        return Err(Error::host(Fault::InvalidCommand));
    }
    if caller.data().timers.len() >= COMMANDS {
        return Err(Error::host(Fault::CommandLimit));
    }
    caller.data_mut().timers.push((delay as u64, value as u8));
    Ok(())
}

fn state_get(caller: Caller<'_, Frame>, index: i32) -> Result<i64, Error> {
    caller
        .data()
        .slots
        .get(index as usize)
        .copied()
        .ok_or_else(|| Error::host(Fault::InvalidSlot))
}

fn state_set(mut caller: Caller<'_, Frame>, index: i32, value: i64) -> Result<(), Error> {
    let slot = caller
        .data_mut()
        .slots
        .get_mut(index as usize)
        .ok_or_else(|| Error::host(Fault::InvalidSlot))?;
    *slot = value;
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
    state: bool,
    port: bool,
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
                matches!(c.as_str(), "events" | "schedule" | "state")
                    && grant.capabilities.contains(&c.as_str())
            })
            || !requested.iter().any(|c| c == "events")
        {
            return Err(Fault::Denied);
        }
        Self::compile(grant.wasm, grant.capabilities)
    }

    fn compile(bytes: &[u8], capabilities: &[&str]) -> Result<Self, Fault> {
        if bytes.len() > MODULE_BYTES {
            return Err(Fault::ModuleLimit);
        }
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
        config
            .floats(false)
            .consume_fuel(true)
            .enforced_limits(EnforcedLimits::strict())
            .set_max_recursion_depth(128)
            .set_max_stack_height(256 * 1024);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|_| Fault::InvalidModule)?;
        let state = capabilities.contains(&"state");
        let timers = capabilities.contains(&"schedule");
        let port = capabilities.contains(&"brightness");
        for import in module.imports() {
            let allowed = match (import.module(), import.name()) {
                ("cv2", "coord" | "brightness") => port,
                ("cv1", "schedule") => timers,
                ("cv1", "state_get" | "state_set") => state,
                _ => false,
            };
            if !allowed {
                return Err(Fault::Denied);
            }
        }
        let mut linker = Linker::new(&engine);
        if port {
            linker
                .func_wrap("cv2", "coord", |caller: Caller<'_, Frame>, axis: i32| {
                    caller
                        .data()
                        .at
                        .get(axis as usize)
                        .copied()
                        .ok_or_else(|| Error::host(Fault::InvalidCommand))
                })
                .map_err(|_| Fault::Abi)?;
            linker
                .func_wrap(
                    "cv2",
                    "brightness",
                    |mut caller: Caller<'_, Frame>, value: i32| -> Result<(), Error> {
                        if !matches!(value, 0 | 15) || caller.data().brightness.is_some() {
                            return Err(Error::host(Fault::InvalidCommand));
                        }
                        caller.data_mut().brightness = Some(value == 15);
                        Ok(())
                    },
                )
                .map_err(|_| Fault::Abi)?;
        }
        if timers {
            linker
                .func_wrap("cv1", "schedule", schedule)
                .map_err(|_| Fault::Abi)?;
        }
        if state {
            linker
                .func_wrap("cv1", "state_get", state_get)
                .map_err(|_| Fault::Abi)?;
            linker
                .func_wrap("cv1", "state_set", state_set)
                .map_err(|_| Fault::Abi)?;
        }
        let program = Self {
            module,
            linker,
            port,
            state,
        };
        program.instantiate()?;
        Ok(program)
    }

    fn instantiate(&self) -> Result<(Store<Frame>, Handler), Fault> {
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY_BYTES)
            .memories(1)
            .tables(1)
            .table_elements(1024)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            self.module.engine(),
            Frame {
                limits,
                at: [0; 3],
                brightness: None,
                timers: Vec::new(),
                slots: Slots::default(),
            },
        );
        store.limiter(|frame| &mut frame.limits);
        store.set_fuel(FUEL).map_err(|_| Fault::Trap)?;
        let instance = self
            .linker
            .instantiate_and_start(&mut store, &self.module)
            .map_err(|_| Fault::InvalidModule)?;
        let version = instance.get_global(&store, "cv_abi").ok_or(Fault::Abi)?;
        if version.ty(&store).mutability().is_mut()
            || version.get(&store).i32() != Some(if self.port { 2 } else { ABI })
        {
            return Err(Fault::Abi);
        }
        let handler = instance
            .get_typed_func(&store, "on_signal")
            .map_err(|_| Fault::Abi)?;
        Ok((store, handler))
    }

    pub(crate) fn dispatch(
        &self,
        signal: &Signal,
        sender: &mut Sender<'_, Signal>,
        private: &mut PrivateState,
    ) -> Result<(), Fault> {
        let owner = &signal.target;
        let previous = if self.state {
            private.read(owner)?
        } else {
            Slots::default()
        };
        let mut slots = previous;
        let timers = self.signal(sender.tick(), signal.value, &mut slots)?;
        let batch = timers
            .into_iter()
            .map(|(delay, value)| {
                (
                    delay,
                    Signal {
                        target: owner.clone(),
                        value,
                    },
                )
            })
            .collect();
        sender.timers(batch).map_err(Fault::Queue)?;
        // No fallible work remains after queue publication.
        if slots != previous {
            private.publish(owner, slots);
        }
        Ok(())
    }

    fn signal(&self, tick: u64, value: u8, slots: &mut Slots) -> Result<Vec<(u64, u8)>, Fault> {
        let (mut store, handler) = self.instantiate()?;
        store.data_mut().slots = *slots;
        handler
            .call(&mut store, (tick as i64, i32::from(value)))
            .map_err(|e| match e.as_trap_code() {
                Some(TrapCode::OutOfFuel) => Fault::FuelLimit,
                Some(TrapCode::GrowthOperationLimited) => Fault::GrowthLimit,
                _ => e.downcast_ref::<Fault>().copied().unwrap_or(Fault::Trap),
            })?;
        let frame = store.into_data();
        *slots = frame.slots;
        Ok(frame.timers)
    }
}

/// Capability-scoped v2 callback. No guest-provided coordinates or direct world writes.
pub struct PortScript(Program);
impl PortScript {
    pub fn authorize(package: &Locked, grant: &Approval<'_>) -> Result<Self, Fault> {
        if package != grant.package
            || grant.capabilities.len() != 2
            || !["brightness", "events"]
                .iter()
                .all(|key| grant.capabilities.contains(key))
        {
            return Err(Fault::Denied);
        }
        Program::compile(grant.wasm, grant.capabilities).map(Self)
    }
    pub fn invoke(&self, at: [i64; 3], tick: u64, level: u8) -> Result<bool, Fault> {
        let (mut store, handler) = self.0.instantiate()?;
        store.data_mut().at = at;
        handler
            .call(&mut store, (tick as i64, i32::from(level)))
            .map_err(|_| Fault::Trap)?;
        store.data().brightness.ok_or(Fault::InvalidCommand)
    }
}

#[cfg(test)]
mod tests;
