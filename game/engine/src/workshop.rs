//! World-local data. Only Active publishes a fully checked set of definitions.
mod gather;
pub use gather::{Absorbent, Freezing, Reaction, ToolChange};
pub mod vitals;
use crate::{
    crafting::{Ingredient, Pattern, Recipe},
    inventory::{Slot, Stack},
    processing::{Process, Station},
    registry::{Manifest, Registry, Source, StableId, StateRef},
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    num::NonZeroU16,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: StableId,
    pub limit: NonZeroU16,
    pub durability: Option<NonZeroU16>,
    pub places: Option<StateRef>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UseKind {
    Crafting,
    Storage {
        slots: usize,
        paired: bool,
        requires_clear_top: bool,
    },
    Processing {
        station: StableId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockUse {
    pub face_player: bool,
    pub kind: UseKind,
}

#[derive(Deserialize)]
struct Binding {
    block: StableId,
    #[serde(default, rename = "facePlayer")]
    face_player: bool,
    #[serde(flatten)]
    kind: BindingKind,
}

// A struct variant also rejects stray keys for crafting, including null fields.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
enum BindingKind {
    Crafting {},
    Storage {
        slots: usize,
        #[serde(default)]
        paired: bool,
        #[serde(default, rename = "requiresClearTop")]
        requires_clear_top: bool,
    },
    Processing {
        station: StableId,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tag {
    id: StableId,
    items: Vec<StableId>,
}

#[derive(Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Fuel {
    Item { item: StableId, ticks: NonZeroU16 },
    Tag { tag: StableId, ticks: NonZeroU16 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StationData {
    id: StableId,
    slots: Vec<NonZeroU16>,
    output: NonZeroU16,
    #[serde(default, deserialize_with = "fuel_list")]
    fuels: Vec<Fuel>,
}

fn fuel_list<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<Fuel>, D::Error> {
    let fuels = Vec::<Fuel>::deserialize(d)?;
    if fuels.is_empty() {
        return Err(serde::de::Error::custom("empty fuel list"));
    }
    Ok(fuels)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub id: StableId,
    pub capacity: NonZeroU16,
    pub items: Vec<Stack>,
    pub station: StableId,
    #[serde(rename = "portableStorage")]
    pub portable_storage: Option<bool>,
    pub life: Option<vitals::Life>,
    #[serde(rename = "survivalItems")]
    pub survival_items: Option<Vec<Stack>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Data {
    format: u8,
    #[serde(default)]
    items: Vec<Item>,
    #[serde(default)]
    tags: Vec<Tag>,
    #[serde(default)]
    recipes: Vec<Recipe>,
    #[serde(default)]
    stations: Vec<StationData>,
    #[serde(default, rename = "blockUses")]
    block_uses: Vec<Binding>,
    #[serde(default)]
    processes: Vec<Process>,
    #[serde(default)]
    starts: Vec<Start>,
    #[serde(default)]
    gathering: gather::Gathering,
    #[serde(default)]
    attributes: Vec<vitals::Attribute>,
    #[serde(default)]
    foods: Vec<vitals::Food>,
    #[serde(default)]
    equipment: Vec<vitals::Equipment>,
    #[serde(default)]
    effects: Vec<vitals::Effect>,
}

#[derive(Default)]
pub struct Workshop {
    gather: gather::GatheringBook,
    attributes: BTreeMap<StableId, vitals::Attribute>,
    foods: BTreeMap<StableId, vitals::Food>,
    equipment: BTreeMap<StableId, vitals::Equipment>,
    effects: BTreeMap<StableId, vitals::Effect>,
    items: BTreeMap<StableId, Item>,
    pub(crate) tags: BTreeMap<StableId, Vec<StableId>>,
    pub(crate) recipes: Vec<Recipe>,
    stations: BTreeMap<StableId, Station>,
    block_uses: BTreeMap<StableId, BlockUse>,
    starts: BTreeMap<StableId, Start>,
}

fn definition(pack: &Manifest, id: &StableId, kind: &str) -> Result<(), String> {
    require(
        id.package() == pack.id
            && id.kind() == kind
            && id.package().len() <= 64
            && id.name().len() <= 64,
        "invalid owner or type",
        id,
    )
}
fn visible(pack: &Manifest, id: &StableId) -> bool {
    id.package() == pack.id || pack.dependencies.contains_key(id.package())
}
fn require(ok: bool, reason: &str, id: &StableId) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("{reason}: {}", id.as_str()))
    }
}

impl Workshop {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.items.values()
    }
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }
    pub fn station(&self, id: &str) -> Option<&Station> {
        self.stations.get(id)
    }
    pub fn block_use(&self, id: &StableId) -> Option<&BlockUse> {
        self.block_uses.get(id)
    }
    pub fn start(&self, id: &str) -> Option<&Start> {
        self.starts.get(id)
    }
    pub fn valid(&self, stack: &Stack) -> bool {
        self.items.get(&stack.item).is_some_and(|item| {
            stack.count <= item.limit
                && match (stack.durability, item.durability) {
                    (None, None) => true,
                    (Some(n), Some(max)) => n > 0 && n <= max.get(),
                    _ => false,
                }
        })
    }
    pub fn limit(&self, slot: &Slot) -> u16 {
        slot.as_ref()
            .and_then(|s| self.items.get(&s.item))
            .map_or(0, |d| d.limit.get())
    }

    fn product(&self, pack: &Manifest, stack: &Stack) -> Result<(), String> {
        require(
            visible(pack, &stack.item) && self.valid(stack),
            "invalid stack",
            &stack.item,
        )
    }
    fn ingredient(&self, pack: &Manifest, need: &Ingredient, capacity: u16) -> Result<(), String> {
        let reference = need.reference();
        let ids = need.members(&self.tags);
        require(
            visible(pack, reference)
                && !ids.is_empty()
                && need.count() <= capacity
                && ids.iter().all(|id| {
                    self.items
                        .get(id)
                        .is_some_and(|i| need.count() <= i.limit.get())
                }),
            "invalid ingredient",
            reference,
        )
    }

    fn add_station(&mut self, pack: &Manifest, data: StationData) -> Result<(), String> {
        definition(pack, &data.id, "station")?;
        require(
            !self.stations.contains_key(&data.id)
                && (1..=4).contains(&data.slots.len())
                && (data.fuels.is_empty() || data.slots.len() == 2),
            "invalid station",
            &data.id,
        )?;
        let mut fuels = BTreeMap::new();
        for fuel in data.fuels {
            let count = NonZeroU16::MIN;
            let (need, ticks) = match fuel {
                Fuel::Item { item, ticks } => (Ingredient::Item { item, count }, ticks),
                Fuel::Tag { tag, ticks } => (Ingredient::Tag { tag, count }, ticks),
            };
            self.ingredient(pack, &need, 1)?;
            for item in need.members(&self.tags) {
                require(
                    fuels.insert(item.clone(), ticks).is_none(),
                    "ambiguous fuel",
                    item,
                )?;
            }
        }
        self.stations.insert(
            data.id.clone(),
            Station {
                id: data.id,
                slots: data.slots,
                output: data.output,
                fuels,
                rules: BTreeMap::new(),
            },
        );
        Ok(())
    }

    fn bind(
        &mut self,
        pack: &Manifest,
        registry: &Registry,
        binding: Binding,
    ) -> Result<(), String> {
        let Binding {
            block,
            face_player,
            kind,
        } = binding;
        definition(pack, &block, "block")?;
        require(
            !self.block_uses.contains_key(&block),
            "duplicate block use",
            &block,
        )?;
        let def = registry
            .block(block.as_str())
            .and_then(|b| b.definition.as_ref())
            .ok_or_else(|| format!("missing block definition: {}", block.as_str()))?;
        if face_player {
            // A placement may select a non-initial state, e.g. the upper half.
            let states = def.states();
            require(
                def.initial.contains_key("facing")
                    && states.keys().all(|properties| {
                        let mut rotated = properties.clone();
                        ["north", "east", "south", "west"]
                            .into_iter()
                            .all(|direction| {
                                rotated.insert("facing".into(), direction.into());
                                states.contains_key(&rotated)
                            })
                    }),
                "incomplete facing states",
                &block,
            )?;
        }
        let kind = match kind {
            BindingKind::Crafting {} => UseKind::Crafting,
            BindingKind::Storage {
                slots,
                paired,
                requires_clear_top,
            } => {
                if paired {
                    use crate::physics::Shape;
                    require(
                        slots <= 27
                            && face_player
                            && def.initial.len() == 2
                            && def.initial.get("type").is_some_and(|v| v == "single")
                            && def.states().len() == 12
                            && def.states().keys().all(|p| {
                                matches!(
                                    p.get("type").map(String::as_str),
                                    Some("left" | "right" | "single")
                                )
                            })
                            && def.collision == Shape::Full
                            && def.model == crate::registry::Model::Elements
                            && matches!(def.geometry(&def.initial),Shape::Boxes(parts) if parts.boxes().len()==1),
                        "invalid paired storage",
                        &block,
                    )?;
                }
                require(
                    (1..=54).contains(&slots),
                    "invalid storage capacity",
                    &block,
                )?;
                UseKind::Storage {
                    paired,
                    slots,
                    requires_clear_top,
                }
            }
            BindingKind::Processing { station } => {
                require(
                    visible(pack, &station) && self.stations.contains_key(&station),
                    "invalid processing station",
                    &station,
                )?;
                UseKind::Processing { station }
            }
        };
        self.block_uses
            .insert(block, BlockUse { face_player, kind });
        Ok(())
    }

    /// Each call only mutates the private candidate being prepared by the loader.
    pub(crate) fn append(
        &mut self,
        pack: &Manifest,
        file: Source<'_>,
        registry: &Registry,
    ) -> Result<(), String> {
        let data: Data = file.parse().map_err(|e| e.to_string())?;
        if data.format != 1 {
            return Err("unknown workshop format".into());
        }
        for item in data.items {
            definition(pack, &item.id, "item")?;
            require(
                !self.items.contains_key(&item.id)
                    && (item.durability.is_none() || item.limit.get() == 1),
                "invalid item",
                &item.id,
            )?;
            if let Some(place) = &item.places {
                require(
                    visible(pack, &place.id)
                        && registry
                            .block(place.id.as_str())
                            .and_then(|b| b.definition.as_ref())
                            .is_some_and(|d| d.states().contains_key(&place.properties)),
                    "invalid placement",
                    &item.id,
                )?;
            }
            self.items.insert(item.id.clone(), item);
        }
        for tag in data.tags {
            definition(pack, &tag.id, "tag")?;
            let mut seen = BTreeSet::new();
            require(
                !self.tags.contains_key(&tag.id)
                    && !tag.items.is_empty()
                    && tag.items.iter().all(|id| {
                        visible(pack, id) && self.items.contains_key(id) && seen.insert(id)
                    }),
                "invalid tag",
                &tag.id,
            )?;
            self.tags.insert(tag.id, tag.items);
        }
        self.add_gathering(pack, registry, data.gathering)?;
        for a in data.attributes {
            definition(pack, &a.id, "attribute")?;
            require(
                a.initial <= a.max && !self.attributes.contains_key(&a.id),
                "invalid attribute",
                &a.id,
            )?;
            self.attributes.insert(a.id.clone(), a);
        }
        let attribute = |id: &StableId| visible(pack, id) && self.attributes.contains_key(id);
        for e in data.equipment {
            definition(pack, &e.item, "item")?;
            require(
                attribute(&e.attribute)
                    && e.frost_walk.as_ref().is_none_or(|walk| {
                        e.slot == vitals::ArmorSlot::Feet
                            && (1..=4).contains(&walk.radius)
                            && visible(pack, &walk.block)
                            && self
                                .reaction(&walk.block)
                                .is_some_and(|r| r.thaw && r.cracking.is_some())
                    })
                    && !self.equipment.contains_key(&e.item)
                    && self.items.get(&e.item).is_some_and(|i| i.limit.get() == 1),
                "invalid equipment",
                &e.item,
            )?;
            self.equipment.insert(e.item.clone(), e);
        }
        for e in data.effects {
            definition(pack, &e.id, "effect")?;
            require(
                attribute(&e.attribute)
                    && !self.effects.contains_key(&e.id)
                    && (1..=16).contains(&e.layers),
                "invalid effect",
                &e.id,
            )?;
            self.effects.insert(e.id.clone(), e);
        }
        for f in data.foods {
            definition(pack, &f.item, "item")?;
            require(
                self.items.contains_key(&f.item)
                    && !self.foods.contains_key(&f.item)
                    && (!f.restore.is_empty() || f.effect.is_some())
                    && f.effect
                        .as_ref()
                        .is_none_or(|id| visible(pack, id) && self.effects.contains_key(id))
                    && f.restore
                        .keys()
                        .all(|id| visible(pack, id) && self.attributes.contains_key(id)),
                "invalid food",
                &f.item,
            )?;
            self.foods.insert(f.item.clone(), f);
        }
        for station in data.stations {
            self.add_station(pack, station)?;
        }
        for binding in data.block_uses {
            self.bind(pack, registry, binding)?;
        }
        for recipe in data.recipes {
            definition(pack, &recipe.id, "recipe")?;
            if let Some(block) = &recipe.workbench {
                require(
                    visible(pack, block) && self.workbench(block).is_some(),
                    "invalid workbench",
                    &recipe.id,
                )?;
            }
            require(recipe.pattern.valid_size(), "invalid grid", &recipe.id)?;
            let needs: Vec<_> = match &recipe.pattern {
                Pattern::Fixed(rows) => rows.iter().flatten().collect(),
                Pattern::Any(rows) => rows.iter().collect(),
            };
            for need in needs {
                self.ingredient(pack, need, u16::MAX)?;
            }
            self.product(pack, &recipe.output)?;
            if let Some(stack) = &recipe.remainder {
                self.product(pack, stack)?;
            }
            require(
                !self
                    .recipes
                    .iter()
                    .any(|old| old.id == recipe.id || old.conflicts(&recipe, &self.tags)),
                "duplicate or ambiguous recipe",
                &recipe.id,
            )?;
            self.recipes.push(recipe);
        }
        let mut ids = BTreeSet::new();
        for rule in data.processes {
            definition(pack, &rule.id, "process")?;
            require(
                ids.insert(rule.id.clone()) && visible(pack, &rule.station),
                "invalid process",
                &rule.id,
            )?;
            let station = self
                .stations
                .get(&rule.station)
                .ok_or_else(|| format!("unknown station: {}", rule.station.as_str()))?;
            let valid_inputs = if station.fuels.is_empty() {
                rule.inputs.len() == station.slots.len() && rule.experience_hundredths == 0
            } else {
                rule.inputs.len() == 1
            };
            require(
                valid_inputs && rule.output.count <= station.output,
                "invalid capacity",
                &rule.id,
            )?;
            self.product(pack, &rule.output)?;
            for (need, cap) in rule.inputs.iter().zip(&station.slots) {
                self.ingredient(pack, need, cap.get())?;
            }
            require(
                !station.rules.values().any(|old| {
                    old.inputs
                        .iter()
                        .zip(&rule.inputs)
                        .all(|(a, b)| a.intersects(b, &self.tags))
                }),
                "ambiguous process",
                &rule.id,
            )?;
            self.stations
                .get_mut(&rule.station)
                .unwrap()
                .rules
                .insert(rule.id.clone(), rule);
        }
        for start in data.starts {
            definition(pack, &start.id, "start")?;
            if let Some(life) = &start.life {
                self.check_life(pack, life)?;
            }
            require(
                !self.starts.contains_key(&start.id)
                    && start.capacity.get() <= 256
                    && start.items.len() <= usize::from(start.capacity.get())
                    && start
                        .survival_items
                        .as_ref()
                        .is_none_or(|s| s.len() <= usize::from(start.capacity.get()))
                    && visible(pack, &start.station)
                    && self.stations.contains_key(&start.station),
                "invalid start",
                &start.id,
            )?;
            for stack in start
                .items
                .iter()
                .chain(start.survival_items.iter().flatten())
            {
                self.product(pack, stack)?;
            }
            self.starts.insert(start.id.clone(), start);
        }
        Ok(())
    }
}
