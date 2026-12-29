#![no_std]

/// Minimal replay scene. A marker moves one cell per tick on a closed track.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    pub track_length: core::num::NonZeroU32,
    pub start: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub tick: u64,
    pub position: u32,
    pub track_length: u32,
}

pub struct Simulation(Snapshot);

impl Simulation {
    pub fn new(scene: Scene) -> Option<Self> {
        let track_length = scene.track_length.get();
        (scene.start < track_length).then_some(Self(Snapshot {
            tick: 0,
            position: scene.start,
            track_length,
        }))
    }

    pub fn step(&mut self) {
        self.0.tick += 1;
        self.0.position = (self.0.position + 1) % self.0.track_length;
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
                tick: 1,
                position: 0,
                track_length: 3
            }
        );
    }
}
