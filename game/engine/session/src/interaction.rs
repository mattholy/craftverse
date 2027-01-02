//! Host-only input. A panel or package never receives Play or the right to issue intents.
use super::*;
use craftverse_engine::inventory::{deposit, take, wear};

/// An upper bound on player actions, owned by the host.
#[derive(Copy, Clone)]
pub struct Permissions {
    pub dig: bool,
    pub place: bool,
    pub use_items: bool,
    pub modes: bool,
}
impl Permissions {
    pub const LOCAL: Self = Self {
        dig: true,
        place: true,
        use_items: true,
        modes: true,
    };
}
impl Play {
    pub fn set_permissions(&mut self, permissions: Permissions) {
        self.cancel_input();
        self.permissions = permissions;
    }
}
struct Mining {
    target: Block,
    revision: u64,
    slot: usize,
    held: craftverse_engine::inventory::Slot,
    elapsed: u16,
    ticks: u16,
}

#[derive(Default)]
pub(super) struct Input {
    pub(super) world: Option<StableId>,
    pub(super) secondary: bool,
    pub(super) panel: Option<access::Grant>,
    serial: u32,
    pending: Option<Intent>,
    pub(super) spent: bool,
    mining: Option<Mining>,
}
impl Input {
    pub(super) fn cancel(&mut self) {
        self.panel = None;
        self.pending = None;
        self.mining = None;
    }
    pub(super) fn advance(&mut self) {
        self.pending = None;
        if !std::mem::take(&mut self.spent) {
            self.mining = None;
        }
    }
    pub(super) fn percent(&self) -> u32 {
        self.mining
            .as_ref()
            .map_or(0, |m| 100 * u32::from(m.elapsed) / u32::from(m.ticks))
    }

    pub(super) fn uses_aim(&self) -> bool {
        self.panel.is_some() || self.mining.is_some()
    }

    // A nearby material tick can advance the chunk revision without touching the target.
    pub(super) fn material_update(&mut self, commit: &craftverse_engine::world::Commit) {
        if let Some(m) = &mut self.mining
            && !commit.changes.contains_key(&m.target)
            && let Some(r) = commit.revisions.get(&m.target.into())
            && m.revision == r.base
        {
            m.revision = r.current;
        }
    }
    pub(super) fn mining_at(&self, at: Block) -> bool {
        self.mining.as_ref().is_some_and(|m| m.target == at)
    }
    pub(super) fn stop_mining(&mut self) {
        self.mining = None;
    }

    // A reliable edit already paid for this simulation step when spent is
    // set. Held input can fill gaps, but only the next edit may finish it.
    pub(super) fn continue_mining(&mut self) {
        if !self.spent
            && let Some(m) = &mut self.mining
        {
            m.elapsed = (m.elapsed + 1).min(m.ticks - 1);
            self.spent = true;
        }
    }
}
struct Intent {
    yaw: f32,
    pitch: f32,
    place: bool,
    index: usize,
    event: String,
}

impl Play {
    pub(super) fn check_mining(&mut self, yaw: f32, pitch: f32) {
        let Some(m) = &self.input.mining else { return };
        if self.dead()
            || !self.permit().dig
            || self.items.backpack.get(m.slot).and_then(Option::as_ref) != m.held.as_ref()
            || self.pick(yaw, pitch).map(|hit| hit.block) != Some(m.target)
            || !self
                .world
                .chunk(m.target.into())
                .is_ok_and(|c| c.revision() == m.revision)
        {
            self.input.stop_mining();
        }
    }

    fn event(&self, yaw: f32, pitch: f32, place: bool, index: usize) -> Option<String> {
        if self.dead() || self.epoch == 0 || !yaw.is_finite() || !pitch.is_finite() {
            return None;
        }
        if !(if place {
            self.permit().place
        } else {
            self.permit().dig
        }) {
            return None;
        }
        let hit = self.pick(yaw, pitch)?;
        let voxel = self.world.get(hit.block).ok()??;
        let state = &self.materials.entries[voxel.id.index() as usize].state;
        if place && !self.can_build_against(&state.id, index) {
            return None;
        }
        let command = if self.creative {
            if place {
                let item = &self.materials.build.get(index)?.0;
                serde_json::json!({"place":item})
            } else {
                serde_json::json!("dig")
            }
        } else {
            if index >= self.rules.capacity.min(9) {
                return None;
            }
            serde_json::json!({"place":place,"slot":index,"held":self.items.backpack.get(index)})
        };
        // A placement through a half block can also change the adjacent
        // chunk. Invalidate the intent if that destination changed meanwhile.
        let next = Block(std::array::from_fn(|i| hit.block.0[i] + hit.normal[i]));
        let adjacent_revision = if place && ChunkPos::from(next) != ChunkPos::from(hit.block) {
            self.world
                .chunk(next.into())
                .ok()
                .map(|c| c.revision().to_string())
        } else {
            None
        };
        Some(serde_json::json!({
          "version":1,"epoch":self.epoch,"request":self.input.serial,
          "world":self.input.world.as_ref()?,"instance":self.instance,"actor":format!("local:entity:p{}",self.epoch),
          "position":hit.block.0,"face":hit.normal,"target":state,
          "revision":self.world.chunk(hit.block.into()).ok()?.revision().to_string(),
          "adjacentRevision":adjacent_revision, "command":command
        }).to_string())
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Bind once after restoring the journal. Use an opaque session actor, never a public key.
    pub fn bind_world(&mut self, world: &str) -> bool {
        if self.epoch == 0 || self.input.world.is_some() || world.len() > 96 {
            return false;
        }
        self.input.world = StableId::try_from(world.to_owned())
            .and_then(|id| id.require("save"))
            .ok();
        self.input.world.is_some()
    }
    pub fn request_edit(
        &mut self,
        yaw: f32,
        pitch: f32,
        place: bool,
        item: &str,
    ) -> Option<String> {
        self.close_panel();
        self.input.pending = None;
        self.input.serial = self.input.serial.checked_add(1)?;
        let index = if self.creative && !place && item.is_empty() {
            // Empty creative slots can dig. No build entry is resolved for this operation.
            usize::MAX
        } else if self.creative {
            self.materials
                .build
                .iter()
                .position(|(id, _)| id.as_str() == item)?
        } else {
            item.parse().ok()?
        };
        let event = self.event(yaw, pitch, place, index)?;
        self.input.pending = Some(Intent {
            yaw,
            pitch,
            place,
            index,
            event: event.clone(),
        });
        Some(event)
    }
    pub fn commit_edit(&mut self, event: &str) -> String {
        let Some(intent) = &self.input.pending else {
            return "stale".into();
        };
        if self.epoch == 0 || event != intent.event {
            return "stale".into();
        }
        let Intent {
            yaw,
            pitch,
            place,
            index,
            ..
        } = self.input.pending.take().unwrap();

        if self.event(yaw, pitch, place, index).as_deref() != Some(event) {
            return "stale".into();
        }
        if !self.creative {
            return self.survival_edit(yaw, pitch, place, index).into();
        }
        if self.edit(yaw, pitch, place, index) {
            "ok"
        } else {
            "rejected"
        }
        .into()
    }
}

#[test]
fn intents_are_scoped_and_single_use() {
    use serde_json::{Value, json};
    let mut p = Play::new(42, true);
    assert!(!p.bind_world("local:one"));
    assert!(!p.bind_world("local:world:one"));
    assert!(p.bind_world("local:save:one"));
    assert!(!p.bind_world("local:save:two"));
    let item = "craftverse:item:glowstone";
    assert!(
        p.request_edit(0., -0.48, true, "craftverse:block:glowstone")
            .is_none()
    );
    assert!(
        p.request_edit(0., -0.48, true, "craftverse:glowstone")
            .is_none()
    );
    let e = p.request_edit(0., -0.48, true, item).unwrap();
    let payload: Value = serde_json::from_str(&e).unwrap();
    assert_eq!(payload["command"]["place"], item);
    assert_eq!(payload["instance"], "craftverse:world:overworld");
    assert_eq!(payload["world"], "local:save:one");
    assert!(
        payload["target"]["id"]
            .as_str()
            .unwrap()
            .starts_with("craftverse:block:")
    );
    let before = p.target(0., -0.48);
    for field in [
        "actor",
        "instance",
        "world",
        "command",
        "position",
        "target",
        "revision",
        "epoch",
        "face",
        "request",
        "adjacentRevision",
    ] {
        let mut forged: Value = serde_json::from_str(&e).unwrap();
        forged[field] = json!("other:world:fake");
        assert_eq!(p.commit_edit(&forged.to_string()), "stale");
        assert_eq!(p.target(0., -0.48), before);
        assert!(p.take_regions().is_empty());
    }
    assert_eq!(p.commit_edit(&e), "ok");
    assert_eq!(p.commit_edit(&e), "stale");
    let stale = p.request_edit(0., -0.48, false, item).unwrap();
    let hit = p.pick(0., -0.48).unwrap();
    p.world.set(hit.block, None).unwrap();
    assert_eq!(p.commit_edit(&stale), "stale");
    let mut other = Play::new(42, false);
    assert!(other.bind_world("local:save:one"));
    assert!(other.request_edit(0., -0.48, false, item).is_none());
    assert_eq!(other.commit_edit(&e), "stale");

    assert!(other.take_regions().is_empty());
    other.close();
    assert!(other.request_edit(0., -0.48, true, item).is_none());
}

impl Play {
    pub(super) fn targets_liquid(&self, slot: usize) -> bool {
        !self.creative
            && self
                .items
                .backpack
                .get(slot)
                .and_then(Option::as_ref)
                .is_some_and(|stack| self.rules.catalog.targets_medium(&stack.item))
    }
    pub(super) fn pick_for_use(&self, yaw: f32, pitch: f32, slot: usize) -> Option<Hit> {
        if !self.targets_liquid(slot) {
            return self.pick(yaw, pitch);
        }
        self.space()
            .raycast_matching(
                self.actor.camera().ok()?,
                direction(yaw, pitch),
                self.actor.reach,
                |id| {
                    id.index() as usize == self.materials.liquid
                        || self
                            .rules
                            .catalog
                            .collectible(&self.materials.entries[id.index() as usize].state.id)
                },
            )
            .ok()
            .flatten()
    }

    fn can_lower_surface(&self, at: Block) -> bool {
        self.supported_door(at) == Some(None)
            && self.attached_to(at).is_some_and(|links| links.is_empty())
            && self
                .game
                .crop
                .as_ref()
                .is_none_or(|c| self.block_name(flow::around(at.0)[5]) != Some(&c.plant))
    }

    fn exchange_item(
        &mut self,
        at: Block,
        slot: usize,
        output: StableId,
        result: Option<StableId>,
        collect: bool,
    ) -> &'static str {
        let permission = self.permit();
        if !permission.use_items
            || self.input.world.is_none()
            || self.input.spent
            || self.observing()
            || self.port_at(at).is_some()
        {
            return "rejected";
        }
        // Stage both sides. A stack of empty containers needs room for the filled one.
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        let Some(mut product) = take(&mut bag[slot], 1) else {
            return "rejected";
        };
        product.item = output;
        if bag[slot].is_none() {
            bag[slot] = Some(product);
        } else {
            let mut stack = Some(product);
            let limit = self.rules.catalog.limit(&stack);
            deposit(&mut stack, &mut bag, limit);
            if stack.is_some() {
                return "full";
            }
        }
        if collect {
            if !permission.dig
                || !self.can_lower_surface(at)
                || at.0[1] <= self.bounds.heights().start
            {
                return "rejected";
            }
            if self.partial_fluid(at) {
                return "rejected";
            }
            let primary = self.block_name(at.0) == Some(&self.game.layers.liquid);
            let Ok(commit) = self.world.edit([(at, None)]) else {
                return "rejected";
            };
            self.track_water(at, None);
            if primary {
                self.wake_sources(at);
            }
            self.ignite(at.0);
            self.record_commit(commit);
        } else if let Some(id) = result {
            if !permission.dig || !permission.place || !self.can_lower_surface(at) {
                return "rejected";
            }
            let replacement = self.voxel(self.materials.initial[&id]);
            let Ok(commit) = self.world.edit([(at, Some(replacement))]) else {
                return "rejected";
            };
            self.ignite(at.0);
            self.record_commit(commit);
        }
        self.items.backpack = bag;
        self.input.cancel();
        self.input.spent = true;
        "ok"
    }

    pub(super) fn transform_block(&mut self, hit: Hit, slot: usize) -> Option<&'static str> {
        let at = hit.block;
        let voxel = self.world.get(at).ok()??;
        let state = &self.materials.entries[voxel.id.index() as usize].state;
        let mut held = self.items.backpack.get(slot)?.clone();
        if let Some((output, result, collect)) = self.rules.catalog.exchange(&held, &state.id) {
            return Some(self.exchange_item(at, slot, output.clone(), result.cloned(), collect));
        }
        if let Some(result) = self.use_material(hit, slot) {
            return Some(result);
        }
        let state = &self.materials.entries[voxel.id.index() as usize].state;
        let change = self.rules.catalog.transform(state, &held)?;
        let permission = self.permit();
        if !permission.dig
            || !permission.place
            || !permission.use_items
            || self.input.world.is_none()
            || self.input.spent
            || self.observing()
            || self.port_at(at).is_some()
            || (change.clear_above
                && (hit.normal[1] < 0 || self.world.get(Block(flow::around(at.0)[5])) != Ok(None)))
            || !wear(&mut held, change.wear)
        {
            return Some("rejected");
        }
        let replacement = if change.reset_state {
            self.voxel(self.materials.initial[change.result])
        } else {
            let mut next = state.clone();
            next.id = change.result.clone();
            let Some(v) = self.materials.resolve(&next) else {
                return Some("rejected");
            };
            v
        };
        if self.shapes.shape(voxel) != self.shapes.shape(replacement) && !self.can_lower_surface(at)
        {
            return Some("rejected");
        }
        if let Err(reason) = self.commit_tool_change(hit, replacement, change.drop.cloned()) {
            return Some(reason);
        }
        self.items.backpack[slot] = held;
        self.input.cancel();
        self.input.spent = true;
        Some("ok")
    }

    // Only called after verifying the single-use event and rechecking its ray.
    fn survival_edit(&mut self, yaw: f32, pitch: f32, place: bool, slot: usize) -> &'static str {
        if std::mem::replace(&mut self.input.spent, true) {
            return "stale";
        }
        let previous = self.input.mining.take();
        let mut bag = self.items.backpack.clone();
        bag.resize(self.rules.capacity, None);
        let mut index = 0;
        let mut growth = None;
        if place {
            let Some(stack) = take(&mut bag[slot], 1) else {
                return "denied";
            };
            let Some(i) = self
                .materials
                .build
                .iter()
                .position(|(id, _)| id == &stack.item)
            else {
                return "denied";
            };
            if let Some(empty) = self.rules.catalog.empty_container(&stack.item) {
                if !self.permit().use_items || bag[slot].is_some() {
                    return "rejected";
                }
                bag[slot] = Some(craftverse_engine::inventory::Stack {
                    item: empty.clone(),
                    ..stack
                });
            }
            index = i;
        } else {
            let target = self.pick(yaw, pitch).unwrap().block;
            self.illuminate(target);
            let revision = self.world.chunk(target.into()).unwrap().revision();
            let voxel = self.world.get(target).unwrap().unwrap();
            let state = &self.materials.entries[voxel.id.index() as usize].state;
            let id = &state.id;
            if let Some(c) = &self.game.crop
                && id == &c.plant
            {
                for product in c.harvest(&self.materials, voxel) {
                    let mut drop = Some(product.clone());
                    let limit = self.rules.catalog.limit(&drop);
                    deposit(&mut drop, &mut bag, limit);
                    if drop.is_some() {
                        return "full";
                    }
                }
                if !self.edit(yaw, pitch, false, 0) {
                    return "rejected";
                }
                self.items.backpack = bag;
                return "ok";
            }
            let natural = !self
                .window
                .journal
                .get(&target.into())
                .is_some_and(|cells| cells.contains_key(&target));
            let Some(rule) = self.rules.catalog.harvest(state, &bag[slot], natural) else {
                return "denied";
            };
            let elapsed = previous
                .filter(|m| {
                    m.target == target
                        && m.slot == slot
                        && m.held == bag[slot]
                        && m.revision == revision
                })
                .map_or(1, |m| m.elapsed + 1);
            if elapsed < rule.ticks {
                self.input.mining = Some(Mining {
                    target,
                    revision,
                    slot,
                    held: bag[slot].clone(),
                    elapsed,
                    ticks: rule.ticks,
                });
                return "working";
            }
            if rule.wear > 0 && !wear(&mut bag[slot], rule.wear) {
                return "denied";
            }
            if let Some(station) = self.rules.fuel_station(id)
                && let Some(mut machine) = self.port_at(target).and_then(|p| p.process.clone())
                && let Some(mut state) = self.items.workshop.life.clone()
            {
                let proc = self.rules.catalog.processor(station.as_str()).unwrap();
                let xp = proc.take_experience(&mut machine, self.experience_roll(target));
                if !state.gain_amount(&self.rules, &mut bag, xp) {
                    return "full";
                }
                growth = Some(state);
            }
            let [min, max] = rule.experience;
            if max > 0
                && let Some(mut state) = growth.clone().or_else(|| self.items.workshop.life.clone())
            {
                let amount = u32::from(min)
                    + u32::from(self.experience_roll(target)()) % (u32::from(max - min) + 1);
                if !state.gain_amount(&self.rules, &mut bag, amount) {
                    return "full";
                }
                growth = Some(state);
            }
            // Breaking without a harvest must not create an empty drop queue
            // or trigger the direct-inventory progression reward.
            let drops = rule.drops(target.0, || {
                let [x, y, z] = target.0;
                let domain = u64::from_be_bytes(*b"lootRoll") ^ y as u64 ^ revision.rotate_left(32);
                (self.generator.draw(domain, x, z) % 100) as u8
            });
            let replacement = if rule.missed_silk && rule.world_drop {
                self.thaw_product(target, true)
            } else {
                None
            };
            if rule.world_drop && (rule.qualified() || replacement.is_some()) {
                if replacement.is_some_and(|v| self.fluid_full(v)) {
                    return "rejected";
                }
                let stacks = drops.collect();
                let result = self.harvest_leaving(yaw, pitch, target, stacks, replacement);
                if result == "ok" {
                    if growth.is_some() {
                        self.items.workshop.life = growth;
                    }
                    self.items.backpack = bag;
                }
                return result;
            }
            for drop in drops {
                let mut stack = Some(drop);
                let limit = self.rules.catalog.limit(&stack);
                deposit(&mut stack, &mut bag, limit);
                if stack.is_some() {
                    return "full";
                }
            }
            if rule.qualified()
                && natural
                && self.rules.reward_threshold().is_some()
                && let Some(mut state) = growth.clone().or_else(|| self.items.workshop.life.clone())
            {
                if !state.gain_amount(&self.rules, &mut bag, 1) {
                    return "full";
                }
                growth = Some(state);
            }
        }
        if !self.edit(yaw, pitch, place, index) {
            return "rejected";
        }
        if growth.is_some() {
            self.items.workshop.life = growth;
        }
        self.items.backpack = bag;
        "ok"
    }
}

#[test]
fn harvest_needs_consecutive_steps_and_full_payment() {
    // Seed 8 targets moss, whose drops still require space in the backpack.
    let mut p = Play::new(8, false);
    assert!(p.bind_world("local:save:one"));
    let mine = |p: &mut Play, slot: &str| {
        let event = p.request_edit(0., -0.48, false, slot).unwrap();
        let outcome = p.commit_edit(&event);
        assert_eq!(p.commit_edit(&event), "stale");
        outcome
    };
    let tick = |p: &mut Play| {
        p.step(0., 0., 0., false, false, false);
    };
    let tool = Play::new(42, true).items.backpack[4].clone().unwrap();
    p.items
        .backpack
        .resize(p.rules.capacity, Some(tool.clone()));
    p.items.backpack.fill(Some(tool));
    let before = p.items.backpack.clone();
    assert_eq!(mine(&mut p, "4"), "working");
    assert_eq!(mine(&mut p, "4"), "stale");
    tick(&mut p);
    assert_eq!(mine(&mut p, "4"), "working");
    let progress = p.input.percent();
    tick(&mut p);
    assert_eq!(mine(&mut p, "5"), "working");
    assert!(p.input.percent() < progress);
    tick(&mut p);
    tick(&mut p);
    assert_eq!(p.input.percent(), 0);
    for _ in 0..60 {
        tick(&mut p);
        let status = mine(&mut p, "4");
        if status != "working" {
            assert_eq!(status, "full");
            break;
        }
    }
    assert_eq!(p.items.backpack, before);
    assert_eq!(p.take_regions(), ["simulation"]);
    for i in 0..2 {
        assert!(p.inventory_action(&serde_json::json!({"drop":["backpack",i]}).to_string()));
    }
    for _ in 0..60 {
        tick(&mut p);
        if mine(&mut p, "4") == "ok" {
            break;
        }
    }
    assert_eq!(p.items.backpack[4].as_ref().unwrap().durability, Some(41));
    assert_eq!(
        p.take_regions()
            .iter()
            .filter(|k| k.starts_with("surface/"))
            .count(),
        1
    );
}

#[test]
fn nether_ores_require_a_pick_and_stay_mined_after_reopening() {
    let open = || Play::new(2027, false);
    let mut p = open();
    assert!(p.bind_world("local:save:mine"));
    assert_eq!(
        p.command(p.epoch(), r#"{"travel":"craftverse:world:nether"}"#),
        "ok"
    );
    p.items.backpack = serde_json::from_str(
        r#"[{"item":"craftverse:item:diamond_pickaxe","count":1,"durability":64},
            {"item":"craftverse:item:spade","count":1,"durability":24}]"#,
    )
    .unwrap();
    for (material, id) in &p.sampler().unwrap().definition().materials {
        let state = &p.materials.entries[p.materials.initial[id]].state;
        let rule = p.rules.catalog.harvest(state, &p.items.backpack[0], true);
        assert_eq!(
            rule.is_some(),
            !matches!(material, Material::Bedrock | Material::Lava),
            "{id:?}"
        );
    }
    let pos = ChunkPos::from(p.actor.body.origin().0);
    let chunk = p.world.chunk(pos).unwrap();
    let targets = ["nether_quartz_ore", "nether_gold_ore", "ancient_debris"].map(|name| {
        let ore = p.voxel(p.materials.initial[format!("craftverse:block:{name}").as_str()]);
        let block = chunk
            .sections()
            .find_map(|(sy, row)| {
                row.cells()
                    .filter(|&(_, v)| v == ore)
                    .find_map(|(local, _)| {
                        let target @ Block([x, y, z]) = Section([pos.0, sy, pos.1]).block(local)?;
                        let cover = p.world.get(Block([x, y + 1, z])).ok()??;
                        let id = &p.materials.entries[cover.id.index() as usize].state.id;
                        matches!(id.name(), "netherrack" | "basalt" | "blackstone")
                            .then_some(target)
                    })
            })
            .unwrap_or_else(|| panic!("missing natural {name} in {pos:?}"));
        (name, block)
    });
    // Prepare headroom only. Leave the natural rock and ore for the player.
    for (_, Block([x, y, z])) in targets {
        let edits = p.window.journal.entry(pos).or_default();
        edits.insert(Block([x, y + 2, z]), None);
        edits.insert(Block([x, y + 3, z]), None);
    }
    p.rebuild();
    // Breaking a support at the edge requires access to the adjacent chunk.
    for (_, target) in targets {
        for neighbor in crate::flow::around(target.0) {
            while p.world.get(Block(neighbor)).is_err() {
                assert!(p.stream());
            }
        }
    }
    let dig = |p: &mut Play, target| {
        assert_eq!(p.pick(0., -1.56).unwrap().block, target);
        for _ in 0..400 {
            p.step(0., 0., 0., false, false, false);
            let event = p.request_edit(0., -1.56, false, "0").unwrap();
            match p.commit_edit(&event).as_str() {
                "working" => continue,
                "ok" => break,
                error => panic!("{target:?}: {error}"),
            }
        }
        assert_eq!(p.world.get(target).unwrap(), None);
    };
    for (name, target @ Block([x, y, z])) in targets {
        p.actor.body = p.game.actor.body(Block([x, y + 2, z])).unwrap();
        dig(&mut p, Block([x, y + 1, z]));
        assert!(p.items.backpack[8].is_none());
        for slot in ["8", "1"] {
            p.step(0., 0., 0., false, false, false);
            let event = p.request_edit(0., -1.56, false, slot).unwrap();
            assert_eq!(p.commit_edit(&event), "working");
        }
        dig(&mut p, target);
        let (item, amount) = match name {
            "nether_quartz_ore" => ("quartz", 1..=1),
            "nether_gold_ore" => ("gold_nugget", 2..=6),
            "ancient_debris" => ("ancient_debris", 1..=1),
            _ => unreachable!(),
        };
        for _ in 0..30 {
            p.step(0., 0., 0., false, false, false);
        }
        let drop = p
            .items
            .backpack
            .iter()
            .flatten()
            .find(|s| s.item.name() == item)
            .unwrap();
        assert!(amount.contains(&drop.count.get()));
    }
    assert_eq!(p.items.backpack[0].as_ref().unwrap().durability, Some(58));
    let mut q = open();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()));
    }
    assert!(q.restore_player(&p.player()));
    assert!(q.restore_items(&p.items()));
    assert_eq!(q.instance(), "craftverse:world:nether");
    assert_eq!(q.items.backpack, p.items.backpack);
    let d = q.sampler().unwrap();
    for (name, target) in targets {
        assert_eq!(d.sample(target).unwrap().mineral.unwrap().name(), name);
        assert_eq!(q.world.get(target).unwrap(), None);
    }
}

#[test]
fn shelter_can_be_built_lit_reopened_and_exited_by_player_inputs() {
    shelter(Play::reward_fixture, "craftverse:item:glowstone", true);
}

#[test]
fn natural_harvests_give_no_implicit_xp_or_bonus_blocks() {
    shelter(|| Play::new(42, false), "craftverse:item:dirt", false);
}

#[cfg(test)]
fn shelter(start: fn() -> Play, roof: &str, rewarded: bool) {
    let mut p = start();
    assert!(p.bind_world("local:save:burrow"));
    let Block([x, y, z]) = p.actor.body.origin().0;
    let tick = |p: &mut Play, jump| {
        p.step(0., 0., 0., jump, false, false);
    };
    let dig = |p: &mut Play, pitch, slot: &str| {
        for _ in 0..900 {
            tick(p, false);
            let event = p.request_edit(0., pitch, false, slot).unwrap();
            match p.commit_edit(&event).as_str() {
                "ok" => return,
                "working" => continue,
                error => panic!("{error}"),
            }
        }
        panic!("not harvested")
    };
    let find = |p: &Play, id: &str| {
        p.items
            .backpack
            .iter()
            .position(|s| s.as_ref().is_some_and(|v| v.item.as_str() == id))
            .unwrap()
            .to_string()
    };
    let place = |p: &mut Play, pitch, id| {
        let event = p.request_edit(0., pitch, true, &find(p, id)).unwrap();
        assert_eq!(p.commit_edit(&event), "ok");
    };
    assert!(p.items.backpack.iter().all(Option::is_none));
    let descend = |p: &mut Play, slot: &str, depth| {
        dig(p, -1.56, slot);
        for _ in 0..30 {
            tick(p, false)
        }
        assert_eq!(p.actor.body.origin().0, Block([x, y - depth, z]));
    };
    // Grass drops one dirt into the world. The bulb comes from the soil below.
    descend(&mut p, "8", 1);
    assert_eq!(table_pack_tests::count(&p, "craftverse:item:dirt"), 1);
    assert_eq!(table_pack_tests::count(&p, "craftverse:item:bulb"), 0);
    descend(&mut p, "8", 2);
    assert!(p.inventory_action(r#"{"recipe":"craftverse:recipe:spade"}"#));
    assert!(p.inventory_action(r#""craft""#));
    let shovel = find(&p, "craftverse:item:spade");
    descend(&mut p, &shovel, 3);
    let state = p.items.workshop.life.as_ref().unwrap();
    assert_eq!(state.xp, if rewarded { 2 } else { 0 });
    assert_eq!(state.claimed, rewarded);
    assert_eq!(
        table_pack_tests::count(&p, "craftverse:item:glowstone"),
        u16::from(rewarded)
    );
    let eat = format!(r#"{{"eat":{}}}"#, find(&p, "craftverse:item:bulb"));
    assert!(!p.inventory_action(&eat));
    let before = p.items();
    let invalid = p.request_edit(0., 0., true, &find(&p, roof)).unwrap();
    assert_eq!(p.commit_edit(&invalid), "rejected");
    assert_eq!(p.items(), before);
    tick(&mut p, false);
    place(&mut p, 1.0, roof);
    assert_eq!(
        p.world
            .get(Block([x, y - 1, z]))
            .unwrap()
            .unwrap()
            .state
            .unwrap()
            .brightness
            .level(),
        if rewarded { 15 } else { 0 }
    );
    for h in [y - 3, y - 2] {
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            assert!(p.world.get(Block([x + dx, h, z + dz])).unwrap().is_some());
        }
    }
    dig(&mut p, 0., &shovel);
    // The shovel can clear this deepslate wall, but cannot harvest it.
    let wall = p.pick(0., -0.98).unwrap().block;
    assert_eq!(p.block_name(wall.0).unwrap().name(), "deepslate");
    dig(&mut p, -0.98, &shovel);
    assert!(p.block_name(wall.0).is_none());
    assert!(p.sim.drops.is_empty());
    let mut q = start();
    for key in p.take_regions() {
        assert!(q.restore_region(&key, &p.region(&key).unwrap()))
    }
    assert!(q.restore_items(&p.items()));
    assert!(q.restore_player(&p.player()));
    assert!(q.bind_world("local:save:burrow"));
    assert_eq!(p.items(), q.items());
    dig(&mut q, 1.4, &shovel);
    assert_eq!(
        q.items.workshop.life.as_ref().unwrap().xp,
        if rewarded { 3 } else { 0 }
    );
    assert_eq!(
        table_pack_tests::count(&q, "craftverse:item:glowstone"),
        u16::from(rewarded)
    );
    for _ in 0..3 {
        tick(&mut q, true);
        for _ in 0..18 {
            tick(&mut q, false)
        }
        place(&mut q, -1.56, "craftverse:item:dirt");
        for _ in 0..36 {
            tick(&mut q, false)
        }
    }
    assert_eq!(q.actor.body.origin().0, Block([x, y, z]));
}

#[test]
fn independently_declared_triggers_never_grant_host_permissions() {
    let mut selection = ecology::tests::selection();
    let game = &mut selection["packages"][0]["game"];
    *game = game
        .as_str()
        .unwrap()
        .replace("\"toggle\"", "\"rotate\"")
        .into();
    assert!(Play::open(42, true, &selection.to_string()).is_none());
    let mut p = flow::tests::other();
    while p.stream() {}
    p.bind_world("local:save:permissions");
    let lever = "shoal:item:latch";
    let pending = p.request_edit(0., -0.48, true, lever).unwrap();
    let denied = Permissions {
        dig: false,
        place: false,
        use_items: false,
        modes: false,
    };
    p.set_permissions(denied);
    assert_eq!(p.commit_edit(&pending), "stale");
    assert!(p.request_edit(0., -0.48, true, lever).is_none());
    p.set_permissions(Permissions::LOCAL);
    let e = p.request_edit(0., -0.48, true, lever).unwrap();
    assert_eq!(p.commit_edit(&e), "ok");
    let use_port = r#"{"verb":"use","yaw":0,"pitch":-0.48,"slot":0}"#;
    assert_eq!(p.command(p.epoch(), use_port), "ok");
    p.set_permissions(denied);
    let before = p.region("simulation");
    assert_eq!(p.command(p.epoch(), use_port), "rejected");
    assert!(!p.inventory_action(r#"{"drop":["backpack",0]}"#));
    assert!(p.request_edit(0., -0.48, false, lever).is_none());
    p.set_permissions(Permissions::LOCAL);
    assert_eq!(
        p.command(
            p.epoch(),
            &use_port.replace("\"slot\":0", "\"slot\":0,\"at\":[1,2,3]")
        ),
        "rejected"
    );
    assert_eq!(
        p.command(p.epoch(), &use_port.replace("\"slot\":0", "\"slot\":9")),
        "rejected"
    );
    assert_eq!(
        p.command(p.epoch(), &use_port.replace("-0.48", "1.5")),
        "rejected"
    );
    assert_eq!(p.region("simulation"), before);
    let e = p.request_edit(0., -0.48, false, lever).unwrap();
    assert_eq!(p.commit_edit(&e), "ok");
    // With the switch gone, the solid ground underneath has no use binding.
    assert_eq!(p.command(p.epoch(), use_port), "pass");
}

#[test]
fn empty_hand_only_digs_in_creative() {
    let mut p = Play::new(42, true);
    assert!(p.bind_world("local:save:empty"));
    assert!(p.request_edit(0., -0.48, true, "").is_none());
    let dig = p.request_edit(0., -0.48, false, "").unwrap();
    assert_eq!(p.commit_edit(&dig), "ok");
    let mut survival = Play::new(42, false);
    assert!(survival.bind_world("local:save:survival"));
    assert!(survival.request_edit(0., -0.48, false, "").is_none());
}

#[cfg(test)]
mod stone_tests;
