use super::*;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Climate {
    day: u64,
    cloud_y: Option<i32>,
    weather: u64,
    pub(super) rain: u8,
}
impl Climate {
    pub fn valid(&self) -> bool {
        (600..=5184000).contains(&self.day)
            && (60..=5184000).contains(&self.weather)
            && self.rain <= 100
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cycle {
    pub ports: Vec<signal::Port>,
    pub won: bool,
    pub shot: Option<mob::Shot>,
    pub swing: u64,
    pub mobs: Vec<mob::Mob>,
    pub serial: u64,
    pub plots: Vec<([i64; 3], u16)>,
    pub burning: Vec<[i64; 3]>,
    pub water: Vec<([i64; 3], u8)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pressure: Vec<([i64; 3], u16)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frost: Vec<([i64; 3], u16)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secondary: Vec<([i64; 3], u8)>,
    pub tick: u64,
    dawn: u64,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Simulation {
    pub cycles: BTreeMap<StableId, Cycle>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub drops: BTreeMap<StableId, Vec<drops::WorldDrop>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub falls: BTreeMap<StableId, falling::Falls>,
    #[serde(skip)]
    pub dirty: bool,
    #[serde(skip)]
    pub loaded: bool,
}
impl Play {
    pub(super) fn decode_sim(&self, data: &str) -> Option<Simulation> {
        let s: Simulation = serde_json::from_str(data).ok()?;
        if !self.valid_drops(&s) || !self.valid_falls(&s) || serde_json::to_string(&s).ok()? != data
        {
            return None;
        }
        let Some(c) = self.game.climate.as_ref() else {
            // A passive package can own inventories without enabling time,
            // weather or unrelated simulation records.
            let passive = s.cycles.iter().all(|(id, t)| {
                self.destination(id).is_some()
                    && self.valid_ports(id, t)
                    && !t.won
                    && t.shot.is_none()
                    && t.swing == 0
                    && t.serial == 0
                    && t.mobs.is_empty()
                    && t.plots.is_empty()
                    && t.burning.is_empty()
                    && t.pressure.is_empty()
                    && t.frost.is_empty()
                    && t.water.is_empty()
                    && t.secondary.is_empty()
                    && t.tick == 0
                    && t.dawn == 0
            });
            return passive.then_some(s);
        };
        if s.cycles.is_empty()
            || s.cycles.iter().any(|(id, time)| {
                self.destination(id).is_none()
                    || (!self.valid_ports(id, time))
                    || (!self.valid_mobs(id, time))
                    || (!self.valid_plots(id, time))
                    || (time.burning.len() > 128
                        || (!time.burning.is_empty() && self.game.fire.is_none())
                        || time.burning.iter().any(|a| !self.valid_at(id, *a)))
                    || !self.valid_crack_timers(id, time)
                    || (!self.valid_water(id, time))
                    || time.dawn < time.tick
                    || time.dawn > u64::MAX - c.day
            })
        {
            return None;
        }
        Some(s)
    }
    pub(super) fn advance_simulation(&mut self) -> bool {
        let drops_changed = self.advance_drops();
        let falls_changed = self.advance_falls();
        if self.game.climate.is_none() {
            return self.transport() || drops_changed || falls_changed;
        }
        let time = self.sim.cycles.entry(self.instance.clone()).or_default();
        time.tick = time.tick.saturating_add(1);
        time.dawn = time.dawn.saturating_add(1);
        self.sim.dirty = true;
        time.pressure.retain_mut(|(at, remaining)| {
            if self.loaded.contains(&Block(*at).into()) {
                *remaining -= 1;
            }
            *remaining > 0
        });
        self.propagate();
        self.transport();
        self.move_mobs();
        self.projectile();
        self.think();
        self.populate();
        self.grow();
        self.advance_frost();
        self.react_materials();
        self.burn();
        self.flow();
        true
    }
    pub fn cloud_height(&self) -> Option<i32> {
        self.game
            .climate
            .as_ref()?
            .cloud_y
            .filter(|_| self.is_terrain())
    }
    pub fn atmosphere(&self) -> [f32; 4] {
        let mut sky = self.weather_at(self.actor.body.origin().0.0);
        // The last channel is the visible moon phase (0..7). A sealed
        // dimension has no sky, even before the first horizon is resident.
        if self.algorithm == Algorithm::Cavern {
            sky[3] = -1.;
        }
        sky
    }
    pub(super) fn weather_at(&self, [x, _, z]: [i64; 3]) -> [f32; 4] {
        let Some(c) = &self.game.climate else {
            return [1., 0., 0.25, 0.];
        };
        let now = self.sim.cycles.get(&self.instance).map_or(0, |t| t.dawn);
        let phase = (now % c.day) as f32 / c.day as f32;
        let seed = self
            .instance
            .as_str()
            .bytes()
            .fold(self.seed.wrapping_add(now / c.weather), |a, b| {
                a.wrapping_mul(1099511628211) ^ u64::from(b)
            });
        let wet = (seed % 100 < u64::from(self.generator.rain_chance(x, z, c.rain))) as u8 as f32;
        let light =
            (0.55 + 1.8 * (phase * std::f32::consts::TAU).sin()).clamp(0., 1.) * (1. - 0.34 * wet);
        [light, wet, phase, ((now / c.day) % 8) as f32]
    }
    fn can_rest(&self) -> bool {
        !self.dead()
            && self.grounded
            && !self.flying
            && !self.submerged(0)
            && self.atmosphere()[2] >= 0.5
    }
    pub(super) fn climate_view(&self) -> String {
        if self.game.climate.is_none() {
            return "null".into();
        }
        let [_, rain, phase, _] = self.atmosphere();
        serde_json::json!({"phase":phase,"night":phase>=0.5,"rain":rain>0.,"rest":self.can_rest()})
            .to_string()
    }
    pub(super) fn rest_until_dawn(&mut self) -> bool {
        if !self.can_rest() {
            return false;
        }
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        let day = self.game.climate.as_ref().unwrap().day;
        t.dawn = t.dawn.saturating_add(day - t.dawn % day);
        self.cancel_input();
        self.sim.dirty = true;
        true
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Only at creation, before binding a participant or advancing the first tick.
    pub fn start_night(&mut self) -> bool {
        let Some(c) = &self.game.climate else {
            return false;
        };
        if self.epoch == 0
            || self.participant.is_some()
            || self.sim.loaded
            || !self.sim.cycles.is_empty()
        {
            return false;
        }
        self.sim
            .cycles
            .entry(self.instance.clone())
            .or_default()
            .dawn = c.day * 3 / 4;
        self.sim.dirty = true;
        true
    }
}

#[test]
fn climate_persists_and_rest_does_not_fast_forward_machines() {
    let mut p = Play::new(42, true);
    assert_eq!(p.command(p.epoch(), r#""rest""#), "rejected");
    let c = p.game.climate.as_mut().unwrap();
    c.day = 600;
    c.weather = 60;
    c.rain = 100;
    for _ in 0..420 {
        p.step(0., 0., 0., false, false, false);
    }
    assert_eq!(p.atmosphere()[..2], [0., 1.]);
    let bytes = p.region("simulation").unwrap();
    let mut q = Play::new(42, true);
    let expected = p.atmosphere();
    q.game.climate = p.game.climate.take();
    assert!(!q.restore_region("simulation", &bytes.replace("420", "-1")));
    assert!(q.restore_region("simulation", &bytes));
    assert_eq!(q.atmosphere(), expected);
    assert_eq!(q.atmosphere()[..2], [0., 1.]);
    assert!(!q.restore_region("simulation", &bytes));
    assert_eq!(q.command(q.epoch(), r#""rest""#), "ok");
    assert_eq!(q.atmosphere()[2], 0.);
    assert_eq!(q.sim.cycles[&q.instance].tick, 420);
    assert_eq!(q.command(q.epoch(), r#""rest""#), "rejected");
}

#[test]
fn reversing_circulation_swaps_the_wet_side_of_a_real_range() {
    use craftverse_engine::terrain::Wind;
    let play = Play::new(42, true);
    let g = play.generator;
    let base = play.game.climate.as_ref().unwrap().rain;
    // A transect through the summit at (16843, 5046), at nearly equal elevation.
    let sites = [(15443, 5326), (18243, 4766)];
    let [a, b] = sites.map(|(x, z)| g.column(x, z));
    assert!(a.height.abs_diff(b.height) < 10);
    assert!(g.column(16843, 5046).height > a.height + 1500);
    for (flow, wet, dry) in [(g, 0, 1), (g.with_wind(Wind::East), 1, 0)] {
        let rain = sites.map(|(x, z)| flow.rain_chance(x, z, base));
        let moisture = sites.map(|(x, z)| flow.column(x, z).climate.moisture);
        assert!(rain[wet] > rain[dry]);
        assert!(moisture[wet] > moisture[dry]);
    }
}

#[test]
fn weather_follows_the_sampled_location_across_reload() {
    let mut play = Play::new(42, true);
    let c = play.game.climate.as_ref().unwrap();
    let sites = [[-2040, 120, -1016], [16843, 2532, 5046], [36000, 1, 0]];
    let [a, b, d] = sites.map(|[x, _, z]| play.generator.rain_chance(x, z, c.rain));
    assert_ne!(a.min(b).min(d), a.max(b).max(d));
    let period = c.weather;
    let mut changed = false;
    for n in 0..100 {
        play.sim
            .cycles
            .entry(play.instance.clone())
            .or_default()
            .dawn = n * period;
        let observed = sites.map(|pos| play.weather_at(pos)[1]);
        if observed.contains(&1.) && observed.contains(&0.) {
            let bytes = play.region("simulation").unwrap();
            let mut copy = Play::new(42, true);
            assert!(copy.restore_region("simulation", &bytes));
            assert_eq!(observed, sites.map(|pos| copy.weather_at(pos)[1]));
            changed = true;
            break;
        }
    }
    assert!(changed);
}
