//! Authenticated host adapter. Swap only personal state, never duplicate the journal.
use super::*;
use craftverse_engine::physics::Shape;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::mem::swap;

pub(super) struct Member {
    destinations: BTreeMap<StableId, travel::Destination>,
    actor: Actor,
    mode: modes::Mode,
    permissions: Permissions,
    items: items::Items,
    journey: travel::Journey,
    atlas: atlas::Atlas,
    input: interaction::Input,
    participant: Option<String>,
    flying: bool,
    grounded: bool,
    velocity: Velocity,
    pub(super) yaw: f32,
    pitch: f32,
    receipts: Receipts,
    history: std::collections::VecDeque<(u32, StableId, u64)>,
    spent: Option<u32>,
    baseline: Baseline,
    drive: Drive,
    slots: [Option<StableId>; 9],
    selected: u8,
    pub(super) session: String,
}
impl Member {
    fn swap(&mut self, p: &mut Play) {
        macro_rules! fields { ($($f:ident),*)=>{$(swap(&mut self.$f,&mut p.$f);)*}; }
        fields!(
            receipts,
            actor,
            mode,
            permissions,
            items,
            journey,
            atlas,
            input,
            participant,
            flying,
            grounded,
            velocity
        );
        let target = p.journey.active.as_ref().unwrap_or(&p.start_id);
        if *target != p.instance {
            let d = self
                .destinations
                .entry(target.clone())
                .or_insert_with(|| p.destination(target).expect("validated destination"))
                .clone();
            p.switch_view(d);
        }
    }
}
impl Permissions {
    fn remote(build: bool) -> Self {
        Self {
            dig: build,
            place: build,
            use_items: build,
            modes: false,
        }
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Update a live host grant without replacing position or resetting serials.
    pub fn set_member_build(&mut self, key: &str, session: &str, build: bool) -> bool {
        let Some(m) = self
            .party
            .get_mut(key)
            .filter(|m| !session.is_empty() && m.session == session)
        else {
            return false;
        };
        m.history.clear();
        if self.creative && build && !m.permissions.place {
            // The new builder needs a full snapshot including its palette.
            m.baseline.scope.clear();
        }
        m.permissions = Permissions::remote(build);
        self.member(key, |p, _| p.cancel_input());
        true
    }
}

impl Play {
    fn member<T>(&mut self, key: &str, run: impl FnOnce(&mut Play, &mut Member) -> T) -> Option<T> {
        let mut member = self.party.remove(key)?;
        self.parked_actor = (!self.observing()).then(|| (self.instance.clone(), self.actor.body));
        member.swap(self);
        let result = run(self, &mut member);
        self.parked_actor = None;
        member.swap(self);
        self.party.insert(key.to_owned(), member);
        Some(result)
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Called only by the host after proof. Data comes exclusively from its own checkpoint.
    pub fn admit(
        &mut self,
        world: &str,
        key: &str,
        session: &str,
        saved: &str,
        build: bool,
    ) -> bool {
        let actor = format!("player/{:x}", Sha256::digest(format!("{world}/{key}")));
        if !mob::valid_actor(key)
            || self.participant.as_ref() == Some(&actor)
            || self.participant.as_deref() == Some(key)
            || session.is_empty()
            || self.epoch == 0
        {
            return false;
        }
        let rights = Permissions::remote(build);
        if let Some(m) = self.party.get_mut(key) {
            m.baseline = Baseline::default();
            m.history.clear();
            m.drive = Drive::default();
            m.session = session.into();
            m.permissions = rights;
            self.member(key, |p, _| p.cancel_input());
            return true;
        }
        if self.party.len() >= 64 {
            return false;
        }
        let Some(body) = self.game.actor.body(self.start_spawn) else {
            return false;
        };
        let mut journey = travel::Journey::default();
        if !self.game.travel.is_empty() {
            journey.active = Some(self.start_id.clone())
        }
        let mut input = interaction::Input::default();
        input.world = self.input.world.clone();
        self.party.insert(
            key.into(),
            Member {
                destinations: Default::default(),
                actor: Actor {
                    body,
                    eye_height: self.game.actor.eye,
                    reach: self.actor.reach,
                },
                items: self.initial.clone(),
                participant: Some(actor),
                permissions: rights,
                journey,
                atlas: Default::default(),
                input,
                mode: Default::default(),
                flying: false,
                grounded: true,
                velocity: Velocity::default(),
                yaw: 0.,
                pitch: -0.48,
                receipts: Default::default(),
                history: Default::default(),
                spent: None,
                baseline: Baseline::default(),
                drive: Drive::default(),
                slots: Default::default(),
                selected: 0,
                session: session.into(),
            },
        );
        if !saved.is_empty()
            && self
                .member(key, |p, m| {
                    let v = serde_json::from_str::<Value>(saved).ok()?;
                    m.yaw = v["yaw"].as_f64()? as f32;
                    m.pitch = v["pitch"].as_f64()? as f32;
                    m.slots = serde_json::from_value(v["slots"].clone()).ok()?;
                    m.selected = v["selected"].as_u64()?.try_into().ok()?;
                    (usize::from(m.selected) < m.slots.len()
                        && m.slots
                            .iter()
                            .flatten()
                            .all(|slot| p.materials.build.iter().any(|(item, _)| slot == item))
                        && m.yaw.is_finite()
                        && m.pitch.is_finite()
                        && p.restore_player(v["body"].as_str()?)
                        && p.restore_items(
                            &json!({"backpack":v["backpack"],"workshop":v["workshop"]}).to_string(),
                        ))
                    .then_some(())?;
                    // Grants are transient. Never reissue a revision from a
                    // guest's previous connection after a checkpoint reload.
                    p.targets.revision = p.targets.revision.max(p.receipts.panel_revision);
                    Some(())
                })
                .flatten()
                .is_none()
        {
            self.party.remove(key);
            return false;
        }
        true
    }
    pub fn active_session(&self, key: &str) -> Option<String> {
        self.party
            .get(key)
            .map(|p| p.session.clone())
            .filter(|s| !s.is_empty())
    }
    /// Return the committed serial alongside the reliable reply. A stale target
    /// consumes its serial, whereas an expired envelope or a busy tick does not.
    pub fn last_order(&self, key: &str, session: &str) -> Option<u32> {
        self.current(key, session)
            .then(|| self.party[key].receipts.last)
    }
    pub fn depart(&mut self, key: &str, session: &str) {
        if let Some(m) = self.party.get_mut(key)
            && m.session == session
        {
            m.session.clear();
            m.drive = Drive::default();
            m.history.clear();
            m.baseline = Baseline::default();
            self.member(key, |p, _| p.cancel_input());
        }
    }
    pub fn party_records(&mut self) -> String {
        let mut records = BTreeMap::new();
        for key in self.party.keys().cloned().collect::<Vec<_>>() {
            let data = self
                .member(&key, |p, m| {
                    let record = json!({
                     "yaw":m.yaw,"pitch":m.pitch,"selected":m.selected,
                     "slots":m.slots,"body":p.player(),
                     "backpack":p.items.backpack,"workshop":p.items.workshop
                    });
                    record.to_string()
                })
                .unwrap();
            records.insert(key, data);
        }
        serde_json::to_string(&records).unwrap()
    }
}

#[derive(Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Drive {
    seq: u32,
    tick: u32,
    yaw: f32,
    pitch: f32,
    forward: i8,
    right: i8,
    jump: bool,
    #[serde(default)]
    crouch: bool,
    #[serde(default)]
    crawl: bool,
    #[serde(default)]
    sprint: bool,
    mining: Option<bool>,
}
impl Play {
    pub(super) fn player_intersects(&self, area: Aabb) -> bool {
        (!self.observing() && self.actor.body.intersects(area))
            || self
                .parked_actor
                .as_ref()
                .is_some_and(|(id, body)| id == &self.instance && body.intersects(area))
            || self.party.values().any(|m| {
                !m.session.is_empty()
                    && m.mode != modes::Mode::Spectator
                    && m.journey.active.as_ref().unwrap_or(&self.start_id) == &self.instance
                    && m.actor.body.intersects(area)
            })
    }
    pub(super) fn visitors(&self) -> Vec<[f32; 4]> {
        let mut poses = Vec::new();
        for m in self.party.values() {
            if m.session.is_empty()
                || m.journey.active.as_ref().unwrap_or(&self.start_id) != &self.instance
            {
                continue;
            }
            let (base, offset) = m.actor.body.origin();
            let at = |i: usize, d: i32| base.0[i] as f32 + (offset[i] + d) as f32 / UNIT as f32;
            poses.push([
                at(0, self.game.actor.half),
                at(1, m.actor.eye_height),
                at(2, self.game.actor.half),
                m.yaw,
            ])
        }
        poses
    }
    fn current(&self, key: &str, session: &str) -> bool {
        !session.is_empty() && self.party.get(key).is_some_and(|m| m.session == session)
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn drive(&mut self, key: &str, session: &str, data: &str) -> bool {
        if !self.current(key, session) || data.len() > 256 {
            return false;
        }
        let Ok(d) = serde_json::from_str::<Drive>(data) else {
            return false;
        };
        let m = self.party.get_mut(key).unwrap();
        if d.seq <= m.drive.seq
            || d.seq - m.drive.seq > 256
            || d.tick > self.clock
            || self.clock - d.tick > 12
            || d.yaw.abs() > std::f32::consts::TAU
            || d.pitch.abs() > 1.56
            || d.right.unsigned_abs() > 1
            || d.forward.unsigned_abs() > 1
        {
            return false;
        }
        if d.mining == Some(false) {
            m.input.stop_mining();
        }
        let check_aim = m.input.uses_aim() && (m.yaw != d.yaw || m.pitch != d.pitch);
        m.yaw = d.yaw;
        m.pitch = d.pitch;
        m.drive = d;
        if check_aim {
            self.member(key, |p, m| {
                p.follow_panel_aim(m.yaw, m.pitch);
                p.check_mining(m.yaw, m.pitch);
            });
        }
        true
    }
    /// One 20 Hz publication interval. No network event itself can advance the world.
    pub fn party_tick(&mut self, advance: bool) -> bool {
        self.clock = self.clock.saturating_add(1);
        let mut changed = false;
        let mut dimensions = BTreeSet::new();
        if !advance {
            dimensions.insert(self.instance.clone());
        }
        let keys = self
            .party
            .iter()
            .filter(|(_, m)| !m.session.is_empty())
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>();
        for key in keys {
            self.member(&key, |p, m| {
                let sim = dimensions.insert(p.instance.clone());
                p.stream();
                let d = &m.drive;
                let held = d.seq > 0 && p.clock.saturating_sub(d.tick) <= 6;
                // A release cancels immediately in drive(). A subsequent
                // reliable edit can restart before its first held datagram.
                // Older peers without the held bit must renew every tick.
                let mining = if d.mining == Some(true) {
                    held
                } else {
                    m.spent == Some(p.clock - 1)
                };
                if !mining {
                    p.input.stop_mining();
                }
                p.remote = true;
                for _ in 0..3 {
                    if sim {
                        changed |= p.advance_simulation()
                    }
                    let scale = if held { 100. } else { 0. };
                    p.input.continue_mining();
                    changed |= p.step_input(
                        m.yaw,
                        f32::from(d.right) * scale,
                        f32::from(d.forward) * scale,
                        if held {
                            buttons(d.jump, d.crouch, false, d.sprint, d.crawl)
                        } else {
                            0
                        },
                    );
                    p.check_mining(m.yaw, m.pitch);
                }
                p.remote = false;
            });
        }
        // An open room has its own clock even when the host is in a menu
        // and no remote player occupies the host's dimension.
        if advance && !dimensions.contains(&self.instance) {
            for _ in 0..3 {
                changed |= self.advance_simulation();
            }
        }
        changed
    }
    pub fn pose_for(&mut self, key: &str, session: &str, local_yaw: f32) -> Option<String> {
        if !self.current(key, session) {
            return None;
        }
        let local = self.eye();
        let instance = self.instance.clone();
        self.member(key, |p, m| {
            let eye = p.eye();
            if let Some(serial) = p.strike_target(m.yaw, m.pitch) {
                if m.history.len() >= 5 {
                    m.history.pop_front();
                }
                m.history.push_back((p.clock, p.instance.clone(), serial));
            }
            let mut peers = p.visitors();
            if local_yaw.is_finite() && instance == p.instance {
                peers.push([local[0], local[1], local[2], local_yaw])
            }
            peers.retain(|a| (a[0] - eye[0]).abs() < 32. && (a[2] - eye[2]).abs() < 32.);
            let mut packet = json!({
            "last":p.receipts.last,
            "tick":p.clock,
            "ack":m.drive.seq,
            "eye":eye,
            "yaw":m.yaw,
            "pitch":m.pitch,
            "mining":p.input.percent(),
            "scope":p.instance,
            "target":p.target(m.yaw,m.pitch),
            "peers":peers,
            "build":p.permissions.dig
            });
            // The selected hotbar slot lives on the guest. Preserve the ordinary dig ray.
            let slots: Vec<_> = (0..9).filter(|&slot| p.targets_liquid(slot)).collect();
            if let Some(&slot) = slots.first()
                && let Some(hit) = p.pick_for_use(m.yaw, m.pitch, slot)
                && Some(hit.block) != p.pick(m.yaw, m.pitch).map(|h| h.block)
            {
                packet["liquidUse"] = json!({"slots":slots,"target":Play::hit_target(Some(hit))});
            }
            packet.to_string()
        })
    }
}

#[derive(Default)]
struct Baseline {
    scope: String,
    revision: u32,
    tiles: BTreeMap<[i64; 3], u32>,
}
const WIDTH: usize = 19;
const HEIGHT: usize = 13;

const MAX_PATCH: usize = 262_144;
const MAX_RECIPES: usize = 512;
const MAX_RECIPES_BYTES: usize = 208 * 1024;
const MAX_PALETTE_BYTES: usize = 64 * 1024;

// Whole entries only. Tags may expand a single recipe into a large set of
// choices, so a count cap alone cannot bound the reliable stream.
fn bounded_list<T: serde::Serialize>(
    entries: impl IntoIterator<Item = T>,
    limit: usize,
    max_bytes: usize,
) -> Value {
    let mut bytes = 2;
    let mut list = Vec::new();
    for entry in entries.into_iter().take(limit) {
        let value = json!(entry);
        bytes += value.to_string().len() + usize::from(!list.is_empty());
        if bytes > max_bytes {
            break;
        }
        list.push(value);
    }
    Value::Array(list)
}

fn encode_patch(mut packet: Value) -> Option<String> {
    let mut text = packet.to_string();
    if text.len() > MAX_PATCH {
        // Preserve the authoritative inventories, revision and scene first.
        packet.as_object_mut()?.remove("palette");
        if let Some(panel) = packet["panel"].as_object_mut() {
            panel.remove("recipes");
        }
        text = packet.to_string();
    }
    if text.len() > MAX_PATCH {
        packet.as_object_mut()?.remove("models");
        text = packet.to_string();
    }
    (text.len() <= MAX_PATCH).then_some(text)
}

#[derive(Clone, Copy, PartialEq)]
enum Cell {
    Unseen,
    Closed,
    Air,
}
struct Exposure {
    models: Vec<(Block, Voxel)>,
    tiles: BTreeMap<[i64; 3], u32>,
    cells: [Cell; WIDTH * HEIGHT * WIDTH],
    origin: [i64; 3],
}
impl Exposure {
    fn index(&self, [a, b, c]: [i64; 3]) -> Option<usize> {
        let [x, y, z] = self.origin;
        let (dx, dy, dz) = (
            (a - x + 9) as usize,
            (b - y + 7) as usize,
            (c - z + 9) as usize,
        );
        (dx < WIDTH && dy < HEIGHT && dz < WIDTH).then(|| (dx * HEIGHT + dy) * WIDTH + dz)
    }
    fn air(&self, at: [i64; 3]) -> bool {
        self.index(at).is_some_and(|i| self.cells[i] == Cell::Air)
    }
}
impl Play {
    fn visible_models(
        &self,
        view: &mut Exposure,
        aim: Option<Block>,
    ) -> Vec<([i64; 3], Vec<craftverse_engine::physics::Part>)> {
        // Hinges and links can change without a color change. Send a bounded
        // snapshot independent of the color delta, nearest visible models first.
        let eye = view.origin;
        view.models
            .sort_unstable_by_key(|(b, _)| (0..3).map(|i| (b.0[i] - eye[i]).pow(2)).sum::<i64>());
        view.models
            .iter()
            .take(128)
            .map(|&(at, v)| {
                let parts = self.shapes.resolve(at, v, false, |b| {
                    if !view.tiles.contains_key(&b.0) {
                        return None;
                    }
                    let n = self.world.get(b).ok()??;
                    let id = &self.materials.entries[n.id.index() as usize].state.id;
                    (!self.mask.contains(id) || aim == Some(b)).then_some(n)
                });
                (at.0, parts.boxes().to_vec())
            })
            .collect()
    }

    // A solid can face both connected and enclosed air. Keep the actual flood
    // result for entities instead of approximating visibility by adjacent solids.
    fn exposed(&self, aim: Option<Block>) -> Exposure {
        let eye = self.eye();
        let mut view = Exposure {
            models: Vec::new(),
            tiles: BTreeMap::new(),
            cells: [Cell::Unseen; WIDTH * HEIGHT * WIDTH],
            origin: std::array::from_fn(|i| eye[i].floor() as i64),
        };
        let mut queue = vec![view.origin];
        while let Some([a, b, c]) = queue.pop() {
            let Some(i) = view.index([a, b, c]) else {
                continue;
            };
            if view.cells[i] != Cell::Unseen {
                continue;
            }
            view.cells[i] = Cell::Closed;
            let pos = [a, b, c];
            match self.world.get(Block(pos)) {
                Ok(Some(v)) => {
                    let material = &self.materials.entries[v.id.index() as usize];
                    let hidden = self.mask.contains(&material.state.id) && aim != Some(Block(pos));
                    view.tiles
                        .insert(pos, if hidden { 0x777777 } else { material.rgb });
                    if hidden {
                        continue;
                    }
                    let door = self.materials.doors.contains_key(&material.state.id);
                    if door
                        || self.rules.paired(&material.state.id)
                        || self.materials.mounts.contains(&material.state.id)
                        || matches!(
                            material.geometry,
                            Shape::Gate(_) | Shape::OpenGate(_) | Shape::Fence | Shape::Wall
                        )
                    {
                        view.models.push((Block(pos), v));
                    }
                    if !(door && material.state.properties["open"] == "true")
                        && !matches!(self.shapes.shape(v), Shape::Empty | Shape::OpenGate(_))
                    {
                        continue;
                    }
                }
                Ok(None) => {}
                Err(_) => continue,
            }
            view.cells[i] = Cell::Air;
            queue.extend([
                [a - 1, b, c],
                [a + 1, b, c],
                [a, b - 1, c],
                [a, b + 1, c],
                [a, b, c - 1],
                [a, b, c + 1],
            ])
        }
        view
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn patch_for(&mut self, key: &str, id: &str) -> Option<String> {
        if !self.current(key, id) {
            return None;
        }
        self.member(key, |p, m| {
            let old = &mut m.baseline;
            // Validate before reading any guest inventory. A revoked grant may
            // return the cursor to this actor's bag or create a visible drop.
            let mut panel = if p.input.panel.is_some() {
                p.panel_view()
            } else {
                Value::Null
            };
            if panel["revision"].is_u64() {
                p.receipts.panel_revision = p.targets.revision;
                if panel["kind"] == "crafting" && let Some(recipes) = p.panel_recipes() {
                    panel["recipes"] = bounded_list(recipes, MAX_RECIPES, MAX_RECIPES_BYTES);
                }
            }
            let aim = p.pick(m.yaw, m.pitch).map(|hit| hit.block);
            let mut view = p.exposed(aim);
            let models = p.visible_models(&mut view, aim);
            let tiles = std::mem::take(&mut view.tiles);
            let scope = p.instance();
            let full = old.scope != scope || old.revision.is_multiple_of(8);
            let mut edits = Vec::new();
            for (&[x, y, z], &rgb) in &tiles {
                if full || old.tiles.get(&[x, y, z]) != Some(&rgb) {
                    edits.push([x, y, z, i64::from(rgb)]);
                }
            }
            if !full {
                for &[x, y, z] in old.tiles.keys() {
                    if !tiles.contains_key(&[x, y, z]) {
                        edits.push([x, y, z, -1])
                    }
                }
            }
            let base = if full { 0 } else { old.revision };
            old.tiles = tiles;
            old.scope = scope;
            old.revision += 1;
            let block = p.materials.build.first().map(|(id, _)| id);
            let cycle = p.sim.cycles.get(&p.instance);
            let falling: Vec<_> = p.sim.falls.get(&p.instance)
                .into_iter()
                .flat_map(|q| &q.moving)
                .filter(|f| view.air(f.at))
                .map(|f| {
                    let (position, material) = f.visual(p);
                    (position, material & 0xffffff)
                })
                .collect();
            let drops: Vec<_> = p.sim.drops.get(&p.instance)
                .into_iter()
                .flatten()
                .filter(|d| view.air(d.at))
                .map(|d| {
                    let (position, material) = d.visual(p);
                    (position, material & 0xffffff)
                })
                .collect();
            let mobs: Vec<_> = cycle
                .into_iter()
                .flat_map(|c| &c.mobs)
                .filter(|m| view.air(m.at))
                .take(64)
                .map(|m| {
                    let kind = p.kind(&m.kind);
                    let tint = kind.phase(m).map_or(kind.color, |v| v.tint);
                    json!([m.position(), tint, m.hp])
                })
                .collect();
            let devices: Vec<_> = cycle
                .into_iter()
                .flat_map(|c| &c.ports)
                .filter(|v| old.tiles.contains_key(&v.at) && (!p.mask.contains(&v.id) || aim == Some(Block(v.at))))
                .take(64)
                .map(|v| json!([v.at, v.level, v.process.as_ref().map(|m| m.elapsed)]))
                .collect();
            let weather = serde_json::from_str::<Value>(&p.climate_view()).ok();
            let vitals = p.items.workshop.life.as_ref().map(|l| l.view(&p.rules));
            let far = (!full && old.revision % 4 == 2).then(|| p.skyline());
            let mut packet = json!({
            "last":p.receipts.last,
            "panel":panel,
            "far":far,
            "mobs":mobs,
            "drops":drops,
            "falling":falling,
            "devices":devices,
            "weather":weather,
            "vitals":vitals,
            "kiln":p.kiln_progress(),
            "block":block,
            "creative":p.creative,
            "bag":p.items.backpack,
            "travel":p.game.travel,
            "scope":old.scope,
            "tick":p.clock,
            "base":base,
            "revision":old.revision,
            "sum":old.tiles.iter().fold(0u32,|sum,(&[x,y,z],&rgb)| {
                [x as u32,y as u32,z as u32,rgb].into_iter().fold(sum,|n,x|n.wrapping_mul(31).wrapping_add(x))
            }),
            "models":models,
            "edits":edits
            });
            if full && p.creative && p.permit().place {
                packet["palette"] = bounded_list(p.materials.build.iter().map(|(id, _)| id), 4096, MAX_PALETTE_BYTES);
            }
            encode_patch(packet)
        })
        .flatten()
    }
}

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipts {
    last: u32,
    result: String,
    #[serde(default)]
    panel_revision: u32,
    #[serde(default)]
    request: [u8; 32],
}
impl Receipts {
    pub(super) fn empty(&self) -> bool {
        self.last == 0
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Order {
    n: u32,
    tick: u32,
    scope: String,
    action: Operation,
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum Operation {
    Edit {
        place: bool,
        item: String,
        target: Vec<f32>,
    },
    Give {
        to: String,
        slot: usize,
    },
    Strike,
    Game(Value),
    Panel(Value),
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase", deny_unknown_fields)]
enum PanelCommand {
    Open { slot: usize, target: Vec<f32> },
    Table(items::TableRequest),
    Close,
}

impl Play {
    fn apply_order(&mut self, m: &mut Member, tick: u32, action: Operation) -> Option<String> {
        if self.input.panel.is_some() && !matches!(action, Operation::Panel(_)) {
            return None;
        }
        match action {
            Operation::Panel(value) => match serde_json::from_value(value).ok()? {
                PanelCommand::Open { slot, target } => {
                    if self.input.panel.is_some() || slot >= 9 {
                        return None;
                    }
                    if target.len() != 6
                        || Self::hit_target(self.pick_for_use(m.yaw, m.pitch, slot)) != target
                    {
                        return Some("stale".into());
                    }
                    let result = self.use_block(access::Request::Use {
                        yaw: m.yaw,
                        pitch: m.pitch,
                        slot,
                        held: None,
                    });
                    (result == "ok").then(|| result.into())
                }
                PanelCommand::Table(request) => {
                    self.table_action(access::TableAction::Operate(request))
                }
                PanelCommand::Close => {
                    self.close_panel();
                    Some("ok".into())
                }
            },
            Operation::Strike => {
                let (_, _, serial) = m.history.iter().find(|(at, scope, _)| {
                    *at == tick && scope == &self.instance && self.clock - tick <= 4
                })?;
                self.delayed_strike(*serial)?;
                Some("ok".into())
            }
            Operation::Edit {
                place,
                item,
                target,
            } => {
                if target.len() != 6 || self.target(m.yaw, m.pitch) != target {
                    return Some("stale".into());
                }
                let event = self.request_edit(m.yaw, m.pitch, place, &item)?;
                Some(self.commit_edit(&event))
            }
            Operation::Give { to, slot } => {
                use craftverse_engine::inventory::{deposit, take};
                if self.dead() || !self.permit().use_items || to.is_empty() {
                    return None;
                }
                let target = if to == "0" && m.participant.is_some() {
                    m
                } else {
                    self.party.values_mut().find(|v| v.session == to)?
                };
                let a = self.actor.body.origin().0.0;
                let b = target.actor.body.origin().0.0;
                if self.journey.active != target.journey.active
                    || a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 4)
                {
                    return None;
                }
                let mut from = self.items.backpack.get(slot)?.clone();
                let mut stack = Some(take(&mut from, 1)?);
                let limit = self.rules.catalog.limit(&stack);
                let mut bag = target.items.backpack.clone();
                bag.resize(self.rules.capacity, None);
                if !deposit(&mut stack, &mut bag, limit) || stack.is_some() {
                    return None;
                }
                self.items.backpack[slot] = from;
                target.items.backpack = bag;
                Some("ok".into())
            }
            Operation::Game(v) => {
                // Unit inventory actions (e.g. "craft") use strings. Never forward
                // arbitrary strings such as "rest" to the host command interface.
                if v.is_string() {
                    return self.inventory_action(&v.to_string()).then(|| "ok".into());
                }
                if !v.is_object() || v.get("mode").is_some() {
                    return None;
                }
                // Aimed actions must match the pose the authority has accepted.
                // Melee must additionally go through the bounded strike history.
                if v.get("verb").is_some()
                    && (v["verb"] == "strike"
                        || v["yaw"].as_f64()? as f32 != m.yaw
                        || v["pitch"].as_f64()? as f32 != m.pitch)
                {
                    return None;
                }
                // Keep legacy switch use but never open a device or move a
                // panel stack through a targetless general game order.
                let text = v.to_string();
                if serde_json::from_str::<access::TableAction>(&text).is_ok()
                    || (v["verb"] == "use"
                        && self
                            .pick(m.yaw, m.pitch)
                            .and_then(|hit| self.block_name(hit.block.0))
                            .is_some_and(|id| {
                                self.rules.catalog.block_use(id).is_some()
                                    || self.rules.catalog.transform_blocks().any(|v| v == id)
                            }))
                {
                    return None;
                }
                let result = self.command(self.epoch, &text);
                (result == "ok").then_some(result)
            }
        }
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Reliable commands are strictly serialized by the client. Keep the latest receipt and
    /// a durable high-water mark in the very same player revision as its effects.
    pub fn order(&mut self, key: &str, session: &str, text: &str) -> String {
        if !self.current(key, session) || text.len() > 1024 {
            return "denied".into();
        }
        let Ok(order) = serde_json::from_str::<Order>(text) else {
            return "rejected".into();
        };
        self.member(key, |p, m| {
            if order.n == 0 {
                return "stale".into();
            }
            let request: [u8; 32] = Sha256::digest(serde_json::to_vec(&order).unwrap()).into();
            if p.receipts.last == order.n {
                return if p.receipts.request == request {
                    p.receipts.result.clone()
                } else {
                    "stale".into()
                };
            }
            if p.receipts.last.checked_add(1) != Some(order.n)
                || order.tick > p.clock
                || p.clock - order.tick > 12
                || order.scope != p.instance.as_str()
            {
                return "stale".into();
            }
            if m.spent == Some(p.clock) {
                return "busy".into();
            }
            m.spent = Some(p.clock);
            let result = if p.permissions.use_items {
                p.apply_order(m, order.tick, order.action)
                    .unwrap_or_else(|| "rejected".into())
            } else {
                "denied".into()
            };
            if result != "working" {
                p.input.stop_mining();
            }
            p.receipts = Receipts {
                last: order.n,
                request,
                result: result.clone(),
                ..p.receipts
            };
            result
        })
        .unwrap()
    }
}

impl Play {
    pub fn mask_materials(&mut self, ids: &str) -> bool {
        let mut mask = BTreeSet::new();
        for id in ids.split(',') {
            let Some(entry) = self
                .materials
                .entries
                .iter()
                .find(|m| m.state.id.as_str() == id)
            else {
                return false;
            };
            mask.insert(entry.state.id.clone());
        }
        self.mask = mask;
        true
    }
    // Lower priority than the first near baseline. No cave sampler, cell IDs or journal on the wire.
    fn skyline(&self) -> Vec<[i64; 4]> {
        let mut out = Vec::new();
        let [x, _, z] = self.actor.body.origin().0.0;
        if self.instance != self.start_id || self.deep_at(self.actor.body.origin().0).is_some() {
            return out;
        }
        let sampler = self.sampler();
        for i in -8i64..=8 {
            for j in -8i64..=8 {
                if i.abs().max(j.abs()) < 3 {
                    continue;
                }
                let (u, v) = (x + 4 * i, z + 4 * j);
                let col = self.column_data(sampler.as_ref(), u, v);
                let y = i64::from(col[1]);
                let index = if col[1] > col[0] { col[6] } else { col[2] } as usize;
                let mut surface = (col[0] != i32::MIN).then_some((y, index));
                // Visit each intersecting chunk once. Keep only the highest surviving
                // edit per column so tall structures need at most 16 samples per tile.
                let mut tops: [Option<(i64, usize)>; 16] = [None; 16];
                let ChunkPos(a, b) = Block([u - 2, y, v - 2]).into();
                let ChunkPos(c, d) = Block([u + 1, y, v + 1]).into();
                for cx in a..=c {
                    for cz in b..=d {
                        let Some(changes) = self.window.journal.get(&ChunkPos(cx, cz)) else {
                            continue;
                        };
                        let start = Block([u - 2, i64::MIN, i64::MIN]);
                        let end = Block([u + 2, i64::MIN, i64::MIN]);
                        for (&Block([r, h, s]), cell) in changes.range(start..end) {
                            if h < y || !(v - 2..v + 2).contains(&s) {
                                continue;
                            }
                            if let Some(voxel) = cell {
                                let top = &mut tops[((r - u + 2) * 4 + s - v + 2) as usize];
                                if top.is_none_or(|(height, _)| height < h) {
                                    *top = Some((h, voxel.id.index() as usize));
                                }
                            } else if [r, h, s] == [u, y, v] {
                                // Removing a build above the sample restores the surface.
                                // Removing the surface itself must not expose its subsoil.
                                surface = None;
                            }
                        }
                    }
                }
                for (slot, top) in tops.into_iter().enumerate() {
                    let Some((h, index)) = top else { continue };
                    if surface.is_some_and(|(height, _)| height > h) {
                        continue;
                    }
                    // A neighboring column can bury an edit above the center's height.
                    let r = u - 2 + slot as i64 / 4;
                    let s = v - 2 + slot as i64 % 4;
                    if (r, s) == (u, v)
                        || h >= i64::from(self.column_data(sampler.as_ref(), r, s)[1])
                    {
                        surface = Some((h, index));
                    }
                }
                if let Some((y, index)) = surface {
                    let material = &self.materials.entries[index];
                    out.push([
                        u,
                        y,
                        v,
                        if self.mask.contains(&material.state.id) {
                            0x777777
                        } else {
                            i64::from(material.rgb)
                        },
                    ])
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod skyline_tests;

#[test]
fn authorized_surface() {
    let mut p = Play::new(42, true);
    while p.stream() {}
    let hit = p.pick(0., -0.48).unwrap().block;
    let before = p.exposed(None).tiles;
    let voxel = p.world.get(hit).unwrap().unwrap();
    let material = p.materials.entries[voxel.id.index() as usize]
        .state
        .id
        .clone();
    assert!(p.mask_materials(material.as_str()));
    assert_eq!(p.exposed(None).tiles[&hit.0], 0x777777);
    assert_eq!(p.exposed(Some(hit)).tiles[&hit.0], before[&hit.0]);
    assert!(!p.mask_materials("bad:block:absent"));
    assert!(!p.skyline().is_empty());
    let buried = [hit.0[0], hit.0[1] - 10, hit.0[2]];
    assert!(!before.contains_key(&buried));

    let [x, y, z] = p.actor.body.origin().0.0;
    let at = [x + 3, y + 3, z];
    let shell = p.materials.initial[&p.game.layers.top];
    flow::tests::put(&mut p, at, None);
    for neighbor in flow::around(at) {
        flow::tests::put(&mut p, neighbor, Some(shell));
    }
    let view = p.exposed(None);
    let side = [at[0] - 1, at[1], at[2]];
    assert!(view.tiles.contains_key(&side));
    assert!(!view.air(at));
    flow::tests::put(&mut p, side, None);
    assert!(p.exposed(None).air(at));
}

#[test]
fn masked_device_only_visible_while_targeted() {
    let mut p = flow::tests::other();
    while p.stream() {}
    let at = p.pick(0., -0.48).unwrap().block;
    let machine = p.game.circuit.as_ref().unwrap().machine.clone();
    let index = p.materials.initial[&machine];
    flow::tests::put(&mut p, at.0, Some(index));
    p.track_port(at, Some(p.voxel(index)));
    let private = p.region("simulation").unwrap();
    let key = "player/guest";
    assert!(p.admit("probe", key, "1", "", false));
    assert!(p.mask_materials(machine.as_str()));
    let patch =
        |p: &mut Play| serde_json::from_str::<Value>(&p.patch_for(key, "1").unwrap()).unwrap();
    assert_eq!(patch(&mut p)["devices"], json!([[at.0, 0, 0]]));
    let turn = json!({"seq":1,"tick":0,"yaw":2,"pitch":-0.48,"forward":0,"right":0,"jump":false});
    assert!(p.drive(key, "1", &turn.to_string()));
    let hidden = patch(&mut p);
    assert_eq!(hidden["devices"], json!([]));
    let [x, y, z] = at.0;
    assert!(
        hidden["edits"]
            .as_array()
            .unwrap()
            .contains(&json!([x, y, z, 0x777777]))
    );
    assert_eq!(p.region("simulation").unwrap(), private);
}

// Keep simulation windows separate. The existing travel journal remains the sole durable copy.
pub(super) struct Dormant {
    window: window::Window,
    world: World,
    light: craftverse_engine::lighting::Lighting,
    landscape: view::Landscape,
    loaded: BTreeSet<ChunkPos>,
}
impl Play {
    fn switch_view(&mut self, d: travel::Destination) {
        let old = self.instance.clone();
        self.change_instance(d);
        let journal = std::mem::take(&mut self.window.journal);
        let current = Dormant {
            window: std::mem::take(&mut self.window),
            world: std::mem::replace(
                &mut self.world,
                World::new(self.bounds).with_cover_states(&self.materials.covers),
            ),
            light: std::mem::take(&mut self.light),
            landscape: std::mem::take(&mut self.landscape),
            loaded: std::mem::take(&mut self.loaded),
        };
        if let Some(next) = self.dormant.remove(&self.instance) {
            self.window = next.window;
            self.world = next.world;
            self.light = next.light;
            self.landscape = next.landscape;
            self.loaded = next.loaded;
            self.window.journal = journal;
        } else {
            self.window.journal = journal;
            self.stream();
        }
        self.dormant.insert(old, current);
    }
}
#[test]
fn concurrent_travel() {
    let mut p = Play::new(42, true);
    let a = "player/anna";
    let b = "player/ben";
    let home = p.instance();
    for (key, id, dest) in [
        (a, "1", "craftverse:world:nether"),
        (b, "2", "craftverse:world:end"),
    ] {
        assert!(p.admit("test", key, id, "", true));
        let travel = json!({"n":1,"tick":0,"scope":home,"action":{"game":{"travel":dest}}});
        assert_eq!(p.order(key, id, &travel.to_string()), "ok");
        assert_eq!(home, p.instance());
    }
    for _ in 0..3 {
        p.party_tick(false);
    }
    for (key, id, dest) in [
        (a, "1", "craftverse:world:nether"),
        (b, "2", "craftverse:world:end"),
    ] {
        let pose = serde_json::from_str::<Value>(&p.pose_for(key, id, 0.).unwrap()).unwrap();
        assert_eq!(pose["scope"], dest);
        assert_eq!(pose["peers"], json!([]));
        let patch = serde_json::from_str::<Value>(&p.patch_for(key, id).unwrap()).unwrap();
        assert_eq!(patch["scope"], dest);
        p.depart(key, id);
        assert!(p.admit("test", key, id, "", true));
        let new_pose = serde_json::from_str::<Value>(&p.pose_for(key, id, 0.).unwrap()).unwrap();
        assert_eq!(new_pose["eye"], pose["eye"]);
        assert_eq!(new_pose["scope"], dest);
    }
}
#[test]
fn guest_gait_is_authoritative_and_expires() {
    let mut p = Play::new(42, true);
    let key = "player/mover";
    let start = p.eye();
    assert!(p.admit("room", key, "1", "", false));
    let mut drive =
        json!({"seq":1,"tick":0,"yaw":0,"pitch":0,"forward":1,"right":0,"jump":false,"sprint":200});
    assert!(!p.drive(key, "1", &drive.to_string()));
    drive["sprint"] = true.into();
    assert!(p.drive(key, "1", &drive.to_string()));
    p.party_tick(false);
    let guest = p.member(key, |p, _| p.eye()).unwrap();
    assert_eq!((guest[0] - start[0]) * UNIT as f32, 330.);
    drive["seq"] = 2.into();
    drive["crouch"] = true.into();
    drive["forward"] = 0.into();
    assert!(p.drive(key, "1", &drive.to_string()));
    p.party_tick(false);
    let crouched = p.member(key, |p, _| p.eye()).unwrap();
    assert!(crouched[1] < start[1]);
    drive["seq"] = 3.into();
    drive["crawl"] = 1.into();
    assert!(!p.drive(key, "1", &drive.to_string()));
    drive["crawl"] = true.into();
    assert!(p.drive(key, "1", &drive.to_string()));
    p.party_tick(false);
    assert!(p.member(key, |p, _| p.eye()).unwrap()[1] < crouched[1]);
    assert_eq!(p.eye(), start);
    p.clock = 7;
    p.party_tick(false);
    assert_eq!(p.member(key, |p, _| p.eye()).unwrap()[1], start[1]);
}

#[test]
fn input_window_rejects_future_and_recovers() {
    let mut p = Play::new(42, true);
    let key = "player/mover";
    assert!(p.admit("room", key, "1", "", false));
    let drive = |seq: u32, tick: u32| {
        json!({"seq":seq,"tick":tick,"yaw":0,"pitch":0,"forward":1,"right":0,"jump":false})
            .to_string()
    };
    assert!(!p.drive(key, "1", &drive(2, 1)));
    assert!(!p.drive(key, "1", &drive(u32::MAX, 0)));
    assert!(p.drive(key, "1", &drive(2, 0)));
    assert!(!p.drive(key, "1", &drive(1, 0)));
    let before = p.pose_for(key, "1", 0.).unwrap();
    for i in 3..100 {
        assert!(p.drive(key, "1", &drive(i, 0)));
    }
    let eye = |s: &str| serde_json::from_str::<Value>(s).unwrap()["eye"].clone();
    assert_eq!(eye(&before), eye(&p.pose_for(key, "1", 0.).unwrap()));
    p.clock = 14;
    assert!(!p.drive(key, "1", &drive(100, 0)));
    assert!(p.drive(key, "1", &drive(101, 14)));
}

#[test]
fn member_slots_restore_only_placeable_items() {
    let mut p = Play::new(42, true);
    let key = "player/builder";
    assert!(p.admit("room", key, "1", "", true));
    let records: Value = serde_json::from_str(&p.party_records()).unwrap();
    let mut saved: Value = serde_json::from_str(records[key].as_str().unwrap()).unwrap();
    let mut q = Play::new(42, true);
    for id in [
        "craftverse:block:stone",
        "craftverse:stone",
        "craftverse:item:missing",
    ] {
        saved["slots"][0] = json!(id);
        assert!(!q.admit("room", key, "2", &saved.to_string(), true));
    }
    saved["slots"][0] = json!("craftverse:item:stone");
    assert!(q.admit("room", key, "2", &saved.to_string(), true));
    assert_eq!(
        q.party[key].slots[0].as_ref().unwrap().as_str(),
        "craftverse:item:stone"
    );
}

#[test]
fn member_rights_change_live_without_resetting_progress() {
    let mut play = Play::new(42, true);
    assert!(play.bind_world("local:save:testing"));
    let key = "player/tester";
    assert!(play.admit("world", key, "1", "", false));
    let edit = |p: &Play, n| {
        json!({"n":n,"tick":p.clock,"scope":p.instance(),"action":{"edit":{
            "target":p.target(0.,-0.48),"place":false,"item":""
        }}})
        .to_string()
    };
    assert_eq!(play.order(key, "1", &edit(&play, 1)), "denied");
    play.party_tick(true);
    let patch = play.patch_for(key, "1").unwrap();
    let before = serde_json::from_str::<Value>(&patch).unwrap();
    assert!(before.get("palette").is_none());
    assert!(!play.set_member_build(key, "2", true));
    assert!(play.set_member_build(key, "1", true));
    assert_eq!(play.order(key, "1", &edit(&play, 2)), "ok");
    let patch = play.patch_for(key, "1").unwrap();
    let full = serde_json::from_str::<Value>(&patch).unwrap();
    assert_eq!(full["base"], 0);
    assert!(full["revision"].as_u64() > before["revision"].as_u64());
    assert_eq!(full["palette"][0], full["block"]);
    let delta = serde_json::from_str::<Value>(&play.patch_for(key, "1").unwrap()).unwrap();
    assert_eq!(delta["base"], full["revision"]);
    assert!(delta.get("palette").is_none());
    play.party_tick(true);
    assert!(play.set_member_build(key, "1", false));
    assert_eq!(play.order(key, "1", &edit(&play, 3)), "denied");
    assert!(play.admit("world", key, "2", "", false));
    assert!(!play.set_member_build(key, "1", true));
    assert_eq!(play.order(key, "1", &edit(&play, 4)), "denied");
    play.depart(key, "2");
    assert!(!play.set_member_build(key, "", true));
}

#[test]
fn room_clock_runs_once_with_or_without_visitors() {
    let mut p = Play::new(42, true);
    let at = |p: &Play| p.atmosphere()[2];
    let before = at(&p);
    assert!(p.party_tick(true));
    let interval = at(&p) - before;
    assert!(interval > 0.);
    assert!(p.admit("room", "player/visitor", "1", "", false));
    p.party_tick(true);
    assert!((at(&p) - before - 2. * interval).abs() < 1e-6);
    p.depart("player/visitor", "1");
    p.party_tick(true);
    assert!((at(&p) - before - 3. * interval).abs() < 1e-6);
    let now = at(&p);
    p.party_tick(false);
    assert_eq!(at(&p), now);
}

#[test]
fn remote_game_orders_cannot_drive_a_local_workbench() {
    let mut p = Play::new(42, true);
    assert!(p.bind_world("local:save:panels"));
    let place = p
        .request_edit(0., -0.48, true, "craftverse:item:crafting_table")
        .unwrap();
    assert_eq!(p.commit_edit(&place), "ok");
    let key = "player/visitor";
    assert!(p.admit("room", key, "1", "", true));
    let order = |p: &mut Play, n: u32, action: Value| {
        let text = json!({"n":n,"tick":p.clock,"scope":p.instance(),"action":action});
        p.order(key, "1", &text.to_string())
    };
    assert_eq!(
        order(
            &mut p,
            1,
            json!({"game":{"verb":"use","slot":0,"yaw":0,"pitch":-0.48}})
        ),
        "rejected"
    );
    assert!(p.party[key].input.panel.is_none());
    p.party_tick(true);
    let open = json!({"panel":{"open":{"slot":0,"target":p.target(0.,-0.48)}}});
    assert_eq!(order(&mut p, 2, open), "ok");
    let patch = serde_json::from_str::<Value>(&p.patch_for(key, "1").unwrap()).unwrap();
    assert_eq!(patch["panel"]["kind"], "crafting");
    assert!(patch["panel"]["revision"].is_null());
    assert!(patch["panel"].get("recipes").is_none());
    p.party_tick(true);
    // An authorized read-only grant cannot be upgraded through game orders.
    let preview = r#"{"table_preview":"craftverse:recipe:spruce_planks"}"#;
    let snapshot = p
        .member(key, |actor, _| {
            assert!(actor.command(actor.epoch(), preview).starts_with('{'));
            actor.items()
        })
        .unwrap();
    let action = json!({"game":{"table_craft":"craftverse:recipe:spruce_planks"}});
    assert_eq!(order(&mut p, 3, action), "rejected");
    assert_eq!(p.member(key, |actor, _| actor.items()).unwrap(), snapshot);
}

#[cfg(test)]
mod table_tests;

#[cfg(test)]
mod mining_tests;
