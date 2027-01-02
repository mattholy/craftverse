//! Swap only the sampling context during preflight. The live window, player
//! and queued edits remain intact until a safe landing has been found.
use super::*;
use craftverse_engine::{WorldBounds, terrain::dimensions::Instance};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Request {
    pub travel: StableId,
    #[serde(default)]
    pub entry: bool,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Journey {
    pub active: Option<StableId>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    gates: BTreeSet<StableId>,
    stops: BTreeMap<StableId, ([i64; 3], [i32; 3], bool)>,
    ticks: BTreeMap<StableId, u64>,
}
impl Journey {
    pub fn empty(&self) -> bool {
        self.active.is_none() && self.ticks.is_empty() && self.stops.is_empty()
    }
    pub fn valid(&self, p: &Play) -> bool {
        self.gates
            .iter()
            .all(|id| p.game.gate.is_some() && self.stops.contains_key(id))
            && self
                .active
                .iter()
                .chain(self.ticks.keys())
                .all(|id| p.game.travel.contains(id))
            && self.stops.iter().all(|(id, (xyz, offset, flight))| {
                (!flight || p.creative)
                    && p.game.travel.contains(id)
                    && xyz.iter().all(|n| n.unsigned_abs() < 1 << 30)
                    && offset.iter().all(|n| (0..UNIT).contains(n))
                    && p.destination(id)
                        .is_some_and(|d| d.bounds.contains(Block(*xyz)))
            })
    }
    pub fn elapsed(&self, id: &StableId) -> u64 {
        self.ticks.get(id).copied().unwrap_or(0)
    }
    pub fn tick(&mut self, id: &StableId) {
        if self.active.is_some() {
            let t = self.ticks.entry(id.clone()).or_default();
            *t = t.saturating_add(1);
        }
    }
}

#[derive(Clone)]
pub(super) struct Destination {
    algorithm: Algorithm,
    id: StableId,
    generator: Generator,
    pub bounds: WorldBounds,
    entry: Block,
}
impl Play {
    pub(super) fn is_terrain(&self) -> bool {
        self.algorithm == Algorithm::Terrain
    }

    pub(super) fn natural_entry(
        catalog: &Catalog,
        spec: &Instance,
        generator: Generator,
        algorithm: Algorithm,
    ) -> Option<Block> {
        if algorithm == Algorithm::Terrain {
            let (x, z) = generator.land_start();
            let c = generator.column(x, z);
            Some(Block([x, c.water.unwrap_or(c.height) + 1, z]))
        } else {
            catalog.sampler(spec, generator)?.safe_entry()
        }
    }

    pub(super) fn destination(&self, id: &StableId) -> Option<Destination> {
        if id != &self.start_id && !self.game.travel.contains(id) {
            return None;
        }
        let t = self.catalog.template(self.game.template.as_str())?;
        let spec = t.instances.iter().find(|s| &s.id == id)?;
        let kind = self.catalog.dimension(spec.dimension.as_str())?;
        let [a, b] = kind.bounds;
        let algorithm = kind.algorithm;
        let (generator, entry) = if id == &self.start_id {
            (self.start_generator, self.start_spawn)
        } else {
            let generator = kind.configure(Generator::new(self.seed ^ spec.salt))?;
            let entry = Self::natural_entry(&self.catalog, spec, generator, algorithm)?;
            (generator, entry)
        };
        Some(Destination {
            algorithm,
            id: id.clone(),
            generator,
            bounds: WorldBounds::new(a, b)?,
            entry,
        })
    }
    pub(super) fn change_instance(&mut self, d: Destination) {
        if self.instance == d.id {
            return;
        }
        let old = std::mem::replace(&mut self.instance, d.id);
        self.away
            .insert(old, std::mem::take(&mut self.window.journal));
        self.window.journal = self.away.remove(&self.instance).unwrap_or_default();
        self.spawn_point = d.entry;
        self.home = d.entry.into();
        self.generator = d.generator;
        self.algorithm = d.algorithm;
        self.bounds = d.bounds;
    }
    pub(super) fn rebuild(&mut self) {
        self.dormant.remove(&self.instance);
        self.input.cancel();
        let journal = std::mem::take(&mut self.window.journal);
        self.window = Default::default();
        self.window.journal = journal;
        self.world = World::new(self.bounds).with_cover_states(&self.materials.covers);
        self.loaded.clear();
        self.light = Default::default();
        self.landscape = Default::default();
        self.explore();
        self.stream();
    }
    // A foot box may straddle four chunks. Check every occupied voxel,
    // including the saved sub-block offset, before restoring exact position.
    fn safe_return(&self, [x, y, z]: [i64; 3], offset: [i32; 3], flight: bool) -> bool {
        let a = &self.game.actor;
        let extent = |i: usize, n: i32| i64::from((offset[i] + n - 1) / UNIT);
        let mut cache = BTreeMap::new();
        let mut supported = false;
        for dx in 0..=extent(0, 2 * a.half) {
            for dz in 0..=extent(2, 2 * a.half) {
                for dy in -1..=extent(1, a.height) {
                    let b = Block([x + dx, y + dy, z + dz]);
                    if !self.bounds.contains(b) {
                        return false;
                    }
                    let pos = b.into();
                    let sections = cache.entry(pos).or_insert_with(|| {
                        self.sections_at(pos, &self.columns(pos), self.deep_at(Block([x, y, z])))
                    });
                    let (s, l) = b.split();
                    if let Some(v) = sections.get(&s.0[1]).and_then(|section| section.get(l)) {
                        if dy >= 0 {
                            return false;
                        }
                        supported |= self.shapes.shape(v)
                            == craftverse_engine::physics::Shape::Full
                            && v.id.index() as usize != self.materials.liquid;
                    }
                }
            }
        }
        flight || (supported && offset[1] == 0)
    }
    fn is_gate(&self, v: Option<Voxel>) -> bool {
        v.is_some_and(|v| {
            Some(&self.materials.entries[v.id.index() as usize].state.id) == self.game.gate.as_ref()
        })
    }
    fn support(feet: Block) -> Block {
        let [x, y, z] = feet.0;
        Block([x, y - 1, z])
    }
    pub(super) fn on_gate(&self) -> bool {
        self.grounded
            && !self.flying
            && self.is_gate(
                self.world
                    .get(Self::support(self.actor.body.origin().0))
                    .ok()
                    .flatten(),
            )
    }
    fn gate_exists(&self, feet: Block) -> bool {
        let block = Self::support(feet);
        let pos = block.into();
        let (s, l) = block.split();
        let sections = self.sections_at(pos, &self.columns(pos), self.deep_at(feet));
        self.is_gate(sections.get(&s.0[1]).and_then(|s| s.get(l)))
    }
    pub(super) fn travel(&mut self, id: StableId, entry: bool) -> Option<()> {
        if self.dead() || self.instance == id || !self.game.travel.contains(&id) {
            return None;
        }
        let target = self.destination(&id)?;
        let old = Destination {
            algorithm: self.algorithm,
            id: self.instance.clone(),
            generator: self.generator,
            bounds: self.bounds,
            entry: self.spawn_point,
        };
        let gated = self.on_gate();
        let last = if entry {
            None
        } else {
            self.journey.stops.get(&id).copied()
        };
        let preferred = last.map_or(target.entry, |(xyz, _, _)| Block(xyz));
        // A view swap while processing another actor is not a journey.
        // Only settle this traveller, while the origin dimension is live.
        self.close_panel();
        self.change_instance(target);
        if !entry && self.journey.gates.contains(&id) && !self.gate_exists(preferred) {
            self.change_instance(old);
            return None;
        }
        let landing = last
            .and_then(|(xyz, off, flight)| {
                let a = &self.game.actor;
                let body = Aabb::new(Block(xyz), off, [2 * a.half, a.height, 2 * a.half]).ok()?;
                self.safe_return(xyz, off, flight).then_some((body, flight))
            })
            .or_else(|| {
                let feet = self.safe_near(preferred, [0, 0])?;
                Some((self.game.actor.body(feet)?, false))
            });
        let Some((body, flight)) = landing else {
            self.change_instance(old);
            return None;
        };
        let (base, off) = self.actor.body.origin();
        if gated {
            self.journey.gates.insert(old.id.clone());
        } else {
            self.journey.gates.remove(&old.id);
        }
        self.journey
            .stops
            .insert(old.id, (base.0, off, self.flying));
        self.journey.active = Some(id);
        self.actor.body = body;
        self.actor.eye_height = self.game.actor.eye;
        self.flying = flight;
        self.grounded = !flight;
        self.velocity = Velocity::default();
        self.rebuild();
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn go(p: &mut Play, id: &str) -> String {
        p.command(p.epoch(), &serde_json::json!({"travel":id}).to_string())
    }
    #[test]
    fn round_trip_persists_independent_edits_clock_and_pack() {
        let mut p = Play::new(42, true);
        let recipe = p.recipe();
        let items = p.items();
        for _ in 0..5 {
            p.step(0., 0., 0., false, false, false);
        }
        let home = p.eye();
        assert!(p.edit(0., -0.6, false, 0));
        assert_eq!(go(&mut p, "craftverse:world:nether"), "ok");
        while p.stream() {}
        p.step(0., 0., 0., false, false, false);
        let below = p.eye();
        assert!(p.edit(0., -0.8, false, 0));
        assert_eq!(p.recipe(), recipe);
        let mut q = Play::new(42, true);
        let keys = p.take_regions();
        assert_eq!(keys.iter().filter(|k| k.starts_with("surface/")).count(), 2);
        for k in keys {
            let data = p.region(&k).unwrap();
            assert!(q.restore_region(&k, &data));
        }
        assert!(q.restore_player(&p.player()));
        assert!(q.restore_items(&p.items()));
        assert_eq!(q.eye(), below);
        assert_eq!(p.window.journal, q.window.journal);
        assert_eq!(q.journey.elapsed(&q.instance), 1);
        assert_eq!(go(&mut q, "craftverse:world:overworld"), "ok");
        assert_eq!(q.eye(), home);
        assert_eq!(q.journey.elapsed(&q.instance), 5);
        assert_eq!(q.window.journal, p.away[&q.instance]);
        assert_eq!(q.items(), items);
        assert_eq!(go(&mut q, "craftverse:world:end"), "ok");
        assert_eq!(go(&mut q, "craftverse:world:nether"), "ok");
        assert_eq!(q.eye(), below);
    }
    #[test]
    fn rejected_destination_preserves_live_window() {
        let mut p = Play::new(42, false);
        let saved = (p.player(), p.items(), p.pressure());
        let id: StableId = "craftverse:world:end".to_owned().try_into().unwrap();
        let [x, y, z] = p.destination(&id).unwrap().entry.0;
        let wall = Some(p.voxel(p.materials.build[0].1));
        for dx in -4..=4 {
            for dz in -4..=4 {
                for dy in -4..=4 {
                    let b = Block([x + dx, y + dy, z + dz]);
                    p.away
                        .entry(id.clone())
                        .or_default()
                        .entry(b.into())
                        .or_default()
                        .insert(b, wall);
                }
            }
        }
        assert_eq!(go(&mut p, id.as_str()), "rejected");
        assert_eq!(go(&mut p, "unknown:world:missing"), "rejected");
        assert_eq!((p.player(), p.items(), p.pressure()), saved);
        assert!(p.pick(0., -0.6).is_some());
    }
}

#[test]
fn missing_return_gate_requires_explicit_entry_and_invalidates_old_intent() {
    let mut p = Play::new(42, true);
    assert!(p.bind_world("local:save:gate"));
    let [x, y, z] = p.spawn_point.0;
    let gate = Block([x, y - 1, z]);
    let voxel = p.voxel(p.materials.initial[p.game.gate.as_ref().unwrap()]);
    p.window
        .journal
        .entry(gate.into())
        .or_default()
        .insert(gate, Some(voxel));
    p.rebuild();
    assert!(p.on_gate());
    let intent = p
        .request_edit(0., -0.6, false, "craftverse:item:grass_block")
        .unwrap();
    let sky = r#"{"travel":"craftverse:world:end"}"#;
    assert_eq!(p.command(p.epoch(), sky), "ok");
    assert_eq!(p.commit_edit(&intent), "stale");
    let mut q = Play::new(42, true);
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    let before = (q.items(), q.player());
    // Another player removed the gate after departure.
    assert_eq!(
        q.command(q.epoch(), r#"{"travel":"craftverse:world:overworld"}"#),
        "rejected"
    );
    assert_eq!((q.items(), q.player()), before);
    assert_eq!(
        q.command(
            q.epoch(),
            r#"{"travel":"craftverse:world:overworld","entry":true}"#
        ),
        "ok"
    );
    assert_eq!(q.instance, q.start_id);
    assert_eq!(q.items(), p.items());
}
