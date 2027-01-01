//! Unit mass, blocks and seconds. Retain fractions of a collision unit between
//! ticks: near-neutral buoyancy changes speed by much less than one unit.
use super::UNIT;

pub const HZ: f64 = 60.;
const PRECISION: i32 = 4096;
const SCALE: f64 = (UNIT * PRECISION) as f64 / HZ;

#[derive(Clone, Copy)]
pub struct Forces {
    pub gravity: f64,
    pub drag: f64,
    /// Upward force as a proportion of weight.
    pub buoyancy: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Velocity {
    pub raw: [i32; 3],
    pub remainder: [i32; 3],
}

impl Velocity {
    pub const LIMIT: i32 = UNIT * PRECISION;
    pub fn valid(self) -> bool {
        self.raw
            .iter()
            .all(|n| n.unsigned_abs() <= Self::LIMIT as u32)
            && self
                .remainder
                .iter()
                .all(|v| (-PRECISION / 2..PRECISION / 2).contains(v))
    }
    pub fn from_speed(speed: [f64; 3]) -> Self {
        Self::default().with_speed(speed)
    }
    pub fn with_speed(mut self, speed: [f64; 3]) -> Self {
        self.raw = speed.map(|v| ((v * SCALE).round() as i32).clamp(-Self::LIMIT, Self::LIMIT));
        self
    }
    pub fn speed(self) -> [f64; 3] {
        self.raw.map(|n| f64::from(n) / SCALE)
    }
    /// Carry the rounding error only along axes that actually moved freely.
    pub fn after_motion(mut self, moved: [i32; 3], grounded: bool) -> Self {
        for (i, expected) in self.delta().into_iter().enumerate() {
            if moved[i] != expected || (i == 1 && grounded && self.raw[i] < 0) {
                self.raw[i] = 0;
                self.remainder[i] = 0;
            } else {
                self.remainder[i] += self.raw[i] - expected * PRECISION;
            }
        }
        self
    }
    pub fn delta(self) -> [i32; 3] {
        std::array::from_fn(|i| {
            (self.raw[i] + self.remainder[i] + PRECISION / 2).div_euclid(PRECISION)
        })
    }
    /// Implicit Euler for dv/dt = a - k |v| v. Solve for the magnitude
    /// analytically so even a fast entry into a dense fluid can't reverse drag.
    pub fn advance(self, forces: Forces, mut thrust: [f64; 3]) -> Self {
        thrust[1] += forces.gravity * (forces.buoyancy - 1.);
        let v = self.speed();
        let free: [f64; 3] = std::array::from_fn(|i| v[i] + thrust[i] / HZ);
        let norm = free.iter().map(|v| v * v).sum::<f64>().sqrt();
        let factor = 2. / (1. + (1. + 4. * forces.drag * norm / HZ).sqrt());
        self.with_speed(free.map(|v| v * factor))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_opposes_the_whole_vector_and_scales_with_speed_squared() {
        let forces = Forces {
            gravity: 9.8,
            buoyancy: 1.,
            drag: 2.,
        };
        for speed in [0., 2., 4., 35.] {
            let before = Velocity::from_speed([0.6 * speed, -0.8 * speed, 0.]);
            let after = before.advance(forces, [0.; 3]).speed();
            let norm = after[0].hypot(after[1]);
            assert!((speed - norm - 2. * norm * norm / HZ).abs() < 0.0001);
            assert!(
                (after[0] - 0.6 * norm).abs() < 0.0001 && (after[1] + 0.8 * norm).abs() < 0.0001
            );
            assert_eq!(after[2], 0.);
        }
    }
}
