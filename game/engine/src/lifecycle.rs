use crate::{EngineError, FixedClock, Host, Renderer, Scene, SceneStore, Simulation, Snapshot};

pub struct Engine<H: Host> {
    state: State<H::Registration>,
    host: H,
    clock: FixedClock,
}

enum State<R> {
    Created,
    Running(Simulation, R),
    Paused(Simulation),
}

impl<H: Host> Engine<H> {
    pub fn new(host: H) -> Self {
        Self::with_clock(host, FixedClock::default())
    }

    pub fn with_clock(host: H, clock: FixedClock) -> Self {
        Self {
            clock,
            host,
            state: State::Created,
        }
    }

    pub fn open(&mut self, store: &impl SceneStore) -> Result<(), EngineError> {
        if !matches!(self.state, State::Created) {
            return Err(EngineError::InvalidTransition);
        }
        self.initialize(store.load()?)
    }

    pub fn render(&self, renderer: &mut impl Renderer) -> Result<(), EngineError> {
        renderer.render(self.snapshot()?)
    }

    pub fn initialize(&mut self, scene: Scene) -> Result<(), EngineError> {
        if !matches!(self.state, State::Created) {
            return Err(EngineError::InvalidTransition);
        }
        let sim = Simulation::new(scene).ok_or(EngineError::CorruptWorld("start outside track"))?;
        self.state = State::Running(sim, self.host.activate());
        Ok(())
    }

    /// Supply active time since the preceding frame, excluding explicit pauses.
    pub fn advance(
        &mut self,
        elapsed: std::time::Duration,
    ) -> Result<crate::FrameReport, EngineError> {
        if !matches!(self.state, State::Running(..)) {
            return Err(EngineError::InvalidTransition);
        }
        let report = self.clock.advance(elapsed);
        for _ in 0..report.steps {
            self.step()?;
        }
        Ok(report)
    }

    pub fn step(&mut self) -> Result<(), EngineError> {
        let State::Running(sim, _) = &mut self.state else {
            return Err(EngineError::InvalidTransition);
        };
        sim.step();
        Ok(())
    }

    pub fn snapshot(&self) -> Result<Snapshot, EngineError> {
        match &self.state {
            State::Created => Err(EngineError::InvalidTransition),
            State::Running(sim, _) | State::Paused(sim) => Ok(sim.snapshot()),
        }
    }

    pub fn pause(&mut self) -> Result<(), EngineError> {
        if !matches!(self.state, State::Running(..)) {
            return Err(EngineError::InvalidTransition);
        }
        if let State::Running(sim, _) = std::mem::replace(&mut self.state, State::Created) {
            self.state = State::Paused(sim);
        }
        Ok(())
    }

    pub fn resume(&mut self) -> Result<(), EngineError> {
        if !matches!(self.state, State::Paused(_)) {
            return Err(EngineError::InvalidTransition);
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
