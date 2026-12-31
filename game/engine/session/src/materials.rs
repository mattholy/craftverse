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
            entries.push(Entry {
                state: key,
                voxel,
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
