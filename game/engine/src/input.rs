use crate::{Input, Player};
use std::collections::{BTreeMap, btree_map::Entry};

#[derive(Debug, PartialEq, Eq)]
pub enum QueueError {
    Inactive,
    Expired,
    Duplicate,
    StaleSession,
    SessionExhausted,
}

#[derive(Default)]
pub(crate) struct Commands(BTreeMap<(u64, u32), Input>);

impl Commands {
    pub fn push(
        &mut self,
        current: u64,
        tick: u64,
        sequence: u32,
        input: Input,
    ) -> Result<(), QueueError> {
        if tick <= current {
            return Err(QueueError::Expired);
        }
        match self.0.entry((tick, sequence)) {
            Entry::Occupied(_) => Err(QueueError::Duplicate),
            Entry::Vacant(slot) => {
                slot.insert(input);
                Ok(())
            }
        }
    }

    pub fn drain_tick(&mut self, tick: u64) -> impl Iterator<Item = Input> {
        std::iter::from_fn(move || {
            let (&(next, _), _) = self.0.first_key_value()?;
            if next != tick {
                return None;
            }
            self.0.pop_first().map(|(_, input)| input)
        })
    }
}

/// Engine-local handle assigned by the host after admitting a player.
/// A new generation invalidates delayed input and disconnects from the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputSession {
    player: u64,
    generation: u64,
}

struct Guest {
    generation: u64,
    player: Player,
    commands: Commands,
}

#[derive(Default)]
pub(crate) struct Guests {
    generation: u64,
    active: BTreeMap<u64, Guest>,
}

impl Guests {
    pub fn connect(&mut self, player: u64, mut state: Player) -> Result<InputSession, QueueError> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or(QueueError::SessionExhausted)?;
        let generation = self.generation;
        state.clear_buttons();
        self.active.insert(
            player,
            Guest {
                generation,
                player: state,
                commands: Commands::default(),
            },
        );
        Ok(InputSession { player, generation })
    }

    pub fn player(&self, session: InputSession) -> Result<Player, QueueError> {
        self.active
            .get(&session.player)
            .filter(|guest| guest.generation == session.generation)
            .map(|guest| guest.player)
            .ok_or(QueueError::StaleSession)
    }

    pub fn disconnect(&mut self, session: InputSession) -> Result<Player, QueueError> {
        let mut player = self.player(session)?;
        self.active.remove(&session.player);
        player.clear_buttons();
        Ok(player)
    }

    pub fn enqueue(
        &mut self,
        session: InputSession,
        current: u64,
        tick: u64,
        sequence: u32,
        input: Input,
    ) -> Result<(), QueueError> {
        self.active
            .get_mut(&session.player)
            .filter(|guest| guest.generation == session.generation)
            .ok_or(QueueError::StaleSession)?
            .commands
            .push(current, tick, sequence, input)
    }

    pub fn step(&mut self, tick: u64) {
        for guest in self.active.values_mut() {
            guest.player.apply_inputs(guest.commands.drain_tick(tick));
        }
    }

    pub fn clear_inputs(&mut self) {
        for guest in self.active.values_mut() {
            guest.commands = Commands::default();
            guest.player.clear_buttons();
        }
    }
}
