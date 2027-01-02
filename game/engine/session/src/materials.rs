use super::*;
use craftverse_engine::physics::Shape;
use craftverse_engine::registry::{MaterialQueue, Model, StateRef};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Layers {
    pub top: StableId,
    pub fill: StableId,
    pub base: StableId,
    pub liquid: StableId,
    #[serde(default)]
    pub caves: bool,
    // Read the retired shell thickness in pre-release data packs only.
    #[serde(rename = "depth")]
    _legacy_depth: Option<i64>,
    pub fill_depth: i64,
    pub surfaces: Vec<(Material, StableId)>,
}
pub(super) struct Entry {
    pub state: StateRef,
    pub voxel: Voxel,
    pub rgb: u32,
    tile: u16,
    icon: u16,
    pub geometry: Shape,
    pub environment: dynamics::Environment,
}
impl Entry {
    pub fn render(&self) -> u64 {
        u64::from(self.rgb) | (u64::from(self.tile) << 24)
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Aligned with directory(), including items whose placed block has another ID.
    pub fn item_tiles(&self) -> Vec<u16> {
        self.materials
            .build
            .iter()
            .map(|(_, i)| self.materials.entries[*i].icon)
            .collect()
    }
}

/// One three-image atlas row. Exact states override the block's fallback
/// row. Orientable models have a shared cap and a north-facing front at 0°.
#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum TileBinding {
    Block(String),
    Exact { state: StateRef },
    Oriented { state: StateRef, rotation: u16 },
}

impl Play {
    pub fn bind_tiles(&mut self, ids: &[String]) -> u32 {
        if ids.len() > 1365 {
            return 0;
        }
        let rows = ids
            .iter()
            .cloned()
            .map(TileBinding::Block)
            .collect::<Vec<_>>();
        self.bind_tile_models(&rows).map_or(0, |(count, _)| count)
    }

    /// Palette-only bindings. Validate the entire table before changing any
    /// entries. Index zero selects the untextured color for all six faces.
    pub fn bind_tile_models(&mut self, rows: &[TileBinding]) -> Option<(u32, Vec<[i32; 6]>)> {
        if rows.len() > 1365 {
            return None;
        }
        let mut blocks = BTreeMap::new();
        let mut states = BTreeMap::new();
        let mut layers = vec![[-1; 6]];
        for (i, row) in rows.iter().enumerate() {
            let tile = i as u16 + 1;
            let base = i as i32 * 3;
            // Same order as mesh faces: +X, -X, +Y, -Y, +Z, -Z.
            let faces = match row {
                TileBinding::Block(id) => {
                    blocks.insert(id.as_str(), tile);
                    [0, 0, 1, 2, 0, 0]
                }
                TileBinding::Exact { state } => {
                    if states.insert(state, tile).is_some() {
                        return None;
                    }
                    [0, 0, 1, 2, 0, 0]
                }
                TileBinding::Oriented { state, rotation } => {
                    let front = match rotation {
                        0 => 5,
                        90 => 0,
                        180 => 4,
                        270 => 1,
                        _ => return None,
                    };
                    if states.insert(state, tile).is_some() {
                        return None;
                    }
                    let mut faces = [0, 0, 1, 1, 0, 0];
                    faces[front] = 2;
                    faces
                }
            };
            layers.push(faces.map(|n| base + n));
        }
        // Horizontal pillars share the original pixels. Only the face lookup
        // changes. Mesh groups have 11 bits, atlas indices use the low 12.
        let mut horizontal = BTreeMap::new();
        for (id, indices) in &self.materials.axes {
            let Some(&tile) = blocks.get(id.as_str()) else {
                continue;
            };
            if layers.len() + 2 > 2048 {
                return None;
            }
            let side = i32::from(tile - 1) * 3;
            let rotated = side | 4096;
            horizontal.insert(indices[0], layers.len() as u16);
            layers.push([side + 1, side + 2, rotated, rotated, rotated, rotated]);
            horizontal.insert(indices[2], layers.len() as u16);
            layers.push([rotated, rotated, side, side, side + 1, side + 2]);
        }
        // A door row carries the lower and upper images in slots 0 and 1.
        // Reuse the same atlas layers for all directions and hinge positions.
        let mut halves = BTreeMap::new();
        for id in self.materials.doors.keys() {
            let Some(&tile) = blocks.get(id.as_str()) else {
                continue;
            };
            if layers.len() + 2 > 2048 {
                return None;
            }
            let first = layers.len() as u16;
            let base = i32::from(tile - 1) * 3;
            halves.insert(id, first);
            layers.push([base; 6]);
            layers.push([base + 1; 6]);
        }
        // Wall elements use the standing sprite, centered on each segment.
        // Bit 13 selects this projection. Bits 14..17 hold the base height.
        for wall in self.materials.mounts.walls.values() {
            let Some(&tile) = blocks.get(wall.as_str()) else {
                continue;
            };
            let Shape::Boxes(parts) = self.materials.entries[self.materials.initial[wall]].geometry
            else {
                return None;
            };
            let base = parts.boxes().iter().map(|p| p[1]).min()?;
            for layer in &mut layers[usize::from(tile)] {
                *layer |= 8192 | (i32::from(base) << 14);
            }
        }
        let mut matched = BTreeSet::new();
        for entry in &mut self.materials.entries {
            let id = entry.state.id.as_str();
            entry.icon = states
                .get(&entry.state)
                .or_else(|| blocks.get(id))
                .copied()
                .unwrap_or_default();
            entry.tile = horizontal
                .get(&(entry.voxel.id.index() as usize))
                .copied()
                .unwrap_or(entry.icon);
            if !states.contains_key(&entry.state)
                && let Some(first) = halves.get(&entry.state.id)
            {
                entry.tile = *first + u16::from(entry.state.properties["half"] == "upper");
            }
            if entry.tile > 0 {
                matched.insert(id);
            }
        }
        Some((matched.len() as u32, layers))
    }
}
pub(super) struct Materials {
    pub covers: craftverse_engine::world::CoverStates,
    pub entries: Vec<Entry>,
    pub build: Vec<(StableId, usize)>,
    pub initial: BTreeMap<StableId, usize>,
    slots: BTreeMap<StateRef, usize>,
    axes: BTreeMap<StableId, [usize; 3]>,
    pub liquid: usize,
    pub gates: BTreeSet<StableId>,
    pub doors: BTreeMap<StableId, Model>,
    pub mounts: mount::Mounts,
    pub falling: BTreeMap<StableId, falling::Rule>,
}
impl Materials {
    pub fn load(
        game: &Game,
        registry: &Registry,
        rules: &items::Rules,
        shapes: &mut Shapes,
    ) -> Option<Self> {
        let mut entries = vec![];
        let mut initial = BTreeMap::new();
        let mut slots = BTreeMap::new();
        let mut doors = BTreeMap::new();
        let mut mounts = mount::Mounts::default();
        let mut falling = BTreeMap::new();
        for (id, block, props, brightness) in registry.state_slots(&game.material_order) {
            let def = block.definition.as_ref()?;
            let key = StateRef {
                id: block.id.clone(),
                properties: props.clone(),
            };
            if *props == def.initial {
                if let Some(delay) = def
                    .fall_delay
                    .or_else(|| rules.catalog.reaction(&block.id)?.tip.map(|n| n.get()))
                {
                    falling.insert(
                        block.id.clone(),
                        falling::Rule::bind(&block.id, delay, game, rules)?,
                    );
                }
                if let Some(wall) = &def.wall_variant {
                    mounts.walls.insert(block.id.clone(), wall.clone());
                }
                if matches!(def.model, Model::Door | Model::SignalDoor) {
                    doors.insert(block.id.clone(), def.model);
                }
                initial.insert(block.id.clone(), entries.len());
            }
            slots.insert(key.clone(), entries.len());
            let mut geometry = def.geometry(props);
            if rules.paired(&key.id) {
                geometry = paired::joined_shape(&key, geometry)?;
            }
            let physical = if def.collision == Shape::Empty {
                Shape::Empty
            } else {
                geometry
            };
            let freeze = rules.catalog.reaction(&key.id).and_then(|r| r.freeze);
            shapes.bind_model(
                id,
                physical,
                if freeze.is_some() {
                    Shape::Full
                } else if geometry == Shape::Full {
                    physical
                } else {
                    geometry
                },
            );
            if let Some(group) = &def.fence_group {
                shapes.bind_fence_group(id, group.clone());
            }
            if def.no_fence_support {
                shapes.exclude_fence_support(id);
            }
            let facing = match props.get("facing") {
                Some(s) => serde_json::from_value(serde_json::Value::String(s.clone())).ok()?,
                None => Facing::Up,
            };
            let voxel = Voxel {
                id,
                opaque: def.queue == MaterialQueue::Opaque && geometry == Shape::Full,
                state: Some(BlockState { facing, brightness }),
            };
            let [r, g, b] = rules
                .catalog
                .reaction(&key.id)
                .and_then(|r| r.cracking.as_ref())
                .and_then(|c| {
                    c.colors
                        .get(props.get("age")?.parse::<usize>().ok()?.checked_sub(1)?)
                })
                .copied()
                .unwrap_or(def.color);
            let [r, g, b] = game
                .crop
                .as_ref()
                .filter(|c| c.plant == key.id)
                .and_then(|c| {
                    let n = c
                        .stages
                        .iter()
                        .position(|a| Some(a) == key.properties.get("age"))?;
                    c.colors.get(n).copied()
                })
                .unwrap_or([r, g, b]);
            entries.push(Entry {
                environment: game.physics.bind(def, key.id == game.layers.liquid, freeze),
                state: key,
                voxel,
                tile: 0,
                icon: 0,
                geometry,
                rgb: u32::from_be_bytes([0, r, g, b]),
            });
        }
        let mut covers = craftverse_engine::world::CoverStates::default();
        for (block, targets, [r, g, b]) in rules.catalog.cover_states() {
            let bare = initial[block];
            let active = entries
                .iter()
                .position(|e| &e.state.id == block && e.voxel.id != entries[bare].voxel.id)?;
            entries[active].rgb = u32::from_be_bytes([0, r, g, b]);
            let ids = entries
                .iter()
                .filter(|e| targets.contains(&e.state.id))
                .map(|e| e.voxel.id)
                .collect();
            covers.bind([entries[bare].voxel.id, entries[active].voxel.id], ids);
        }
        for e in &entries {
            if rules.fuel_station(&e.state.id).is_some() {
                let base = &entries[initial[&e.state.id]].state;
                if e.state.properties.contains_key("lit") || base.properties.contains_key("lit") {
                    if base.properties.get("lit")? != "false" {
                        return None;
                    }
                    let mut other = e.state.clone();
                    let lit = other.properties.get_mut("lit")?;
                    *lit = match lit.as_str() {
                        "true" => "false",
                        "false" => "true",
                        _ => return None,
                    }
                    .into();
                    slots.get(&other)?;
                }
            }
            if let Some(n) = e.state.properties.get("layers")
                && let Ok(n @ 1..=7) = n.parse::<u8>()
                && matches!(e.geometry, Shape::Boxes(_))
            {
                let mut next = e.state.clone();
                next.properties.insert("layers".into(), (n + 1).to_string());
                shapes.bind_double(e.voxel.id, entries[*slots.get(&next)?].voxel.id);
            }
            if matches!(e.geometry, Shape::LowerSlab | Shape::UpperSlab) {
                let mut double = e.state.clone();
                double.properties.insert("type".into(), "double".into());
                shapes.bind_double(e.voxel.id, entries[*slots.get(&double)?].voxel.id);
            }
        }
        let mut gates = BTreeSet::new();
        let mut axes = BTreeMap::new();
        for (id, &i) in &initial {
            let entry = &entries[i];
            if doors.contains_key(id)
                || matches!(entry.geometry, Shape::Gate(_))
                    && entry.state.properties.contains_key("open")
            {
                if rules.catalog.block_use(id).is_some()
                    || game
                        .circuit
                        .as_ref()
                        .is_some_and(|c| c.ids().any(|other| other == id))
                    || rules.catalog.transform_blocks().any(|other| other == id)
                {
                    return None;
                }
                if !doors.contains_key(id) {
                    gates.insert(id.clone());
                }
            }
            if entry.geometry != Shape::Full
                || entry.state.properties.len() != 1
                || !entry.state.properties.contains_key("axis")
                || registry
                    .block(id.as_str())?
                    .definition
                    .as_ref()?
                    .states()
                    .len()
                    != 3
            {
                continue;
            }
            let [Some(x), Some(y), Some(z)] = ["x", "y", "z"].map(|axis| {
                let mut state = entry.state.clone();
                state.properties.insert("axis".into(), axis.into());
                slots.get(&state).copied()
            }) else {
                continue;
            };
            axes.insert(id.clone(), [x, y, z]);
        }
        let mut build = Vec::new();
        let mut seen = BTreeSet::new();
        for id in &game.build {
            if !seen.insert(id) {
                return None;
            }
            let state = rules.catalog.item(id.as_str())?.places.as_ref()?;
            build.push((id.clone(), *slots.get(state)?));
        }
        for item in rules.catalog.items() {
            if let Some(state) = &item.places
                && !seen.contains(&item.id)
            {
                build.push((item.id.clone(), *slots.get(state)?));
            }
        }
        mounts.bind(game, rules, &entries, &build)?;
        let mut door_items = BTreeSet::new();
        for (item, i) in &build {
            let state = &entries[*i].state;
            if rules.paired(&state.id) && state.properties["type"] != "single" {
                return None;
            }
            if doors.contains_key(&state.id)
                && (state.properties["half"] != "lower"
                    || state.properties["open"] != "false"
                    || state.properties["powered"] != "false"
                    || rules.catalog.item(item.as_str())?.durability.is_some()
                    || !door_items.insert(&state.id))
            {
                return None;
            }
            if gates.contains(&state.id)
                && (state.properties["open"] != "false" || state.properties["powered"] != "false")
            {
                return None;
            }
            if rules.fuel_station(&state.id).is_some()
                && state.properties.get("lit").is_some_and(|v| v != "false")
            {
                return None;
            }
        }
        if build.is_empty() || build.len() > 65535 {
            return None;
        }
        let layers = &game.layers;
        let liquid = *initial.get(&layers.liquid)?;
        game.validate_materials(&initial).then_some(Self {
            covers,
            entries,
            build,
            initial,
            slots,
            axes,
            gates,
            doors,
            mounts,
            falling,
            liquid,
        })
    }
    pub fn resolve(&self, state: &StateRef) -> Option<Voxel> {
        Some(self.entries[*self.slots.get(state)?].voxel)
    }
    pub fn part(&self, id: &StableId, [x, y, z]: [i64; 3]) -> usize {
        if let Some(axes) = self.axes.get(id) {
            if x > 1 && y == 1 && z == 1 {
                return axes[0];
            }
            if z > 1 && x == 1 && y == 1 {
                return axes[2];
            }
        }
        self.initial[id]
    }
    pub fn placement(&self, index: usize, facing: Facing) -> Voxel {
        let entry = &self.entries[self.build[index].1];
        if let Some(axes) = self.axes.get(&entry.state.id) {
            let axis = match facing {
                Facing::East | Facing::West => 0,
                Facing::Up | Facing::Down => 1,
                Facing::North | Facing::South => 2,
            };
            return self.entries[axes[axis]].voxel;
        }
        let mut state = entry.state.clone();
        if let Some(s) = state.properties.get_mut("facing") {
            *s = serde_json::to_value(facing)
                .unwrap()
                .as_str()
                .unwrap()
                .into();
            if let Some(v) = self.resolve(&state) {
                return v;
            }
        }
        entry.voxel
    }
}
pub(super) fn horizontal(yaw: f32, reverse: bool) -> &'static str {
    let (z, x) = yaw.sin_cos();
    let (x, z) = if reverse { (-x, -z) } else { (x, z) };
    if x.abs() > z.abs() {
        if x > 0. { "east" } else { "west" }
    } else if z > 0. {
        "south"
    } else {
        "north"
    }
}

impl Play {
    pub(super) fn previews(&self) -> String {
        let previews = self
            .materials
            .build
            .iter()
            .filter_map(|(id, i)| {
                let shape = self.materials.entries[*i].geometry;
                if shape == Shape::Full {
                    return None;
                }
                Some((
                    id.as_str(),
                    (shape == Shape::Cross, shape.preview().boxes().to_vec()),
                ))
            })
            .collect::<BTreeMap<_, _>>();
        serde_json::to_string(&previews).unwrap()
    }
    pub(super) fn oriented(
        &self,
        index: usize,
        hit: Hit,
        yaw: f32,
        pitch: f32,
        face: Facing,
    ) -> (Block, Voxel) {
        let next = Block(std::array::from_fn(|i| hit.block.0[i] + hit.normal[i]));
        let entry = &self.materials.entries[self.materials.build[index].1];
        let mut state = entry.state.clone();
        if state.properties.contains_key("layers")
            && hit.normal[1] == 1
            && let Ok(Some(old)) = self.world.get(hit.block)
        {
            let current = &self.materials.entries[old.id.index() as usize].state;
            if current.id == state.id
                && let Some(n) = current
                    .properties
                    .get("layers")
                    .and_then(|s| s.parse::<u8>().ok())
                && n < 8
            {
                let mut next = current.clone();
                next.properties.insert("layers".into(), (n + 1).to_string());
                if let Some(v) = self.materials.resolve(&next)
                    && self.shapes.merges(old, v, 1)
                {
                    return (hit.block, v);
                }
            }
        }
        let face_player = self
            .rules
            .catalog
            .block_use(&state.id)
            .is_some_and(|binding| binding.face_player);
        let by_yaw = face_player
            || matches!(
                entry.geometry,
                Shape::Stairs(..) | Shape::Gate(_) | Shape::Boxes(_)
            );
        if by_yaw && let Some(value) = state.properties.get_mut("facing") {
            // Device fronts point back towards the player even when targeting a floor or ceiling.
            *value = horizontal(yaw, face_player).into();
        }
        let upper = || {
            let eye = -f64::from(self.actor.camera().unwrap().relative(hit.block)[1]);
            hit.normal[1] < 0
                || (hit.normal[1] == 0 && eye + hit.distance * direction(yaw, pitch)[1] > 0.5)
        };
        match entry.geometry {
            Shape::LowerSlab | Shape::UpperSlab => {
                let kind = state.properties.get_mut("type").unwrap();
                *kind = "double".into();
                let double = self.materials.resolve(&state).unwrap();
                if let Ok(Some(old)) = self.world.get(hit.block)
                    && self.shapes.merges(old, double, hit.normal[1])
                {
                    return (hit.block, double);
                }
                // A ray through the empty half may hit the block behind it.
                if let Ok(Some(old)) = self.world.get(next)
                    && self.shapes.completes_half(old, double)
                {
                    return (next, double);
                }
                state
                    .properties
                    .insert("type".into(), if upper() { "top" } else { "bottom" }.into());
            }
            _ if self.materials.doors.contains_key(&state.id) => {
                let hinge = self.door_hinge(next, &state, hit, yaw, pitch);
                state.properties.insert("hinge".into(), hinge.into());
            }
            Shape::Stairs(..) => {
                state
                    .properties
                    .insert("half".into(), if upper() { "top" } else { "bottom" }.into());
            }
            _ if by_yaw => {}
            _ => return (next, self.materials.placement(index, face)),
        }
        (next, self.materials.resolve(&state).unwrap())
    }
    pub(super) fn surface(&self, m: Material) -> usize {
        let layers = &self.game.layers;
        self.materials.initial[layers
            .surfaces
            .iter()
            .find(|(key, _)| *key == m)
            .map_or(&layers.top, |(_, id)| id)]
    }
}

#[test]
fn remapped_state_drives_place_collision_and_emission() {
    let mut p = Play::new(42, true);
    p.materials.build.reverse();
    let i = p
        .materials
        .build
        .iter()
        .position(|(id, _)| id.as_str() == "craftverse:item:glowstone")
        .unwrap();
    assert_ne!(i, 8);
    assert!(!p.edit(0., -0.48, true, usize::MAX));
    assert!(p.edit(0., -0.48, true, i));
    let hit = p.pick(0., -0.48).unwrap();
    let v = p.world.get(hit.block).unwrap().unwrap();
    assert_ne!(v.id.index() as usize, i);
    assert_eq!(v.state.unwrap().brightness.level(), 15);
    assert_eq!(
        p.materials.entries[v.id.index() as usize].rgb,
        p.colors()[i]
    );
    assert_eq!(p.shapes.shape(v), craftverse_engine::physics::Shape::Full);
}

#[test]
fn tiles_only_affect_the_render_palette() {
    let mut p = Play::new(42, true);
    let before = (p.player(), p.items(), p.colors(), p.map_view());
    let id = p.materials.entries[0].state.id.as_str().to_owned();
    assert_eq!(
        p.bind_tiles(&["unrelated:block:missing".into(), id.clone()]),
        1
    );
    for entry in &p.materials.entries {
        let tile = if entry.state.id.as_str() == id { 2 } else { 0 };
        assert_eq!(entry.render(), u64::from(entry.rgb) | (tile << 24));
    }
    assert_eq!(p.bind_tiles(&vec![id.clone(); 1366]), 0);
    assert_eq!(p.materials.entries[0].tile, 2);
    let mut names = vec!["other:block:rock".to_owned(); 299];
    names.push(id);
    assert_eq!(p.bind_tiles(&names), 1);
    assert_eq!(p.materials.entries[0].render() >> 24, 300);
    assert_eq!((p.player(), p.items(), p.colors(), p.map_view()), before);
    assert_eq!(p.bind_tiles(&[]), 0);
    assert!(
        p.materials
            .entries
            .iter()
            .all(|e| e.render() == u64::from(e.rgb))
    );
}

/// A native host can layer data-only colour packs over its existing palette.
/// State indices, collision, masking, save data and the network catalog stay unchanged.
#[cfg(not(target_arch = "wasm32"))]
impl Play {
    pub fn palette(&self) -> Vec<(String, u32)> {
        self.materials
            .entries
            .iter()
            .map(|e| (e.state.id.as_str().to_string(), e.rgb))
            .collect()
    }
    pub fn apply_palette(&mut self, palette: &[(String, u32)]) -> bool {
        if palette.len() != self.materials.entries.len()
            || self
                .materials
                .entries
                .iter()
                .zip(palette)
                .any(|(entry, (id, color))| entry.state.id.as_str() != id || *color > 0xffffff)
        {
            return false;
        }
        for (entry, (_, color)) in self.materials.entries.iter_mut().zip(palette) {
            entry.rgb = *color;
        }
        true
    }
}

#[cfg(test)]
mod model_tests {
    use super::*;
    use serde_json::{Value, json};

    pub(super) fn platform(p: &mut Play) -> [i64; 3] {
        while p.stream() {}
        let Block([x, y, z]) = p.actor.body.origin().0;
        let y = y + 30;
        let floor = p.voxel(p.materials.initial[&p.game.layers.base]);
        for dx in 0..=4 {
            p.world.set(Block([x + dx, y - 1, z]), Some(floor)).unwrap();
        }
        p.actor.body = p.game.actor.body(Block([x, y, z])).unwrap();
        p.grounded = true;
        [x, y, z]
    }

    #[test]
    fn placed_stair_is_walkable_and_underside_reverses_the_half() {
        let mut p = Play::new(42, true);
        let [x, y, z] = platform(&mut p);
        let index = p
            .materials
            .build
            .iter()
            .position(|(id, _)| id.as_str() == "craftverse:item:oak_stairs")
            .unwrap();
        let pos = Block([x + 2, y, z]);
        assert!(p.edit(0., -0.68, true, index));
        let shape = |p: &Play| p.shapes.shape(p.world.get(pos).unwrap().unwrap());
        assert_eq!(shape(&p), Shape::Stairs(1, false));
        let (_, up) = p.oriented(
            index,
            Hit {
                block: pos,
                normal: [0, -1, 0],
                distance: 1.,
            },
            std::f32::consts::FRAC_PI_2,
            0.,
            Facing::Down,
        );
        assert_eq!(p.shapes.shape(up), Shape::Stairs(2, true));
        let mut elevations = BTreeSet::new();
        for _ in 0..28 {
            p.step(0., 0., 100., false, false, false);
            let (b, off) = p.actor.body.origin();
            elevations.insert((b.0[1] - y) * i64::from(UNIT) + i64::from(off[1]));
        }
        assert_eq!(elevations, BTreeSet::from([0, 512, 1024]));
    }

    // Build the same shape fixture in either an add-on or a standalone root.
    pub(super) fn brick_pack(addon: bool, model: &str, states: &[Value]) -> Value {
        let (mut selection, namespace, name) = if addon {
            let pack = craftverse_content::official_package("official");
            let files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
            let pack = json!({
                "root":"craftverse","roots":{"craftverse":"*","bay":"*"},"packages":[{
                    "manifest": include_str!("../../../../tests/fixtures/packs/bay/manifest.json"),
                    "digest":format!("bay-{model}"),"files":{
                        "data/blocks/brick.json":include_str!("../../../../tests/fixtures/packs/bay/data/blocks/brick.json"),
                        "data/workshop.json":include_str!("../../../../tests/fixtures/packs/bay/data/workshop.json")
                    }
                },{
                    "manifest":pack.manifest,"digest":pack.digest,"files":files,
                    "game":include_str!("../../../content/game.json")
                }]
            });
            (pack, "bay", "brick")
        } else {
            let mut pack = ecology::tests::selection();
            pack["packages"].as_array_mut().unwrap().truncate(1);
            pack["roots"] = json!({"shoal":"*"});
            (pack, "shoal", "salt_brick")
        };
        let files = &mut selection["packages"][0]["files"];
        let key = format!("data/blocks/{name}.json");
        let mut block: Value = serde_json::from_str(files[&key].as_str().unwrap()).unwrap();
        let def = &mut block["definition"];
        def["model"] = json!(model);
        def["initial"] = states[0].clone();
        def["states"] = states
            .iter()
            .map(|props| json!({"properties":props,"brightness":0}))
            .collect();
        files[key] = json!(block.to_string());

        let mut book: Value =
            serde_json::from_str(files["data/workshop.json"].as_str().unwrap()).unwrap();
        let item_id = format!("{namespace}:item:{name}");
        let item = book["items"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|v| v["id"] == item_id)
            .unwrap();
        item["places"]["properties"] = states[0].clone();
        let g = &mut book["gathering"];
        if addon {
            *g = json!({"tables":[],"harvest":[]});
        }
        let id = format!("{namespace}:block:{name}");
        let table = format!("{namespace}:loot_table:single");
        let rules = g["harvest"].as_array_mut().unwrap();
        rules.retain(|r| r["block"] != id);
        rules.push(json!({"block":id,"ticks":1,"worldDrop":true,"table":table}));
        g["tables"].as_array_mut().unwrap().push(json!({
            "id":table,"drops":[{"stack":{"item":item_id,"count":1}}]
        }));
        files["data/workshop.json"] = json!(book.to_string());
        selection
    }

    pub(super) fn slab_pack(addon: bool) -> Value {
        brick_pack(
            addon,
            "slab",
            &["bottom", "top", "double"].map(|kind| json!({"type":kind})),
        )
    }

    #[test]
    fn merging_a_storage_slab_cannot_overwrite_its_contents() {
        use crate::table_pack_tests::{click, panel};
        let mut pack = slab_pack(false);
        let file = &mut pack["packages"][0]["files"]["data/workshop.json"];
        let mut book: Value = serde_json::from_str(file.as_str().unwrap()).unwrap();
        book["blockUses"] = json!([{"block":"shoal:block:salt_brick","kind":"storage","slots":1}]);
        *file = json!(book.to_string());
        let mut p = Play::open(42, false, &pack.to_string()).unwrap();
        assert!(p.bind_world("local:save:storage"));
        platform(&mut p);
        p.items.backpack = serde_json::from_value(json!([
            {"item":"shoal:item:salt_brick","count":3}
        ]))
        .unwrap();
        let place = p.request_edit(0., -0.68, true, "0").unwrap();
        assert_eq!(p.commit_edit(&place), "ok");
        let use_slab = r#"{"verb":"use","yaw":0,"pitch":-0.51,"slot":0}"#;
        assert_eq!(p.command(p.epoch(), use_slab), "ok");
        click(&mut p, "backpack", 0, false);
        click(&mut p, "grid", 0, true);
        click(&mut p, "backpack", 0, false);
        let stored = panel(&mut p);
        assert_eq!(stored["slots"][0]["count"], 1);
        for expected in ["rejected", "ok"] {
            p.step(0., 0., 0., false, false, false);
            p.input.secondary = true;
            let merge = p.request_edit(0., -0.51, true, "0").unwrap();
            assert_eq!(p.commit_edit(&merge), expected);
            if expected == "rejected" {
                p.input.secondary = false;
                assert_eq!(p.command(p.epoch(), use_slab), "ok");
                let view = panel(&mut p);
                assert_eq!(view["slots"], stored["slots"]);
                assert_eq!(view["backpack"], stored["backpack"]);
                click(&mut p, "grid", 0, false);
                click(&mut p, "backpack", 0, false);
            }
        }
    }

    #[test]
    fn standalone_pack_declares_slabs_combines_matching_halves_and_restores() {
        let pack = slab_pack(false);
        let id = "shoal:item:salt_brick";
        let open = || Play::open(42, true, &pack.to_string()).unwrap();
        let mut p = open();
        assert!(p.bind_world("local:save:slabs"));
        let [x, y, z] = platform(&mut p);
        let pos = Block([x + 2, y, z]);
        let place = |p: &mut Play, pitch| {
            let request = p.request_edit(0., pitch, true, id).unwrap();
            assert_eq!(p.commit_edit(&request), "ok");
        };
        place(&mut p, -0.68);
        let shape = |p: &Play| p.shapes.shape(p.world.get(pos).unwrap().unwrap());
        assert_eq!(shape(&p), Shape::LowerSlab);
        assert_eq!(p.pick(0., -0.51).unwrap().normal, [0, 1, 0]);
        place(&mut p, -0.51);
        assert_eq!(shape(&p), Shape::Full);
        assert!(p.world.get(Block([x + 2, y + 1, z])).unwrap().is_none());
        let mut restored = open();
        let mut saved_double = false;
        for key in p.take_regions() {
            let data = p.region(&key).unwrap();
            saved_double |= key != "simulation" && data.contains("double");
            assert!(restored.restore_region(&key, &data));
        }
        assert!(saved_double);
        assert!(restored.restore_player(&p.player()));
        assert_eq!(shape(&restored), Shape::Full);
    }
}

#[cfg(test)]
mod slab_tests;

#[cfg(test)]
mod stair_tests;

#[cfg(test)]
mod fence_tests;

#[cfg(test)]
mod gate_tests;

#[cfg(test)]
mod door_tests;

#[cfg(test)]
mod mount_tests;

#[cfg(test)]
mod paired_tests;

#[cfg(test)]
mod falling_tests;

#[cfg(test)]
mod exchange_tests;

#[cfg(test)]
mod fluid_tests;

#[cfg(test)]
mod cover_tests;

#[cfg(test)]
mod ice_tests;
