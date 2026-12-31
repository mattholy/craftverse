use super::*;
use craftverse_engine::registry::{MaterialQueue, StateRef};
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
    pub depth: i64,
    pub fill_depth: i64,
    pub surfaces: Vec<(Material, StableId)>,
}
pub(super) struct Entry {
    pub state: StateRef,
    pub voxel: Voxel,
    pub rgb: u32,
    tile: u16,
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
            .map(|(_, i)| self.materials.entries[*i].tile)
            .collect()
    }
}

impl Play {
    /// Optional renderer bindings are scoped to one frozen palette. No catalog,
    /// persistence, ordering or authorization data comes from the tile pack.
    pub fn bind_tiles(&mut self, ids: &[String]) -> u32 {
        if ids.len() > 1024 {
            return 0;
        }
        let index = ids
            .iter()
            .enumerate()
            .map(|(i, id)| (id.as_str(), i as u16 + 1))
            .collect::<BTreeMap<_, _>>();
        let mut matched = BTreeSet::new();
        for entry in &mut self.materials.entries {
            entry.tile = index
                .get(entry.state.id.as_str())
                .copied()
                .unwrap_or_default();
            if entry.tile > 0 {
                matched.insert(entry.tile);
            }
        }
        matched.len() as u32
    }
}
pub(super) struct Materials {
    pub entries: Vec<Entry>,
    pub build: Vec<(StableId, usize)>,
    pub initial: BTreeMap<StableId, usize>,
    slots: BTreeMap<StateRef, usize>,
    pub liquid: usize,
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
        for (id, block, props, brightness) in registry.state_slots(&game.material_order) {
            let def = block.definition.as_ref()?;
            let key = StateRef {
                id: block.id.clone(),
                properties: props.clone(),
            };
            if *props == def.initial {
                initial.insert(block.id.clone(), entries.len());
            }
            slots.insert(key.clone(), entries.len());
            shapes.bind(id, def.collision);
            let facing = match props.get("facing") {
                Some(s) => serde_json::from_value(serde_json::Value::String(s.clone())).ok()?,
                None => Facing::Up,
            };
            let voxel = Voxel {
                id,
                opaque: def.queue == MaterialQueue::Opaque,
                state: Some(BlockState { facing, brightness }),
            };
            let [r, g, b] = def.color;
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
                state: key,
                voxel,
                tile: 0,
                rgb: u32::from_be_bytes([0, r, g, b]),
            });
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
        if build.is_empty() || build.len() > 65535 {
            return None;
        }
        let layers = &game.layers;
        let liquid = *initial.get(&layers.liquid)?;
        game.validate_materials(&initial).then_some(Self {
            entries,
            build,
            initial,
            slots,
            liquid,
        })
    }
    pub fn resolve(&self, state: &StateRef) -> Option<Voxel> {
        Some(self.entries[*self.slots.get(state)?].voxel)
    }
    pub fn placement(&self, index: usize, facing: Facing) -> Voxel {
        let entry = &self.entries[self.build[index].1];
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
impl Play {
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
        .position(|(id, _)| id.as_str() == "craftverse:lamp")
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
    assert_eq!(p.bind_tiles(&["unrelated:missing".into(), id.clone()]), 1);
    for entry in &p.materials.entries {
        let tile = if entry.state.id.as_str() == id { 2 } else { 0 };
        assert_eq!(entry.render(), u64::from(entry.rgb) | (tile << 24));
    }
    assert_eq!(p.bind_tiles(&vec![id.clone(); 1025]), 0);
    assert_eq!(p.materials.entries[0].tile, 2);
    let mut names = vec!["other:rock".to_owned(); 299];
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
