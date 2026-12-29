use crate::{Host, Scene, Simulation, Snapshot};

#[derive(Debug, PartialEq, Eq)]
pub enum LifecycleError {
    InvalidTransition,
    InvalidScene,
}

pub struct Engine<H: Host> {
    state: State<H::Registration>,
    host: H,
}

enum State<R> {
    Created,
    Running(Simulation, R),
    Paused(Simulation),
}

impl<H: Host> Engine<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            state: State::Created,
        }
    }

    pub fn initialize(&mut self, scene: Scene) -> Result<(), LifecycleError> {
        if !matches!(self.state, State::Created) {
            return Err(LifecycleError::InvalidTransition);
        }
        let sim = Simulation::new(scene).ok_or(LifecycleError::InvalidScene)?;
        self.state = State::Running(sim, self.host.activate());
        Ok(())
    }

    pub fn step(&mut self) -> Result<(), LifecycleError> {
        let State::Running(sim, _) = &mut self.state else {
            return Err(LifecycleError::InvalidTransition);
        };
        sim.step();
        Ok(())
    }

    pub fn snapshot(&self) -> Result<Snapshot, LifecycleError> {
        match &self.state {
            State::Created => Err(LifecycleError::InvalidTransition),
            State::Running(sim, _) | State::Paused(sim) => Ok(sim.snapshot()),
        }
    }

    pub fn pause(&mut self) -> Result<(), LifecycleError> {
        if !matches!(self.state, State::Running(..)) {
            return Err(LifecycleError::InvalidTransition);
        }
        if let State::Running(sim, _) = std::mem::replace(&mut self.state, State::Created) {
            self.state = State::Paused(sim);
        }
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), LifecycleError> {
        if !matches!(self.state, State::Paused(_)) {
            return Err(LifecycleError::InvalidTransition);
        }
        if let State::Paused(sim) = std::mem::replace(&mut self.state, State::Created) {
            self.state = State::Running(sim, self.host.activate());
        }
        Ok(())
    }

    /// Consumes the engine. Normal scope exit releases the same registration.
    pub fn destroy(self) {
        drop(self);
    }
}
