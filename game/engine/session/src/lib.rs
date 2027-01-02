//! Local session host. Collision and rendering read the same voxel snapshot.
use craftverse_engine::{
    coords::{Block, SIDE, Section},
    physics::{Aabb, Action, Actor, Hit, Shapes, Space, UNIT, Velocity},
    registry::{BlockState, Facing, Registry, StableId},
    terrain::{Generator, Material},
    world::{ChunkPos, SectionData, Voxel, World},
};
use std::collections::{BTreeMap, BTreeSet};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

mod access;
#[cfg(test)]
mod access_pack_tests;
#[cfg(test)]
mod ascent;
mod atlas;
mod checkpoint;
mod climate;
mod config;
mod cracking;
mod crop;
mod door;
mod drops;
mod dynamics;
mod ecology;
mod falling;
mod fire;
mod flow;
#[cfg(test)]
mod furnace_tests;
mod interaction;
mod modes;
mod multiplayer;
mod party;
mod reactions;
pub use interaction::Permissions;
mod items;
mod landmarks;
#[cfg(test)]
mod legacy;
mod life;
mod materials;
pub use materials::TileBinding;
mod mob;
mod mount;
mod paired;
mod respawn;
mod signal;
#[cfg(test)]
mod storage_tests;
#[cfg(test)]
mod table_pack_tests;
mod transport;
mod travel;
mod v12;
pub mod view;
mod window;
#[cfg(test)]
mod wood_pack_tests;
#[cfg(test)]
mod wood_tests;
use config::Game;
use craftverse_engine::{
    packs::{Active, Lock},
    terrain::dimensions::{Algorithm, Catalog},
};
static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub struct Play {
    mode: modes::Mode,
    permissions: Permissions,
    port_script: Option<craftverse_engine::mod_host::PortScript>,
    participant: Option<String>,
    seed: u64,
    start_id: StableId,
    start_spawn: Block,
    start_generator: Generator,
    sim: climate::Simulation,
    journey: travel::Journey,
    away: BTreeMap<StableId, window::Journal>,
    atlas: atlas::Atlas,
    game: Game,
    input: interaction::Input,
    targets: access::Targets,
    lock: Lock,
    registry: Registry,
    catalog: Catalog,
    instance: StableId,
    algorithm: Algorithm,
    epoch: u32,
    rules: items::Rules,
    items: items::Items,
    receipts: party::Receipts,
    remote: bool,
    mask: BTreeSet<StableId>,
    dormant: BTreeMap<StableId, party::Dormant>,
    clock: u32,
    initial: items::Items,
    party: BTreeMap<String, party::Member>,
    // Keep the local body visible to collision checks while running a guest action.
    parked_actor: Option<(StableId, Aabb)>,
    light: craftverse_engine::lighting::Lighting,
    landscape: view::Landscape,
    distance: i64,
    horizon_budget: usize,
    home: ChunkPos,
    spawn_point: Block,
    window: window::Window,
    bounds: craftverse_engine::WorldBounds,
    world: World,
    generator: Generator,
    painted: bool,
    has_structures: bool,

    loaded: BTreeSet<ChunkPos>,
    dirty: BTreeSet<(StableId, ChunkPos)>,
    materials: materials::Materials,
    shapes: Shapes,
    actor: Actor,
    creative: bool,
    flying: bool,
    grounded: bool,
    velocity: Velocity,
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn open(seed: u64, creative: bool, selection: &str) -> Option<Self> {
        let (active, game) = serde_json::from_str::<config::Selection>(selection)
            .ok()?
            .load()?;
        Self::start(seed, creative, active, game)
    }
    pub fn bind_actor(&mut self, id: &str) -> bool {
        if self.epoch == 0 || self.participant.is_some() || !mob::valid_actor(id) {
            return false;
        }
        self.participant = Some(id.into());
        true
    }
    pub fn epoch(&self) -> u32 {
        self.epoch
    }
    pub fn package_lock(&self) -> String {
        serde_json::to_string(&self.lock).unwrap()
    }
    pub fn instance(&self) -> String {
        self.instance.as_str().into()
    }
    pub fn command(&mut self, epoch: u32, action: &str) -> String {
        if epoch == 0 || epoch != self.epoch {
            return "stale".into();
        }
        if action == r#""model_parts""# {
            return self.previews();
        }
        if action == r#""policies""# {
            return self.choices();
        }
        if action == r#""alternate_mode_checkpoint""# {
            return self
                .alternate_mode_checkpoint()
                .unwrap_or_else(|| "rejected".into());
        }
        if let Ok(request) = serde_json::from_str::<modes::Choose>(action) {
            return if self.choose_mode(request) {
                "ok"
            } else {
                "rejected"
            }
            .into();
        }
        if action == r#""block_panel""# {
            return self.block_panel();
        }
        if self.observing()
            && !matches!(
                action,
                r#""atlas""# | r#""cancel""# | r#""climate""# | r#""ports""# | r#""fauna""#
            )
        {
            return "rejected".into();
        }
        if let Ok(request) = serde_json::from_str::<travel::Request>(action) {
            return if self.travel(request.travel, request.entry).is_some() {
                "ok"
            } else {
                "rejected"
            }
            .into();
        }
        if action == r#""recipe_book""# && self.permit().use_items && !self.dead() {
            return self.recipe_book();
        }
        if let Ok(request) = serde_json::from_str::<access::TableAction>(action) {
            return self
                .table_action(request)
                .unwrap_or_else(|| "rejected".into());
        }
        if action == r#""climate""# {
            return self.climate_view();
        }
        if action == r#""rest""# {
            return if self.rest_until_dawn() {
                "ok"
            } else {
                "rejected"
            }
            .into();
        }
        if action == r#""ports""# {
            return if self.game.circuit.is_some() {
                "yes"
            } else {
                "no"
            }
            .into();
        }
        if action == r#""fauna""# {
            return if self.game.fauna.is_some() {
                "yes"
            } else {
                "no"
            }
            .into();
        }
        if action == r#""atlas""# {
            return self.map_view();
        }
        if action == r#""pin""# {
            return if self.pin() { "ok" } else { "rejected" }.into();
        }
        if action == r#""cancel""# {
            self.cancel_input();
            return "ok".into();
        }
        if action == r#""respawn""# {
            return if self.respawn().is_some() {
                "ok"
            } else {
                "rejected"
            }
            .into();
        }
        if let Ok(request) = serde_json::from_str::<access::Request>(action) {
            return self.use_block(request).into();
        }
        if let Ok(aim) = serde_json::from_str::<mob::Aim>(action) {
            if self.permit().use_items && !self.dead() && self.perform(aim).is_some() {
                self.cancel_input();
                self.sim.dirty = true;
                return "ok".into();
            }
            return "rejected".into();
        }
        if self.inventory_action(action) {
            "ok"
        } else {
            "rejected"
        }
        .into()
    }
}
#[cfg(test)]
impl Play {
    fn vault_fixture(creative: bool) -> (Play, Block) {
        use serde_json::{Value, json};
        let pack = craftverse_content::official_package("vault-fixture");
        let mut files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
        let path = "data/worldgen.json";
        let mut recipe: Value = serde_json::from_str(files[path]).unwrap();
        for biome in recipe["biomes"].as_array_mut().unwrap() {
            assert!(biome["paint"]["structure"].is_null());
            if biome["habitat"] == "Land" {
                biome["paint"]["structure"] = json!("craftverse:structure:vault");
            }
        }
        let worldgen = recipe.to_string();
        files.insert(path, &worldgen);
        let selection = json!({"root":"craftverse", "roots":{"craftverse":"*"}, "packages":[{
            "manifest": pack.manifest, "digest": pack.digest, "files": files,
            "game": include_str!("../../../content/game.json")
        }]});
        let play = Play::open(42, creative, &selection.to_string()).unwrap();
        let (x, z) = (-18544, -5480);
        let y = play.generator.column(x, z).height;
        (play, Block([x, y, z]))
    }

    fn new(seed: u64, creative: bool) -> Self {
        let mut active = Active::default();
        active
            .activate(
                &[craftverse_content::official_package("fixture")],
                &BTreeMap::from([("craftverse".into(), "*".into())]),
            )
            .unwrap();
        Self::start(
            seed,
            creative,
            active,
            serde_json::from_str(include_str!("../../../content/game.json")).unwrap(),
        )
        .unwrap()
    }
}
impl Play {
    fn start(seed: u64, creative: bool, active: Active, game: Game) -> Option<Self> {
        if !game.validate(creative) || game.climate.as_ref().is_some_and(|c| !c.valid()) {
            return None;
        }
        let (lock, registry, catalog, book) = active.into_parts();
        if !game.valid_groves(&catalog) {
            return None;
        }
        let template = catalog.template(game.template.as_str())?;
        let instance = template.start.clone();
        let (rules, items) = items::Rules::open(book, game.start.as_str(), creative)?;
        let spec = template.instances.iter().find(|i| i.id == instance)?;
        let dimension = catalog.dimension(spec.dimension.as_str())?;
        let algorithm = dimension.algorithm;
        if algorithm == Algorithm::Empty {
            return None;
        }
        let [min, end] = dimension.bounds;
        let bounds = craftverse_engine::WorldBounds::new(min, end)?;
        let painted = catalog.biomes().any(|b| b.paint.is_some());
        let has_structures = dimension.biomes.iter().any(|id| {
            catalog
                .biome(id.as_str())
                .and_then(|b| b.paint.as_ref())
                .is_some_and(|p| p.structure.is_some())
        });

        let generator = dimension.configure(Generator::new(seed ^ spec.salt))?;
        let feet = if game.spawn == "template" {
            Block(template.spawn?)
        } else {
            Self::natural_entry(&catalog, spec, generator, algorithm)?
        };
        if !(dimension.bounds[0]..dimension.bounds[1]).contains(&feet.0[1])
            || feet.0.iter().any(|n| n.unsigned_abs() >= 1 << 29)
        {
            return None;
        }
        // These simulations can move or consume a cell without a player
        // transaction. They do not carry the inventory of a world device.
        if (game.fluid.is_some() && rules.world_device(&game.layers.liquid))
            || game
                .fire
                .as_ref()
                .is_some_and(|f| f.fuel.iter().any(|id| rules.world_device(id)))
        {
            return None;
        }
        // A block exchange must not bypass a device, crop or circuit transaction.
        let reserved = |id: &StableId| {
            rules.catalog.block_use(id).is_some()
                || game
                    .circuit
                    .as_ref()
                    .is_some_and(|c| c.ids().any(|v| v == id) || c.has_trigger(id))
                || game.crop.as_ref().is_some_and(|c| &c.plant == id)
        };
        let protected = |id: &StableId| {
            reserved(id) || rules.world_device(id) || game.gate.as_ref() == Some(id)
        };
        if game.climate.is_none() && rules.catalog.reactions().any(|r| r.cracking.is_some()) {
            return None;
        }
        let liquid = &game.layers.liquid;
        let renewable = game.fluid.as_ref().is_some_and(|f| f.renewable);
        if rules.catalog.has_absorbents() || renewable || rules.catalog.reactions().any(|r| r.thaw)
        {
            let source = registry.block(liquid.as_str())?.definition.as_ref()?;
            if renewable
                && (source.model != craftverse_engine::registry::Model::Cube
                    || source.states().len() != 1)
            {
                return None;
            }
            if protected(liquid)
                || source.collision != craftverse_engine::physics::Shape::Empty
                || source.fall_delay.is_some()
            {
                return None;
            }
        }
        if let Some(contact) = game.fluid.as_ref().and_then(|f| f.contact.as_ref())
            && (!contact.valid_blocks(&registry, liquid)
                || contact.ids().any(protected)
                || contact.ids().any(|id| {
                    rules
                        .catalog
                        .reaction(id)
                        .is_some_and(|r| r.freeze.is_some())
                }))
        {
            return None;
        }
        if rules
            .catalog
            .transform_blocks()
            .any(|id| protected(id) || id == liquid)
        {
            return None;
        }
        if rules
            .catalog
            .exchange_blocks()
            .any(|(source, result, collect)| {
                protected(source)
                    || match result {
                        None => !collect && source != liquid,
                        Some(id) => source == liquid || id == liquid || protected(id),
                    }
            })
        {
            return None;
        }
        if rules
            .catalog
            .reactions()
            .flat_map(|r| r.blocks())
            .any(|id| protected(id) || id == liquid)
        {
            return None;
        }
        let mut shapes = Shapes::default();
        let materials = materials::Materials::load(&game, &registry, &rules, &mut shapes)?;
        if let Some(c) = &game.circuit
            && (game.climate.is_none()
                || !c.bind(&materials, &mut shapes)
                || !access::compatible(c, &rules))
        {
            return None;
        }
        if !mob::register(&game, &rules) {
            return None;
        }
        if let Some(c) = &game.crop
            && (game.climate.is_none() || !c.valid(&materials, &rules))
        {
            return None;
        }
        let mut journey = travel::Journey::default();
        if !game.travel.is_empty() {
            if !game.travel.contains(&instance)
                || game.travel.iter().collect::<BTreeSet<_>>().len() != game.travel.len()
            {
                return None;
            }
            for id in &game.travel {
                if *id == instance {
                    continue;
                }
                let s = template.instances.iter().find(|s| s.id == *id)?;
                if catalog.dimension(s.dimension.as_str())?.algorithm == Algorithm::Empty {
                    return None;
                }
            }
            journey.active = Some(instance.clone());
        }
        let mut host = Self {
            port_script: None,
            mode: modes::Mode::Base,
            permissions: Permissions::LOCAL,
            participant: None,
            seed,
            start_id: instance.clone(),
            start_generator: generator,
            start_spawn: feet,
            sim: Default::default(),
            journey,
            away: Default::default(),
            painted,
            has_structures,
            atlas: Default::default(),
            input: Default::default(),
            targets: Default::default(),
            lock,
            registry,
            catalog,
            instance,
            algorithm,
            epoch: NEXT
                .try_update(
                    std::sync::atomic::Ordering::Relaxed,
                    std::sync::atomic::Ordering::Relaxed,
                    |v| v.checked_add(1),
                )
                .ok()?,
            rules,
            receipts: Default::default(),
            remote: false,
            mask: Default::default(),
            dormant: Default::default(),
            clock: 0,
            initial: items.clone(),
            party: BTreeMap::new(),
            parked_actor: None,
            items,
            home: feet.into(),
            spawn_point: feet,
            light: Default::default(),
            landscape: Default::default(),
            distance: 0,
            horizon_budget: 32768 * 1024,
            window: Default::default(),
            generator,
            bounds,
            world: World::new(bounds).with_cover_states(&materials.covers),
            loaded: Default::default(),
            dirty: Default::default(),
            materials,
            shapes,
            actor: Actor {
                body: game.actor.body(feet)?,
                eye_height: game.actor.eye,
                reach: game.actor.reach,
            },
            game,
            creative,
            flying: false,
            grounded: true,
            velocity: Velocity::default(),
        };
        host.stream();
        host.explore();
        host.space()
            .overlaps(host.actor.body)
            .ok()?
            .is_empty()
            .then_some(host)
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn directory(&self) -> String {
        serde_json::to_string(
            &self
                .materials
                .build
                .iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>(),
        )
        .unwrap()
    }
    pub fn colors(&self) -> Vec<u32> {
        self.materials
            .build
            .iter()
            .map(|(_, i)| self.materials.entries[*i].rgb)
            .collect()
    }
    pub fn eye(&self) -> Vec<f32> {
        let (base, offset) = self.actor.body.origin();
        [
            self.game.actor.half,
            self.actor.eye_height,
            self.game.actor.half,
        ]
        .into_iter()
        .enumerate()
        .map(|(i, d)| base.0[i] as f32 + (offset[i] + d) as f32 / UNIT as f32)
        .collect()
    }
    pub fn target(&self, yaw: f32, pitch: f32) -> Vec<f32> {
        Self::hit_target(self.pick(yaw, pitch))
    }

    fn hit_target(hit: Option<Hit>) -> Vec<f32> {
        hit.map_or_else(Vec::new, |h| {
            h.block
                .0
                .into_iter()
                .chain(h.normal)
                .map(|n| n as f32)
                .collect()
        })
    }

    fn edit(&mut self, yaw: f32, pitch: f32, place: bool, index: usize) -> bool {
        if self.epoch == 0
            || !yaw.is_finite()
            || !pitch.is_finite()
            || (place && index >= self.materials.build.len())
        {
            return false;
        }
        let Some(hit) = self.pick(yaw, pitch) else {
            return false;
        };
        if !place {
            return self.harvest_into_world(yaw, pitch, hit.block, vec![]) == "ok";
        }
        let facing = match hit.normal {
            [1, 0, 0] => Facing::East,
            [-1, 0, 0] => Facing::West,
            [0, 1, 0] => Facing::Up,
            [0, -1, 0] => Facing::Down,
            [0, 0, 1] => Facing::South,
            _ => Facing::North,
        };
        let (next, v) = self.oriented(index, hit, yaw, pitch, facing);
        let Some(v) = self.mount_on(hit, facing, v) else {
            return false;
        };
        if self.fluid_full(v) {
            return false;
        }
        if !self.can_sow(next, v) {
            return false;
        }
        self.commit_block(yaw, pitch, Action::Place(next, v), vec![])
    }

    fn covered_surface(&self, surface: Voxel) -> Option<Voxel> {
        let id = &self.materials.entries[surface.id.index() as usize].state.id;
        let result = self.rules.catalog.covered_result(id)?;
        Some(self.voxel(self.materials.initial[result]))
    }

    fn placement_support(&self, at: Block, v: &mut Voxel) -> Option<(Block, Voxel, Voxel)> {
        use craftverse_engine::physics::Shape;
        let [below, _, _, _, _, above] = flow::around(at.0);
        // A short surface can itself be placed under an existing ceiling.
        if let Some(result) = self.covered_surface(*v)
            && let Ok(Some(top)) = self.world.get(Block(above))
            && self.shapes.shape(top) == Shape::Full
        {
            *v = result;
        }
        if self.shapes.shape(*v) != Shape::Full {
            return None;
        }
        let base = Block(below);
        let old = self.world.get(base).ok()??;
        Some((base, old, self.covered_surface(old)?))
    }

    fn commit_block(
        &mut self,
        yaw: f32,
        pitch: f32,
        mut action: Action,
        mut links: Vec<(Block, Option<Voxel>)>,
    ) -> bool {
        let Some(rewrite) = self.storage_rewrite(&mut action, yaw, pitch) else {
            return false;
        };
        let support = match &mut action {
            Action::Place(at, v) => self.placement_support(*at, v),
            Action::Dig(_) | Action::DigLeaving(..) => None,
        };
        if let Some((base, _, _)) = support
            && self.occupied_by_actor(Aabb::new(base, [0; 3], [UNIT; 3]).unwrap())
        {
            return false;
        }
        let placed = match &action {
            Action::Place(at, _) | Action::DigLeaving(at, _) => Some(*at),
            _ => None,
        };
        let Some(link) = self.companion(&action) else {
            return false;
        };
        links.extend(link);
        let Ok(commit) = self.actor.interact_revising(
            &mut self.world,
            &self.shapes,
            direction(yaw, pitch),
            action,
            &links,
            rewrite.into_iter().chain(support),
        ) else {
            return false;
        };
        for (&at, change) in &commit.changes {
            // State-only neighbour edits keep their original device and cargo.
            if rewrite.is_some_and(|(b, _, _)| b == at) && self.port_at(at).is_some() {
                continue;
            }
            self.track_port(at, change.after);
            self.track_water(at, change.after);
            if placed != Some(at) {
                self.ignite(at.0);
            }
            self.plant(at, change.after);
        }
        self.record_commit(commit);
        if let Some(at) = placed {
            self.absorb_on_placement(at);
            self.fluid_contact(at);
            self.ignite(at.0);
        }
        true
    }
    pub fn walking_surface(&self) -> bool {
        self.grounded && !self.flying()
    }
    pub fn flying(&self) -> bool {
        self.flying
    }
}
impl Play {
    fn record_commit(&mut self, commit: craftverse_engine::world::Commit) {
        if let Some(cycle) = self.sim.cycles.get_mut(&self.instance) {
            cycle
                .pressure
                .retain(|(pos, _)| !commit.changes.contains_key(&Block(*pos)));
        }
        self.schedule_falls(&commit);
        self.targets.changed(&self.instance, &commit);
        self.record_state_update(commit);
    }

    // Internal state transitions preserve the identity of the live device.
    fn record_state_update(&mut self, commit: craftverse_engine::world::Commit) {
        self.landscape.edited(&commit);
        self.light.apply(&self.world, &commit).unwrap();
        for &block in commit.changes.keys() {
            let s = block.split().0;
            if self
                .world
                .chunk(block.into())
                .unwrap()
                .sections()
                .any(|(y, _)| y == s.0[1])
            {
                self.light.activate(&self.world, s).unwrap();
            } else {
                self.light.deactivate(s);
            }
        }
        for (&block, change) in &commit.changes {
            self.dirty.insert((self.instance.clone(), block.into()));
            self.window
                .journal
                .entry(block.into())
                .or_default()
                .insert(block, change.after);
        }
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// 60 Hz, in 1/1024 block units per step.
    pub fn step(
        &mut self,
        yaw: f32,
        right: f32,
        forward: f32,
        rise: bool,
        descend: bool,
        toggle: bool,
    ) -> bool {
        self.step_input(
            yaw,
            right,
            forward,
            buttons(rise, descend, toggle, false, false),
        )
    }

    /// Held jump/ascend, crouch/descend, flight toggle edge, sprint and crawl, respectively.
    pub fn step_input(&mut self, yaw: f32, right: f32, forward: f32, input: u8) -> bool {
        let descend = input & LOWER != 0;
        let toggle = input & FLIGHT != 0;
        if input & !(RISE | LOWER | FLIGHT | SPRINT | CRAWL) != 0
            || self.dead()
            || self.epoch == 0
            || ![yaw, right, forward].into_iter().all(f32::is_finite)
        {
            return false;
        }
        let observing = self.observing();
        if !observing {
            self.journey.tick(&self.instance);
        }
        self.input.advance();
        self.input.secondary = descend;
        let simulated = !self.remote && !observing && self.advance_simulation();
        let previous = (self.actor.body, self.velocity, self.grounded, self.flying);
        if observing {
            self.flying = true;
        } else if toggle
            && self.creative
            && (self.flying || self.posture(Posture::Stand) != Posture::Crawl)
        {
            self.flying = !self.flying;
            self.velocity = Velocity::default();
        }
        let medium = self.at_height(0);
        let wet = medium.liquid.is_some();
        let posture = self.posture(if self.flying || wet {
            Posture::Stand
        } else if input & CRAWL != 0 {
            Posture::Crawl
        } else if descend {
            Posture::Crouch
        } else {
            Posture::Stand
        });
        let scale = right.hypot(forward).max(100.);
        let (s, c) = yaw.sin_cos();
        let heading = [
            (forward / scale) * c - (right / scale) * s,
            (forward / scale) * s + (right / scale) * c,
        ];
        let velocity = self.player_velocity(medium, heading, input, posture);
        let delta = velocity.delta();
        let mut actual = [0; 3];
        let stay_above = !descend && !self.flying && self.insulated_feet();
        if let Ok(next) = self.space().move_body_with_support(
            self.actor.body,
            delta,
            if self.flying || wet { 0 } else { UNIT / 2 },
            |v| {
                stay_above
                    && self.materials.entries[v.id.index() as usize]
                        .environment
                        .freeze
                        .is_some()
            },
        ) {
            actual = next.moved;
            self.actor.body = next.body;
            self.grounded = next.grounded;
            if !observing && self.flying && delta[1] < 0 && next.grounded {
                self.flying = false;
            }
            self.velocity = velocity.after_motion(next.moved, next.grounded);
        }
        if observing {
            return previous.0 != self.actor.body;
        }
        if self.actor.body.origin().0 != previous.0.origin().0 {
            self.explore();
        }
        if self.grounded && !self.flying {
            self.press_surface(self.body_center_at(0).0, self.actor.body.origin().1[1]);
        }
        let changed = self.metabolism(actual);
        let settled = self.maintain_table();
        let picked_up = self.collect_drops();
        (self.rules.portable && self.rules.processor().step(&mut self.items.workshop.kiln))
            || simulated
            || settled
            || picked_up
            || changed
            || previous != (self.actor.body, self.velocity, self.grounded, self.flying)
    }
}

const RISE: u8 = 1;
const LOWER: u8 = 2;
const FLIGHT: u8 = 4;
const SPRINT: u8 = 8;
const CRAWL: u8 = 16;

fn buttons(rise: bool, lower: bool, flight: bool, sprint: bool, crawl: bool) -> u8 {
    ((rise as u8) * RISE)
        | ((lower as u8) * LOWER)
        | ((flight as u8) * FLIGHT)
        | ((sprint as u8) * SPRINT)
        | ((crawl as u8) * CRAWL)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Posture {
    Stand,
    Crouch,
    Crawl,
}

impl Play {
    fn current_posture(&self) -> Posture {
        let height = self.actor.body.size()[1];
        if height < self.game.actor.height_for(Posture::Crouch) {
            Posture::Crawl
        } else if height < self.game.actor.height {
            Posture::Crouch
        } else {
            Posture::Stand
        }
    }

    fn posture(&mut self, requested: Posture) -> Posture {
        let spec = &self.game.actor;
        let height = spec.height_for(requested);
        let current = self.actor.body;
        if current.size()[1] != height {
            let (feet, offset) = current.origin();
            let Ok(body) = Aabb::new(feet, offset, [2 * spec.half, height, 2 * spec.half]) else {
                return self.current_posture();
            };
            // Never expand into a ceiling or an unloaded cell.
            if height > current.size()[1]
                && !self
                    .space()
                    .overlaps(body)
                    .is_ok_and(|hits| hits.is_empty())
            {
                return self.current_posture();
            }
            self.actor.body = body;
            self.actor.eye_height = spec.eye_for(height);
        }
        requested
    }
}

fn direction(yaw: f32, pitch: f32) -> [f64; 3] {
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    [cy * cp, sp, sy * cp].map(f64::from)
}
impl Play {
    fn pick(&self, yaw: f32, pitch: f32) -> Option<Hit> {
        self.space()
            .raycast(
                self.actor.camera().ok()?,
                direction(yaw, pitch),
                self.actor.reach,
            )
            .ok()
            .flatten()
    }
    fn space(&self) -> Space<'_> {
        Space {
            world: &self.world,
            shapes: &self.shapes,
        }
    }
    fn voxel(&self, index: usize) -> Voxel {
        self.materials.entries[index].voxel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grounded_gaits_and_clearance() {
        let mut p = Play::new(42, true);
        let start = p.eye();
        let body = p.actor.body;
        for (flags, units) in [(0, 78), (SPRINT, 110), (LOWER | SPRINT, 32)] {
            p.actor.body = body;
            p.step_input(0., 0., 100., flags);
            assert_eq!((p.eye()[0] - start[0]) * UNIT as f32, units as f32);
        }
        assert!(p.eye()[1] < start[1]);
        assert!(p.actor.body.size()[1] < body.size()[1]);
        let mut q = Play::new(42, true);
        assert!(q.restore_player(&p.player()));
        assert_eq!(p.eye(), q.eye());
        q.step_input(0., 0., 0., 0);
        assert_eq!(q.eye()[1], start[1]);
        q.step_input(0., 0., 0., FLIGHT | RISE);
        let y = q.eye()[1];
        q.step_input(0., 0., 0., LOWER);
        assert!(q.eye()[1] < y);
        assert_eq!(q.actor.body.size(), body.size());

        // Move the crouched box half a block up, underneath a full block.
        let (feet, mut offset) = p.actor.body.origin();
        offset[1] = UNIT / 2;
        p.actor.body = Aabb::new(feet, offset, p.actor.body.size()).unwrap();
        let [x, y, z] = feet.0;
        let roof = Block([x, y + 2, z]);
        p.world
            .set(roof, Some(p.voxel(p.materials.build[1].1)))
            .unwrap();
        assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
        assert_eq!(p.posture(Posture::Stand), Posture::Crouch);
        p.world.set(roof, None).unwrap();
        assert_eq!(p.posture(Posture::Stand), Posture::Stand);
    }

    #[test]
    fn crawl_through_one_block_tunnel_and_restore_under_roof() {
        let mut p = Play::new(42, true);
        let x = p.home.0 * SIDE + 4;
        let y = p.spawn_point.0[1] + 10;
        let z = p.home.1 * SIDE + 4;
        let solid = p.voxel(p.materials.build[1].1);
        let cells = p.window.journal.entry(p.home).or_default();
        for dx in 0..5 {
            cells.insert(Block([x + dx, y - 1, z]), Some(solid));
            cells.insert(Block([x + dx, y, z]), None);
            cells.insert(
                Block([x + dx, y + 1, z]),
                (1..=2).contains(&dx).then_some(solid),
            );
        }
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        p.rebuild();
        for _ in 0..32 {
            p.step_input(0., 0., 100., LOWER);
        }
        assert!(p.eye()[0] < (x + 1) as f32);
        let before = p.eye()[0];
        for _ in 0..64 {
            p.step_input(0., 0., 100., CRAWL | RISE | LOWER | SPRINT);
        }
        assert_eq!(p.eye()[0], before + 1.);
        assert!(p.eye()[1] < (y + 1) as f32);
        assert_eq!(p.actor.body.size()[1], 614);
        let mut q = Play::new(42, true);
        p.dirty.insert((p.instance.clone(), p.home));
        for key in p.take_regions() {
            assert!(q.restore_region(&key, &p.region(&key).unwrap()));
        }
        let mut invalid: serde_json::Value = serde_json::from_str(&p.player()).unwrap();
        invalid["crouched"] = true.into();
        assert!(!q.restore_player(&invalid.to_string()));
        assert!(q.restore_player(&p.player()));
        assert_eq!(q.eye(), p.eye());
        for flags in [LOWER, 0, RISE, FLIGHT | RISE] {
            q.step_input(0., 0., 0., flags);
            assert!(!q.flying());
            assert_eq!(q.current_posture(), Posture::Crawl);
            assert_eq!(q.eye(), p.eye());
        }
        for _ in 0..110 {
            q.step_input(0., 0., 100., 0);
            assert!(q.space().overlaps(q.actor.body).unwrap().is_empty());
        }
        assert!(q.eye()[0] > (x + 3) as f32);
        assert_eq!(q.current_posture(), Posture::Stand);
    }

    #[test]
    fn crawl_dimensions_and_speed_are_root_pack_settings() {
        let mut selection = ecology::tests::selection();
        let mut open = |height: i32, speed: i32| {
            let package = &mut selection["packages"][0];
            let mut game: serde_json::Value =
                serde_json::from_str(package["game"].as_str().unwrap()).unwrap();
            game["actor"]["crawlHeight"] = height.into();
            game["actor"]["crawlSpeed"] = speed.into();
            package["game"] = game.to_string().into();
            Play::open(42, false, &selection.to_string())
        };
        assert!(open(1025, 10).is_none());
        assert!(open(700, 33).is_none());
        let mut p = open(700, 10).unwrap();
        let start = p.eye();
        p.step_input(0., 0., 100., CRAWL);
        assert_eq!(p.actor.body.size()[1], 700);
        assert_eq!((p.eye()[0] - start[0]) * UNIT as f32, 10.);
        assert!(p.eye()[1] < start[1]);
    }

    #[test]
    fn spawn_jump_flight_and_landing() {
        for seed in [42, u64::MAX] {
            let mut p = Play::new(seed, true);
            assert!(p.space().overlaps(p.actor.body).unwrap().is_empty());
            let start = p.eye();
            p.step(0., 0., 0., true, false, false);
            assert!(p.eye()[1] > start[1]);
            for i in 0..120 {
                p.step(0., 0., 0., true, false, i == 0);
            }
            assert!(p.eye()[1] > start[1] + 18.);
            for i in 0..160 {
                p.step(0., 0., 0., false, false, i == 0);
            }
            assert_eq!(p.eye(), start);
        }
    }
    #[test]
    fn wall_corner_and_water_edge() {
        let mut p = Play::new(42, false);
        let Block([x, y, z]) = p.actor.body.origin().0;
        p.actor.body = p.game.actor.body(Block([x, y + 10, z])).unwrap();
        for dx in 0..=3 {
            for dz in 0..=3 {
                p.world
                    .set(
                        Block([x + dx, y + 9, z + dz]),
                        Some(p.voxel(p.materials.build[1].1)),
                    )
                    .unwrap();
                if dx == 3 || dz == 3 {
                    p.world
                        .set(
                            Block([x + dx, y + 10, z + dz]),
                            Some(p.voxel(p.materials.build[1].1)),
                        )
                        .unwrap();
                }
            }
        }
        for _ in 0..90 {
            p.step(0., 100., 100., false, false, true);
        }
        assert!(!p.flying);
        let end = p.eye();
        assert!((end[0] - x as f32 - 2.7).abs() < 0.01 && (end[2] - z as f32 - 2.7).abs() < 0.01);
        p.world
            .set(
                Block([x + 2, y + 10, z + 2]),
                Some(p.voxel(p.materials.liquid)),
            )
            .unwrap();
        p.step(0., 0., 0., true, false, false);
        assert!(p.velocity.speed()[1] > 0. && p.eye()[1] > end[1]);
    }

    #[test]
    fn placement_uses_the_selected_face_across_a_negative_seam() {
        let mut p = Play::new(42, true);
        let Block([x, y, z]) = p.actor.body.origin().0;
        while p.stream() {}
        let axis = p
            .materials
            .build
            .iter()
            .position(|(id, _)| id.name() == "deepslate")
            .unwrap();
        let edge = x + 8;
        let y = y + 20;
        let wall = Block([edge, y, z]);
        p.world
            .set(wall, Some(p.voxel(p.materials.build[1].1)))
            .unwrap();
        p.actor.body = p.game.actor.body(Block([edge - 3, y - 1, z])).unwrap();
        assert_eq!(p.pick(0., 0.).unwrap().block, wall);
        for x in [edge - 1, edge - 2] {
            assert!(p.edit(0., 0., true, axis));
            let hit = p.pick(0., 0.).unwrap();
            assert_eq!(hit.block, Block([x, y, z]));
            assert_eq!(
                p.world
                    .get(hit.block)
                    .unwrap()
                    .unwrap()
                    .state
                    .unwrap()
                    .facing,
                Facing::West
            );
        }
        assert!(!p.edit(0., 0., true, axis));
        assert!(p.edit(0., 0., false, axis));
        assert!(p.edit(0., 0., false, axis));
        assert_eq!(p.pick(0., 0.).unwrap().block, wall);
    }
}
