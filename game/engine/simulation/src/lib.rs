#![no_std]

/// Minimal replay scene. A marker moves one cell per tick on a closed track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    pub track_length: core::num::NonZeroU32,
    pub start: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub player: Player,
    pub tick: u64,
    pub position: u32,
    pub track_length: u32,
}

/// One tick of movement and look deltas, plus the sampled tool buttons.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    pub movement: [i16; 2],
    pub look: [i16; 2],
    pub dig: bool,
    pub place: bool,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player {
    pub position: [i64; 2],
    pub view: [i64; 2],
    pub digging: bool,
    pub placing: bool,
}

impl Player {
    pub fn apply_inputs(&mut self, commands: impl IntoIterator<Item = Input>) {
        let mut sample = Input::default();
        for command in commands {
            for (angle, delta) in self.view.iter_mut().zip(command.look) {
                *angle = angle.saturating_add(i64::from(delta));
            }
            sample = command;
        }
        // Held controls are sampled once per tick. Missing input is neutral.
        for (axis, delta) in self.position.iter_mut().zip(sample.movement) {
            *axis = axis.saturating_add(i64::from(delta));
        }
        self.digging = sample.dig;
        self.placing = sample.place;
    }

    pub fn clear_buttons(&mut self) {
        self.digging = false;
        self.placing = false;
    }
}

pub struct Simulation(Snapshot);

impl Simulation {
    pub fn new(scene: Scene) -> Option<Self> {
        let track_length = scene.track_length.get();
        (scene.start < track_length).then_some(Self(Snapshot {
            player: Player::default(),
            tick: 0,
            position: scene.start,
            track_length,
        }))
    }

    pub fn step(&mut self) {
        self.step_with(core::iter::empty());
    }

    pub fn step_with(&mut self, commands: impl IntoIterator<Item = Input>) {
        self.0.player.apply_inputs(commands);
        self.0.tick += 1;
        self.0.position = (self.0.position + 1) % self.0.track_length;
    }

    pub fn clear_buttons(&mut self) {
        self.0.player.clear_buttons();
    }

    pub fn snapshot(&self) -> Snapshot {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_start_and_wraps_at_track_boundary() {
        let scene = Scene {
            track_length: 3.try_into().unwrap(),
            start: 2,
        };
        assert!(Simulation::new(Scene { start: 3, ..scene }).is_none());
        let mut sim = Simulation::new(scene).unwrap();
        let before = sim.snapshot();
        sim.step();
        assert_eq!(before.position, 2);
        assert_eq!(
            sim.snapshot(),
            Snapshot {
                player: Player::default(),
                tick: 1,
                position: 0,
                track_length: 3
            }
        );
    }
}
pub mod bounds;
pub mod coords;
pub mod random;
