use crate::{
    EngineError, FixedClock, Host, RenderSnapshot, Renderer, Scene, SceneStore, Simulation,
    Snapshot,
};
use crate::{
    Input, InputSession, Player, QueueError,
    input::{Commands, Guests},
};

pub struct Engine<H: Host> {
    state: State<H::Registration>,
    host: H,
    clock: FixedClock,
    commands: Commands,
    guests: Guests,
    previous: Option<Snapshot>,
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
            commands: Commands::default(),
            guests: Guests::default(),
            previous: None,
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
        renderer.render(self.render_snapshot()?)
    }

    pub fn render_snapshot(&self) -> Result<RenderSnapshot, EngineError> {
        let current = self.snapshot()?;
        Ok(match self.previous {
            Some(previous) => RenderSnapshot::interpolate(previous, current, self.clock.alpha()),
            None => RenderSnapshot::interpolate(current, current, 1.0),
        })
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
            let previous = self.snapshot()?;
            self.step()?;
            self.previous = Some(previous);
        }
        Ok(report)
    }

    pub fn enqueue(&mut self, tick: u64, sequence: u32, input: Input) -> Result<(), QueueError> {
        let State::Running(sim, _) = &self.state else {
            return Err(QueueError::Inactive);
        };
        self.commands
            .push(sim.snapshot().tick, tick, sequence, input)
    }

    /// The host supplies an authoritative starting state, never a client snapshot.
    pub fn connect_guest(
        &mut self,
        player: u64,
        state: Player,
    ) -> Result<InputSession, QueueError> {
        if !matches!(self.state, State::Running(..)) {
            return Err(QueueError::Inactive);
        }
        self.guests.connect(player, state)
    }

    pub fn enqueue_guest(
        &mut self,
        session: InputSession,
        tick: u64,
        sequence: u32,
        input: Input,
    ) -> Result<(), QueueError> {
        let State::Running(sim, _) = &self.state else {
            return Err(QueueError::Inactive);
        };
        self.guests
            .enqueue(session, sim.snapshot().tick, tick, sequence, input)
    }

    pub fn guest_player(&self, session: InputSession) -> Result<Player, QueueError> {
        self.guests.player(session)
    }

    pub fn disconnect_guest(&mut self, session: InputSession) -> Result<Player, QueueError> {
        self.guests.disconnect(session)
    }

    /// Clear local controls only, e.g. when the room owner opens the menu.
    pub fn clear_inputs(&mut self) {
        self.commands = Commands::default();
        if let State::Running(sim, _) | State::Paused(sim) = &mut self.state {
            sim.clear_buttons();
        }
    }

    pub fn step(&mut self) -> Result<(), EngineError> {
        let State::Running(sim, _) = &mut self.state else {
            return Err(EngineError::InvalidTransition);
        };
        self.previous = None;
        let tick = sim.snapshot().tick + 1;
        sim.step_with(self.commands.drain_tick(tick));
        self.guests.step(tick);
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
            self.clear_inputs();
            self.guests.clear_inputs();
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
