//! Harvest drops belong to the dimension, independently of the miner or weather.
use super::*;
use craftverse_engine::inventory::{Stack, deposit};
use craftverse_engine::world::Cell;
use serde::{Deserialize, Serialize};

const LIMIT: usize = 256;
const PICKUP_DELAY: u16 = 30;
const LIFETIME: u16 = 18_000;
const WIDTH: i32 = UNIT / 4;
const INSET: i32 = (UNIT - WIDTH) / 2;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WorldDrop {
    pub at: [i64; 3],
    pub stack: Stack,
    pub height: i32,
    pub age: u16,
    velocity: i32,
    remainder: i32,
}

impl WorldDrop {
    fn new(at: Block, stack: Stack) -> Self {
        Self {
            at: at.0,
            stack,
            height: INSET,
            velocity: 0,
            remainder: 0,
            age: 0,
        }
    }
    fn motion(&self) -> Velocity {
        Velocity {
            raw: [0, self.velocity, 0],
            remainder: [0, self.remainder, 0],
        }
    }
    fn body(&self) -> Aabb {
        Aabb::new(Block(self.at), [INSET, self.height, INSET], [WIDTH; 3]).unwrap()
    }

    pub(super) fn visual(&self, play: &Play) -> ([f32; 3], u64) {
        let [x, y, z] = self.at.map(|n| n as f32);
        let bob = (f32::from(self.age) * 0.06).sin() * 0.04;
        let min = [
            x + 0.375,
            y + self.height as f32 / UNIT as f32 + 0.12 + bob,
            z + 0.375,
        ];
        let material = play
            .rules
            .catalog
            .item(self.stack.item.as_str())
            .and_then(|item| item.places.as_ref())
            .and_then(|state| play.materials.resolve(state))
            .map_or(0xe3c58e, |v| {
                play.materials.entries[v.id.index() as usize].render()
            });
        (min, material)
    }
}

impl climate::Simulation {
    // Reuse the world's pickup delay, lifetime and per-dimension limit.
    // Once full, leave every unaccepted stack with its current owner.
    pub(super) fn return_drops<'a>(
        &mut self,
        id: &StableId,
        at: Block,
        slots: impl Iterator<Item = &'a mut Option<Stack>>,
        climate: bool,
    ) -> bool {
        let drops = self.drops.entry(id.clone()).or_default();
        let before = drops.len();
        for slot in slots {
            if drops.len() >= LIMIT {
                break;
            }
            if let Some(stack) = slot.take() {
                drops.push(WorldDrop::new(at, stack));
            }
        }
        if drops.len() == before {
            return false;
        }
        if climate {
            self.cycles.entry(id.clone()).or_default();
        }
        self.dirty = true;
        true
    }
}

impl Play {
    pub(super) fn valid_drops(&self, sim: &climate::Simulation) -> bool {
        sim.drops.iter().all(|(id, drops)| {
            (1..=LIMIT).contains(&drops.len())
                && drops.iter().all(|drop| {
                    self.valid_at(id, drop.at)
                        && self.rules.catalog.valid(&drop.stack)
                        && (0..UNIT).contains(&drop.height)
                        && drop.motion().valid()
                        && drop.age < LIFETIME
                })
        })
    }

    // Fire and gravity both remove supports without a player action.
    // Collapse both halves once and reserve all drops before the world edit.
    pub(super) fn remove_with_attachments(&mut self, batch: &[Block]) -> Option<()> {
        self.replace_supports(batch, None)
    }
    pub(super) fn replace_supports(&mut self, batch: &[Block], replacement: Cell) -> Option<()> {
        let mut cells = BTreeSet::new();
        let mut releases = BTreeMap::new();
        for &at in batch {
            cells.insert(at);
            for (b, stack) in self.attached_to(at)? {
                cells.insert(b);
                releases.insert(b, stack);
            }
            if let Some([(lower, _), (upper, _)]) = self.door_pair(at) {
                cells.extend([lower, upper]);
            }
            if let Some([lower, upper]) = self.supported_door(at)? {
                cells.extend([lower, upper]);
                releases.insert(lower, self.door_item(lower)?);
            }
        }
        if self.sim.drops.get(&self.instance).map_or(0, Vec::len) + releases.len() > LIMIT {
            return None;
        }
        let commit = self
            .world
            .edit(cells.iter().map(|&b| {
                (
                    b,
                    if batch.contains(&b) {
                        replacement
                    } else {
                        None
                    },
                )
            }))
            .ok()?;
        self.input.material_update(&commit);
        for &at in &cells {
            if self
                .port_at(at)
                .is_some_and(|p| self.materials.doors.contains_key(&p.id))
            {
                self.track_port(at, None);
            }
        }
        self.record_commit(commit);
        if !releases.is_empty() {
            let drops = self.sim.drops.entry(self.instance.clone()).or_default();
            drops.extend(
                releases
                    .into_iter()
                    .map(|(at, item)| WorldDrop::new(at, item)),
            );
            self.sim.dirty = true;
        }
        Some(())
    }

    // Check space before committing the replacement. A failed edit cannot yield a byproduct.
    pub(super) fn commit_tool_change(
        &mut self,
        hit: Hit,
        replacement: Voxel,
        drop: Option<Stack>,
    ) -> Result<(), &'static str> {
        let at = hit.block;
        let dest = Block(std::array::from_fn(|i| at.0[i] + hit.normal[i]));
        if drop.is_some() {
            if !self.valid_at(&self.instance, dest.0) || self.world.get(dest) != Ok(None) {
                return Err("rejected");
            }
            if self
                .sim
                .drops
                .get(&self.instance)
                .is_some_and(|v| v.len() >= LIMIT)
            {
                return Err("full");
            }
        }
        let commit = self
            .world
            .edit([(at, Some(replacement))])
            .map_err(|_| "rejected")?;
        if let Some(stack) = drop {
            self.sim.return_drops(
                &self.instance,
                dest,
                std::iter::once(&mut Some(stack)),
                self.game.climate.is_some(),
            );
        }
        self.ignite(at.0);
        self.record_commit(commit);
        Ok(())
    }

    pub(super) fn harvest_into_world(
        &mut self,
        yaw: f32,
        pitch: f32,
        at: Block,
        stacks: Vec<Stack>,
    ) -> &'static str {
        self.harvest_leaving(yaw, pitch, at, stacks, None)
    }
    pub(super) fn harvest_leaving(
        &mut self,
        yaw: f32,
        pitch: f32,
        at: Block,
        mut stacks: Vec<Stack>,
        replacement: Cell,
    ) -> &'static str {
        if at.0[1] <= self.bounds.heights().start
            || (self.algorithm == Algorithm::Cavern
                && self
                    .sampler()
                    .and_then(|d| d.sample(at).and_then(|s| s.material))
                    == Some(Material::Bedrock))
        {
            return "rejected";
        }
        let Some(supported) = self.supported_door(at) else {
            return "rejected";
        };
        let Some(mut mounts) = self.attached_to(at) else {
            return "rejected";
        };
        let mut links = Vec::new();
        if let Some(pair) = supported {
            links.extend(pair.map(|b| (b, None)));
        }
        links.extend(mounts.iter().map(|(b, _)| (*b, None)));
        if let Some(crop) = &self.game.crop
            && self.block_name(at.0) == Some(&crop.soil)
        {
            let above = Block(flow::around(at.0)[5]);
            if self.block_name(above.0) == Some(&crop.plant)
                && let Ok(Some(plant)) = self.world.get(above)
            {
                links.push((above, None));
                if !self.creative {
                    stacks.extend(crop.harvest(&self.materials, plant).cloned());
                }
            }
        }
        if self.creative {
            mounts.clear();
        }
        if !self.creative
            && let Some([lower, _]) = supported
        {
            let Some(stack) = self.door_item(lower) else {
                return "rejected";
            };
            stacks.push(stack);
        }
        // Reserve space for the entire break before the terrain transaction
        // retires the port. Its contents drop even when the block yields no loot.
        if let Some(port) = self.port_at(at)
            && self.rules.world_device(&port.id)
        {
            stacks.extend(port.cargo.iter().flatten().cloned());
            if let Some(m) = &port.process {
                stacks.extend(m.slots.iter().chain([&m.output]).flatten().cloned());
            }
        }
        if self.sim.drops.get(&self.instance).map_or(0, Vec::len) + stacks.len() + mounts.len()
            > LIMIT
        {
            return "full";
        }
        let action = replacement.map_or(Action::Dig(at), |v| Action::DigLeaving(at, v));
        if !self.commit_block(yaw, pitch, action, links) {
            return "rejected";
        }
        if stacks.is_empty() && mounts.is_empty() {
            return "ok";
        }
        if self.game.climate.is_some() {
            self.sim.cycles.entry(self.instance.clone()).or_default();
        }
        let drops = self.sim.drops.entry(self.instance.clone()).or_default();
        drops.extend(stacks.into_iter().map(|stack| WorldDrop::new(at, stack)));
        drops.extend(
            mounts
                .into_iter()
                .map(|(b, stack)| WorldDrop::new(b, stack)),
        );
        self.sim.dirty = true;
        "ok"
    }

    // Do not displace a mounted item unless its drop and the entire fluid
    // move can both commit, including when flowing across chunk boundaries.
    pub(super) fn flow_into(
        &mut self,
        dest: Block,
        from: Option<Block>,
        liquid: Voxel,
    ) -> Option<()> {
        let release = if let Some(v) = self.world.get(dest).ok()? {
            let id = &self.materials.entries[v.id.index() as usize].state.id;
            let stack = self.materials.mounts.recovery(id)?;
            if self
                .sim
                .drops
                .get(&self.instance)
                .is_some_and(|d| d.len() >= LIMIT)
            {
                return None;
            }
            Some(WorldDrop::new(dest, stack))
        } else {
            None
        };
        let commit = self
            .world
            .edit(
                from.map(|b| (b, None))
                    .into_iter()
                    .chain([(dest, Some(liquid))]),
            )
            .ok()?;
        self.record_commit(commit);
        if let Some(drop) = release {
            self.sim
                .drops
                .entry(self.instance.clone())
                .or_default()
                .push(drop);
            self.sim.dirty = true;
        }
        Some(())
    }

    // Run once per simulated dimension, even with several participants.
    pub(super) fn advance_drops(&mut self) -> bool {
        let terrain = self.is_terrain().then_some(&self.generator);
        let Some(drops) = self.sim.drops.get_mut(&self.instance) else {
            return false;
        };
        let space = Space {
            world: &self.world,
            shapes: &self.shapes,
        };
        let mut changed = false;
        drops.retain_mut(|drop| {
            if !self.loaded.contains(&Block(drop.at).into()) {
                return true;
            }
            changed = true;
            drop.age += 1;
            if drop.age >= LIFETIME {
                return false;
            }
            let medium = self.materials.environment(
                &self.world,
                terrain,
                Block(drop.at),
                &self.game.physics,
            );
            let speed = drop
                .motion()
                .advance(medium.forces(&self.game.physics, false), [0.; 3]);
            if let Ok(next) = space.move_body(drop.body(), speed.delta(), 0) {
                let (block, offset) = next.body.origin();
                if self.bounds.contains(block) {
                    drop.at = block.0;
                    drop.height = offset[1];
                    let after = speed.after_motion(next.moved, next.grounded);
                    drop.velocity = after.raw[1];
                    drop.remainder = after.remainder[1];
                }
            }
            true
        });
        if drops.is_empty() {
            self.sim.drops.remove(&self.instance);
        }
        self.sim.dirty |= changed;
        changed
    }

    // Inventory ownership changes only here, with the current actor installed.
    pub(super) fn collect_drops(&mut self) -> bool {
        if !self.permit().use_items || self.dead() {
            return false;
        }
        let Some(drops) = self.sim.drops.get_mut(&self.instance) else {
            return false;
        };
        let (base, [x, y, z]) = self.actor.body.origin();
        let [w, h, d] = self.actor.body.size();
        let reach = Aabb::new(
            base,
            [x - UNIT, y - UNIT / 2, z - UNIT],
            [w + 2 * UNIT, h + UNIT, d + 2 * UNIT],
        )
        .unwrap();
        let mut changed = false;
        drops.retain_mut(|drop| {
            if drop.age < PICKUP_DELAY
                || !self.loaded.contains(&Block(drop.at).into())
                || !reach.intersects(drop.body())
            {
                return true;
            }
            let bag = &mut self.items.backpack;
            bag.resize(self.rules.capacity, None);
            let mut stack = Some(drop.stack.clone());
            let limit = self.rules.catalog.limit(&stack);
            changed |= deposit(&mut stack, bag, limit);
            if let Some(rest) = stack {
                drop.stack = rest;
                true
            } else {
                false
            }
        });
        if drops.is_empty() {
            self.sim.drops.remove(&self.instance);
        }
        self.sim.dirty |= changed;
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn fixture(count: u16, age: u16) -> Play {
        let mut p = Play::new(42, false);
        p.advance_simulation();
        let (feet, _) = p.actor.body.origin();
        let drop = WorldDrop {
            at: feet.0,
            stack: serde_json::from_value(json!({"item":"craftverse:item:oak_log","count":count}))
                .unwrap(),
            height: INSET,
            velocity: 0,
            remainder: 0,
            age,
        };
        p.sim.drops.insert(p.instance.clone(), vec![drop]);
        p
    }

    #[test]
    fn miniature_uses_the_placed_material_and_disappears_after_pickup() {
        let mut p = fixture(1, PICKUP_DELAY);
        let pose = craftverse_engine::mesh::Pose {
            origin: p.eye().try_into().unwrap(),
            yaw: 0.,
            pitch: -0.48,
            fov_y: 70f32.to_radians(),
            aspect: 16. / 9.,
            near: 0.04,
            far: 4096.,
        };
        let tile = p
            .materials
            .entries
            .iter()
            .find(|e| e.state.id.name() == "oak_log")
            .unwrap()
            .render()
            >> 24;
        let miniatures = |p: &mut Play| {
            p.frame(pose, 540)
                .upload
                .into_iter()
                .filter(|(key, _)| *key == view::Key::Dynamic)
                .flat_map(|(_, patches)| patches)
                .filter(|patch| patch[3] as u32 >> 14 == 18)
                .collect::<Vec<_>>()
        };
        let patches = miniatures(&mut p);
        assert_eq!(patches.len(), 1);
        assert_eq!((patches[0][3] as u64 >> 3) & 2047, tile);
        assert_eq!(patches[0][7..], [0.25; 2]);
        assert!(p.collect_drops());
        assert!(miniatures(&mut p).is_empty());
    }

    #[test]
    fn aging_pauses_unloaded_and_expiry_removes_the_saved_stack() {
        let mut p = fixture(1, LIFETIME - 2);
        let loaded = std::mem::take(&mut p.loaded);
        assert!(!p.advance_drops());
        p.loaded = loaded;
        assert!(p.advance_drops());
        let settled = &p.sim.drops[&p.instance][0];
        assert_eq!(settled.age, LIFETIME - 1);
        assert!(settled.height < INSET);
        p.take_regions();
        assert!(p.advance_drops());
        assert!(p.sim.drops.is_empty());
        assert!(p.take_regions().iter().any(|key| key == "simulation"));
        assert!(!p.region("simulation").unwrap().contains("drops"));
    }

    #[test]
    fn only_the_portion_that_fits_transfers_to_an_authorized_nearby_player() {
        let mut p = fixture(4, PICKUP_DELAY);
        let mut stack = p.sim.drops[&p.instance][0].stack.clone();
        stack.count = 64.try_into().unwrap();
        p.items.backpack = vec![Some(stack); p.rules.capacity];
        p.items.backpack[0].as_mut().unwrap().count = 63.try_into().unwrap();
        p.set_permissions(Permissions {
            use_items: false,
            ..Permissions::LOCAL
        });
        assert!(!p.collect_drops());
        p.set_permissions(Permissions::LOCAL);
        p.sim.drops.get_mut(&p.instance).unwrap()[0].at[0] += 3;
        assert!(!p.collect_drops());
        p.sim.drops.get_mut(&p.instance).unwrap()[0].at[0] -= 3;
        assert!(p.collect_drops());
        assert_eq!(p.items.backpack[0].as_ref().unwrap().count.get(), 64);
        assert!(!p.collect_drops());
        assert_eq!(p.sim.drops[&p.instance][0].stack.count.get(), 3);
        p.items.backpack[1] = None;
        assert!(p.collect_drops());
        assert_eq!(p.items.backpack[1].as_ref().unwrap().count.get(), 3);
        assert!(p.sim.drops.is_empty());
    }

    #[test]
    fn reject_invalid_world_stacks_and_preserve_blocks_at_the_dimension_limit() {
        let mut p = fixture(1, PICKUP_DELAY);
        let id = p.instance.clone();
        let saved = p.region("simulation").unwrap();
        assert!(p.inspect_region("simulation", &saved));
        for (field, value) in [
            ("age", json!(LIFETIME)),
            ("height", json!(UNIT)),
            ("at", json!([0, i64::MAX, 0])),
            ("velocity", json!(Velocity::LIMIT + 1)),
            ("remainder", json!(i32::MAX)),
            (
                "stack",
                json!({"item":"craftverse:item:oak_log","count":65}),
            ),
            ("stack", json!({"item":"craftverse:item:unknown","count":1})),
        ] {
            let mut bad: Value = serde_json::from_str(&saved).unwrap();
            bad["drops"][id.as_str()][0][field] = value.clone();
            let bad: climate::Simulation = serde_json::from_value(bad).unwrap();
            assert!(
                !p.inspect_region("simulation", &serde_json::to_string(&bad).unwrap()),
                "{field}: {value}"
            );
        }
        let drops = p.sim.drops.get_mut(&id).unwrap();
        let data = serde_json::to_string(&drops[0]).unwrap();
        drops.resize_with(LIMIT, || serde_json::from_str(&data).unwrap());
        let full = p.region("simulation").unwrap();
        assert!(p.inspect_region("simulation", &full));
        let at = p.pick(0., -0.48).unwrap().block;
        let stack = p.sim.drops[&id][0].stack.clone();
        assert_eq!(p.harvest_into_world(0., -0.48, at, vec![stack]), "full");
        assert!(p.world.get(at).unwrap().is_some());
        assert_eq!(p.region("simulation").unwrap(), full);
        assert!(p.bind_world("local:save:full"));
        let soil = p.materials.initial["craftverse:block:rooted_dirt"];
        crate::flow::tests::put(&mut p, at.0, Some(soil));
        p.items.backpack = serde_json::from_value(json!([
            {"item":"craftverse:item:wooden_hoe","count":1,"durability":1}
        ]))
        .unwrap();
        assert_eq!(
            p.command(
                p.epoch(),
                r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.48}"#
            ),
            "full"
        );
        assert_eq!(p.world.get(at).unwrap(), Some(p.voxel(soil)));
        assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(1));
        p.sim
            .drops
            .get_mut(&id)
            .unwrap()
            .push(serde_json::from_str(&data).unwrap());
        let overflow = p.region("simulation").unwrap();
        assert!(!p.inspect_region("simulation", &overflow));
    }

    #[test]
    fn shared_drop_ages_once_and_is_claimed_once() {
        let mut p = fixture(1, PICKUP_DELAY - 6);
        let peers = [
            ("player/anna", "1", false),
            ("player/ben", "2", true),
            ("player/charlie", "3", true),
        ];
        for (key, session, build) in peers {
            assert!(p.admit("room", key, session, "", build));
        }
        p.party_tick(true);
        assert_eq!(p.sim.drops[&p.instance][0].age, PICKUP_DELAY - 3);
        for (key, session, _) in peers {
            let v: Value = serde_json::from_str(&p.patch_for(key, session).unwrap()).unwrap();
            assert_eq!(v["drops"].as_array().unwrap().len(), 1);
        }
        p.party_tick(true);
        assert!(p.sim.drops.is_empty());
        let mut received = 0;
        for (key, session, build) in peers {
            let v: Value = serde_json::from_str(&p.patch_for(key, session).unwrap()).unwrap();
            assert_eq!(v["drops"], json!([]));
            for s in v["bag"].as_array().unwrap().iter().filter(|s| !s.is_null()) {
                assert!(build);
                assert_eq!(s["item"], "craftverse:item:oak_log");
                received += s["count"].as_u64().unwrap();
            }
        }
        assert_eq!(received, 1);
    }
}

#[cfg(test)]
mod buoyancy_tests {
    use super::*;

    #[test]
    fn floating_stack_survives_reload_and_stays_at_surface() {
        for id in ["craftverse:block:water", "craftverse:block:lava"] {
            let mut p = Play::new(42, true);
            let [x, y, z] = p.spawn_point.0;
            let bottom = Block([x, y + 5, z]);
            let v = p.voxel(p.materials.initial[id]);
            let commit = p
                .world
                .edit((5..9).map(|h| (Block([x, y + h, z]), Some(v))))
                .unwrap();
            p.record_commit(commit);
            let stack =
                serde_json::from_str(r#"{"item":"craftverse:item:oak_log","count":1}"#).unwrap();
            p.sim
                .drops
                .insert(p.instance.clone(), vec![WorldDrop::new(bottom, stack)]);
            flow::tests::tick(&mut p, 60);
            let d = &p.sim.drops[&p.instance][0];
            assert!(d.velocity > 0 && (d.at[1] > bottom.0[1] || d.height > INSET));
            let mut q = flow::tests::reload(&mut p, Play::new(42, true));
            flow::tests::tick(&mut p, 20);
            flow::tests::tick(&mut q, 20);
            assert_eq!(p.region("simulation"), q.region("simulation"));
            flow::tests::tick(&mut q, 1100);
            let d = &q.sim.drops[&q.instance][0];
            let surface = (d.at[1] - y - 9) as i32 * UNIT + d.height;
            assert!(surface.abs() < UNIT / 8, "{id}: {surface}");
        }
    }
}
