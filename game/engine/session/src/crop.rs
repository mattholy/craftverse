use super::*;
use craftverse_engine::{inventory::Stack, registry::StateRef, world::Cell};
use serde::Deserialize;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Crop {
    pub plant: StableId,
    pub stages: Vec<String>,
    pub colors: Vec<[u8; 3]>,
    pub soil: StableId,
    pub water: StableId,
    pub seed: Stack,
    #[serde(rename = "yield")]
    pub produce: Stack,
    interval: u16,
}
impl Crop {
    pub fn harvest(&self, m: &materials::Materials, plant: Voxel) -> impl Iterator<Item = &Stack> {
        let mature = Some(plant) == self.state(m, self.stages.len() - 1);
        std::iter::once(&self.seed).chain(mature.then_some(&self.produce))
    }

    pub fn state(&self, m: &materials::Materials, n: usize) -> Cell {
        m.resolve(&StateRef {
            id: self.plant.clone(),
            properties: BTreeMap::from([("age".into(), self.stages.get(n)?.clone())]),
        })
    }
    pub fn valid(&self, m: &materials::Materials, r: &items::Rules) -> bool {
        (1..=36000).contains(&self.interval)
            && self.colors.len() == self.stages.len()
            && (2..=16).contains(&self.stages.len())
            && self.stages.iter().collect::<BTreeSet<_>>().len() == self.stages.len()
            && r.catalog.valid(&self.seed)
            && r.catalog.valid(&self.produce)
            && self.state(m, 0) == Some(m.entries[m.initial[&self.plant]].voxel)
            && m.build
                .iter()
                .any(|(id, i)| *id == self.seed.item && *i == m.initial[&self.plant])
            && (0..self.stages.len()).all(|n| self.state(m, n).is_some())
    }
}
impl Play {
    pub(super) fn valid_plots(&self, id: &StableId, t: &climate::Cycle) -> bool {
        let mut seen = BTreeSet::new();
        t.plots.len() <= 128
            && t.plots.iter().all(|&(a, n)| {
                seen.insert(a)
                    && self.valid_at(id, a)
                    && self.game.crop.as_ref().is_some_and(|c| n < c.interval)
            })
    }
    pub(super) fn can_sow(&self, b: Block, v: Voxel) -> bool {
        let Some(c) = &self.game.crop else {
            return true;
        };
        if self.materials.entries[v.id.index() as usize].state.id != c.plant {
            return true;
        }
        self.block_name(flow::around(b.0)[0]) == Some(&c.soil)
            && self
                .sim
                .cycles
                .get(&self.instance)
                .is_none_or(|t| t.plots.len() < 128)
    }
    pub(super) fn plant(&mut self, b: Block, v: Cell) {
        let Some(c) = &self.game.crop else { return };
        let sow = v.is_some() && v == c.state(&self.materials, 0);
        if !sow && !self.sim.cycles.contains_key(&self.instance) {
            return;
        }
        let t = self.sim.cycles.entry(self.instance.clone()).or_default();
        let old = t.plots.len();
        t.plots.retain(|(a, _)| *a != b.0);
        if sow {
            t.plots.push((b.0, 0))
        }
        self.sim.dirty |= old != t.plots.len() || sow;
    }
    pub(super) fn grow(&mut self) {
        let Some(c) = &self.game.crop else { return };
        let t = self.sim.cycles.get_mut(&self.instance).unwrap();
        if t.plots.is_empty() {
            return;
        }
        let mut plots = std::mem::take(&mut t.plots);
        let mut edits = vec![];
        plots.retain_mut(|(at, elapsed)| {
            let b = Block(*at);
            let Ok(cell) = self.world.get(b) else {
                return true;
            };
            let [light, rain, phase, _] = self.weather_at(*at);
            if phase >= 0.5 || light < 0.3 {
                return true;
            }
            let Some(v) = cell else { return false };
            let state = &self.materials.entries[v.id.index() as usize].state;
            if state.id != c.plant {
                return false;
            }
            let Some(age) = c
                .stages
                .iter()
                .position(|a| Some(a) == state.properties.get("age"))
            else {
                return false;
            };
            let Some(next) = c.state(&self.materials, age + 1) else {
                return false;
            };
            let [base, _, _, _, _, top] = flow::around(*at);
            if self.block_name(base) != Some(&c.soil)
                || self.world.get(Block(top)) != Ok(None)
                || (rain == 0.
                    && !flow::around(base)[1..5]
                        .iter()
                        .any(|&a| self.block_name(a) == Some(&c.water)))
            {
                return true;
            }
            *elapsed += 1;
            if *elapsed >= c.interval {
                edits.push((b, Some(next)));
                *elapsed = 0;
            }
            true
        });
        if !edits.is_empty()
            && let Ok(commit) = self.world.edit(edits)
        {
            self.record_commit(commit)
        }
        self.sim.cycles.get_mut(&self.instance).unwrap().plots = plots;
    }
}
#[test]
fn dry_then_irrigated_plots_resume_across_the_chunk_boundary() {
    use flow::tests::*;
    for make in [other as fn() -> Play, || Play::new(42, true)] {
        let mut p = make();
        while p.stream() {}
        p.game.climate.as_mut().unwrap().rain = 0;
        let [x, y, z] = p.spawn_point.0;
        let x = x.div_euclid(16) * 16 + 15;
        let y = y + 6;
        let at = [x, y, z];
        let c = p.game.crop.as_ref().unwrap();
        let soil = p.materials.initial[&c.soil];
        let water = p.materials.initial[&c.water];
        let plant = p.materials.initial[&c.plant];
        let final_state = c.state(&p.materials, c.stages.len() - 1);
        put(&mut p, [x, y - 1, z], Some(soil));
        put(&mut p, at, Some(plant));
        p.plant(Block(at), Some(p.voxel(plant)));
        tick(&mut p, 200);
        assert_eq!(p.sim.cycles[&p.instance].plots[0].1, 0);
        put(&mut p, [x + 1, y - 2, z], Some(soil));
        put(&mut p, [x + 1, y - 1, z], Some(water));
        tick(&mut p, 90);
        let mut q = reload(&mut p, make());
        assert_eq!(q.sim.cycles[&q.instance].plots[0].1, 90);
        tick(&mut q, 600);
        assert_eq!(q.world.get(Block(at)), Ok(final_state));
        let bad = q
            .region(&format!(
                "surface/{}/{}",
                x.div_euclid(16),
                z.div_euclid(16)
            ))
            .unwrap()
            .replace("age", "unknown");
        assert!(!make().inspect_region(
            &format!("surface/{}/{}", x.div_euclid(16), z.div_euclid(16)),
            &bad
        ));
    }
}

#[test]
fn sow_and_harvest_through_authoritative_actions() {
    use flow::tests::*;
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:farm"));
    // Aim at the top of the first planting block.
    let pitch = -0.89;
    assert_eq!(p.pick(0., pitch).unwrap().normal, [0, 1, 0]);
    let [x, y, z] = p.pick(0., pitch).unwrap().block.0;
    let c = p.game.crop.as_ref().unwrap();
    let product = c.produce.clone();
    let seed = c.seed.clone();
    p.items.backpack = vec![
        Some(seed.clone()),
        Some(
            serde_json::from_str(
                r#"{"item":"craftverse:item:wooden_hoe","count":1,"durability":1}"#,
            )
            .unwrap(),
        ),
    ];
    let dirt = p.materials.initial["craftverse:block:dirt"];
    put(&mut p, [x, y, z], Some(dirt));
    let e = p.request_edit(0., pitch, true, "0").unwrap();
    assert_ne!(p.commit_edit(&e), "ok");
    assert_eq!(p.items.backpack[0], Some(seed));
    p.input.advance();
    assert_eq!(
        p.command(
            p.epoch(),
            r#"{"verb":"use","slot":1,"yaw":0,"pitch":-0.89}"#
        ),
        "ok"
    );
    assert!(p.items.backpack[1].is_none());
    assert_eq!(p.block_name([x, y, z]).unwrap().name(), "farmland");
    p.input.advance();
    let e = p.request_edit(0., pitch, true, "0").unwrap();
    assert_eq!(p.commit_edit(&e), "ok");
    assert!(p.items.backpack[0].is_none());
    p.game.climate.as_mut().unwrap().rain = 100;
    tick(&mut p, 560);
    p.step(0., 0., 0., false, false, false);
    let e = p.request_edit(0., pitch, false, "0").unwrap();
    assert_eq!(p.commit_edit(&e), "ok");
    assert_eq!(p.commit_edit(&e), "stale");
    assert!(p.items.backpack.contains(&Some(product)));
}
