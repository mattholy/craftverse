//! A block owner defines what breaks it. Other packs can supply compatible tools.
use super::*;
use crate::registry::Properties;
use std::num::NonZeroU8;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default, rename_all = "camelCase")]
pub(super) struct Gathering {
    tool_kinds: Vec<StableId>,
    tools: Vec<Tool>,
    tables: Vec<Table>,
    harvest: Vec<Rule>,
    transforms: Vec<Transform>,
    exchanges: Vec<Exchange>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Tool {
    item: StableId,
    kind: StableId,
    level: NonZeroU8,
    speed: Option<NonZeroU8>,
    #[serde(default)]
    wear_on_mismatch: bool,
    #[serde(default)]
    silk_touch: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transform {
    block: StableId,
    kind: StableId,
    result: StableId,
    wear: NonZeroU16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    item: StableId,
    block: StableId,
    output: StableId,
    result: Option<StableId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Table {
    id: StableId,
    drops: Vec<Yield>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Yield {
    stack: Stack,
    min: Option<NonZeroU16>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Rule {
    block: StableId,
    #[serde(default)]
    world_drop: bool,
    ticks: NonZeroU16,
    unqualified_ticks: Option<NonZeroU16>,
    tick_steps: Option<NonZeroU8>,
    kind: Option<StableId>,
    #[serde(default)]
    level: u8,
    wear: Option<u16>,
    table: StableId,
    natural: Option<StableId>,
    silk_table: Option<StableId>,
    state_table: Option<StateTable>,
    chance_table: Option<ChanceTable>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChanceTable {
    percent: NonZeroU8,
    table: StableId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateTable {
    #[serde(deserialize_with = "crate::registry::properties")]
    when: Properties,
    table: StableId,
}

impl StateTable {
    fn matches(&self, properties: &Properties) -> bool {
        self.when
            .iter()
            .all(|(key, value)| properties.get(key) == Some(value))
    }
}

impl Rule {
    fn steps(&self) -> u16 {
        self.tick_steps.map_or(1, |n| u16::from(n.get()))
    }

    fn valid_timing(&self) -> bool {
        let max = u16::MAX / self.steps();
        self.ticks.get() <= max
            && self
                .unqualified_ticks
                .is_none_or(|n| self.level > 0 && n.get() <= max)
    }
}

#[derive(Default)]
pub(super) struct GatheringBook {
    kinds: BTreeSet<StableId>,
    tools: BTreeMap<StableId, Tool>,
    tables: BTreeMap<StableId, Table>,
    rules: BTreeMap<StableId, Rule>,
    transforms: BTreeMap<StableId, Transform>,
    exchanges: BTreeMap<StableId, BTreeMap<StableId, Exchange>>,
}

pub struct Harvest<'a> {
    pub world_drop: bool,
    pub ticks: u16,
    pub wear: u16,
    table: Option<&'a Table>,
    chance: Option<(NonZeroU8, &'a Table)>,
}
impl Harvest<'_> {
    pub fn qualified(&self) -> bool {
        self.table.is_some()
    }

    /// Roll once in 0..100 only if no higher-priority table was selected.
    pub fn drops(
        &self,
        position: [i64; 3],
        roll: impl FnOnce() -> u8,
    ) -> impl Iterator<Item = Stack> {
        let table = match self.chance {
            Some((percent, alternate)) if roll() < percent.get() => Some(alternate),
            _ => self.table,
        };
        let seed = position.into_iter().fold(0u64, |s, v| {
            s.rotate_left(19) ^ (v as u64).wrapping_mul(0x9e3779b97f4a7c15)
        });
        table.into_iter().flat_map(|t| &t.drops).map(move |d| {
            let mut stack = d.stack.clone();
            if let Some(min) = d.min {
                let width = stack.count.get() - min.get() + 1;
                stack.count =
                    NonZeroU16::new(min.get() + (seed % u64::from(width)) as u16).unwrap();
            }
            stack
        })
    }
}

impl Workshop {
    pub fn exchange(
        &self,
        held: &Slot,
        block: &StableId,
    ) -> Option<(&StableId, Option<&StableId>)> {
        let rule = self
            .gather
            .exchanges
            .get(&held.as_ref()?.item)?
            .get(block)?;
        Some((&rule.output, rule.result.as_ref()))
    }

    pub fn exchange_blocks(&self) -> impl Iterator<Item = (&StableId, Option<&StableId>)> {
        self.gather
            .exchanges
            .values()
            .flat_map(|rules| rules.values())
            .map(|rule| (&rule.block, rule.result.as_ref()))
    }

    pub fn transform_blocks(&self) -> impl Iterator<Item = &StableId> {
        self.gather
            .transforms
            .values()
            .flat_map(|r| [&r.block, &r.result])
    }

    pub fn transform(&self, state: &StateRef, held: &Slot) -> Option<(StateRef, u16)> {
        let rule = self.gather.transforms.get(&state.id)?;
        let tool = self.gather.tools.get(&held.as_ref()?.item)?;
        (tool.kind == rule.kind).then(|| {
            (
                StateRef {
                    id: rule.result.clone(),
                    properties: state.properties.clone(),
                },
                rule.wear.get(),
            )
        })
    }

    pub fn harvest(&self, state: &StateRef, held: &Slot, natural: bool) -> Option<Harvest<'_>> {
        let book = &self.gather;
        let rule = book.rules.get(&state.id)?;
        let tool = held.as_ref().and_then(|s| book.tools.get(&s.item));
        let matching = tool.filter(|t| Some(&t.kind) == rule.kind.as_ref());
        let speed = matching.map_or(1, |t| {
            t.speed
                .map_or(1 + u16::from(t.level.get()), |n| u16::from(n.get()))
        });
        // A tool can be fast enough to break a block without qualifying for
        // its loot. No unqualified duration means the block stays protected.
        let (base, table, chance) = if matching.map_or(0, |t| t.level.get()) < rule.level {
            (rule.unqualified_ticks?, None, None)
        } else {
            let preferred = rule
                .silk_table
                .as_ref()
                .filter(|_| matching.is_some_and(|t| t.silk_touch))
                .or_else(|| rule.natural.as_ref().filter(|_| natural))
                .or_else(|| {
                    rule.state_table
                        .as_ref()
                        .filter(|branch| branch.matches(&state.properties))
                        .map(|branch| &branch.table)
                });
            let chance = rule
                .chance_table
                .as_ref()
                .filter(|_| preferred.is_none())
                .map(|c| (c.percent, &book.tables[&c.table]));
            (
                rule.ticks,
                Some(&book.tables[preferred.unwrap_or(&rule.table)]),
                chance,
            )
        };
        Some(Harvest {
            world_drop: rule.world_drop,
            ticks: base.get().div_ceil(speed) * rule.steps(),
            wear: if matching.is_some() || tool.is_some_and(|t| t.wear_on_mismatch) {
                rule.wear.unwrap_or(1)
            } else {
                0
            },
            table,
            chance,
        })
    }

    pub(super) fn add_gathering(
        &mut self,
        pack: &Manifest,
        registry: &Registry,
        data: Gathering,
    ) -> Result<(), String> {
        for id in data.tool_kinds {
            definition(pack, &id, "tool_kind")?;
            require(
                self.gather.kinds.insert(id.clone()),
                "invalid tool kind",
                &id,
            )?;
        }
        let kind = |id: &StableId| visible(pack, id) && self.gather.kinds.contains(id);
        for t in data.tools {
            definition(pack, &t.item, "item")?;
            require(
                kind(&t.kind)
                    && !self.gather.tools.contains_key(&t.item)
                    && self
                        .items
                        .get(&t.item)
                        .is_some_and(|i| i.durability.is_some()),
                "invalid tool",
                &t.item,
            )?;
            self.gather.tools.insert(t.item.clone(), t);
        }
        let solid = |id: &StableId| {
            let d = registry.block(id.as_str())?.definition.as_ref()?;
            (d.model == crate::registry::Model::Cube && d.collision == crate::physics::Shape::Full)
                .then_some(d)
        };
        for r in data.transforms {
            definition(pack, &r.block, "block")?;
            definition(pack, &r.result, "block")?;
            require(
                r.block != r.result
                    && kind(&r.kind)
                    && !self.gather.transforms.contains_key(&r.block)
                    && solid(&r.block).zip(solid(&r.result)).is_some_and(|(a, b)| {
                        a.states()
                            .keys()
                            .all(|props| b.states().contains_key(props))
                    }),
                "invalid transform",
                &r.block,
            )?;
            self.gather.transforms.insert(r.block.clone(), r);
        }
        for r in data.exchanges {
            use crate::{physics::Shape, registry::Model};
            definition(pack, &r.item, "item")?;
            let plain = |id: &StableId| {
                visible(pack, id) && self.items.get(id).is_some_and(|v| v.durability.is_none())
            };
            let block = |id: &StableId| registry.block(id.as_str())?.definition.as_ref();
            let valid = if let Some(result) = &r.result {
                definition(pack, &r.block, "block")?;
                definition(pack, result, "block")?;
                // Only reduce a full cell. A conversion must not grow into an actor.
                let safe_result = block(result).is_some_and(|b| {
                    let shape = match (b.model, b.geometry(&b.initial)) {
                        (Model::Cube, Shape::Full) => true,
                        (Model::Elements, Shape::Boxes(parts)) => {
                            matches!(parts.boxes(), [[0, 0, 0, 16, _, 16]])
                        }
                        _ => false,
                    };
                    shape
                        && b.fall_delay.is_none()
                        && b.collision == Shape::Full
                        && b.states().len() == 1
                });
                result != &r.block
                    && safe_result
                    && solid(&r.block).is_some_and(|b| b.fall_delay.is_none())
            } else {
                visible(pack, &r.block)
                    && block(&r.block).is_some_and(|b| {
                        b.model == Model::Cube
                            && b.collision == Shape::Empty
                            && b.states().len() == 1
                    })
            };
            require(
                valid && r.item != r.output && plain(&r.item) && plain(&r.output),
                "invalid exchange",
                &r.item,
            )?;
            let rules = self.gather.exchanges.entry(r.item.clone()).or_default();
            require(
                !rules.contains_key(&r.block),
                "duplicate exchange",
                &r.block,
            )?;
            rules.insert(r.block.clone(), r);
        }
        for t in data.tables {
            definition(pack, &t.id, "loot_table")?;
            require(
                !self.gather.tables.contains_key(&t.id) && (1..=16).contains(&t.drops.len()),
                "invalid table",
                &t.id,
            )?;
            for d in &t.drops {
                self.product(pack, &d.stack)?;
                require(
                    d.min.is_none_or(|min| min <= d.stack.count),
                    "invalid range",
                    &t.id,
                )?;
            }
            self.gather.tables.insert(t.id.clone(), t);
        }
        let table = |id: &StableId| visible(pack, id) && self.gather.tables.contains_key(id);
        for r in data.harvest {
            definition(pack, &r.block, "block")?;
            require(
                !self.gather.rules.contains_key(&r.block)
                    && registry
                        .block(r.block.as_str())
                        .and_then(|b| b.definition.as_ref())
                        .is_some_and(|def| {
                            r.state_table.as_ref().is_none_or(|branch| {
                                !branch.when.is_empty()
                                    && table(&branch.table)
                                    && def.states().keys().any(|props| branch.matches(props))
                            })
                        })
                    && table(&r.table)
                    && r.natural.as_ref().is_none_or(table)
                    && r.silk_table
                        .as_ref()
                        .is_none_or(|id| r.kind.is_some() && table(id))
                    && r.chance_table
                        .as_ref()
                        .is_none_or(|c| c.percent.get() < 100 && table(&c.table))
                    && r.valid_timing()
                    && r.kind
                        .as_ref()
                        .map_or(r.level == 0 && r.wear.unwrap_or(0) == 0, kind),
                "invalid harvest",
                &r.block,
            )?;
            self.gather.rules.insert(r.block.clone(), r);
        }
        Ok(())
    }
}
