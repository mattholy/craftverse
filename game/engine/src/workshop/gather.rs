//! A block owner defines what breaks it. Other packs can supply compatible tools.
use super::*;
use std::num::NonZeroU8;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default, rename_all = "camelCase")]
pub(super) struct Gathering {
    tool_kinds: Vec<StableId>,
    tools: Vec<Tool>,
    tables: Vec<Table>,
    harvest: Vec<Rule>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    item: StableId,
    kind: StableId,
    level: NonZeroU8,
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
#[serde(deny_unknown_fields)]
struct Rule {
    block: StableId,
    #[serde(default, rename = "worldDrop")]
    world_drop: bool,
    ticks: NonZeroU16,
    kind: Option<StableId>,
    #[serde(default)]
    level: u8,
    wear: Option<NonZeroU16>,
    table: StableId,
    natural: Option<StableId>,
}

#[derive(Default)]
pub(super) struct GatheringBook {
    kinds: BTreeSet<StableId>,
    tools: BTreeMap<StableId, Tool>,
    tables: BTreeMap<StableId, Table>,
    rules: BTreeMap<StableId, Rule>,
}

pub struct Harvest<'a> {
    pub world_drop: bool,
    pub ticks: u16,
    pub wear: u16,
    table: &'a Table,
}
impl Harvest<'_> {
    pub fn drops(&self, position: [i64; 3]) -> impl Iterator<Item = Stack> {
        let seed = position.into_iter().fold(0u64, |s, v| {
            s.rotate_left(19) ^ (v as u64).wrapping_mul(0x9e3779b97f4a7c15)
        });
        self.table.drops.iter().map(move |d| {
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
    pub fn harvest(&self, id: &StableId, held: &Slot, natural: bool) -> Option<Harvest<'_>> {
        let book = &self.gather;
        let rule = book.rules.get(id)?;
        let level = held
            .as_ref()
            .and_then(|s| book.tools.get(&s.item))
            .filter(|t| Some(&t.kind) == rule.kind.as_ref())
            .map_or(0, |t| t.level.get());
        if level < rule.level {
            return None;
        }
        let table = if natural {
            rule.natural.as_ref().unwrap_or(&rule.table)
        } else {
            &rule.table
        };
        Some(Harvest {
            world_drop: rule.world_drop,
            ticks: rule.ticks.get().div_ceil(1 + u16::from(level)),
            wear: if level == 0 {
                0
            } else {
                rule.wear.map_or(1, NonZeroU16::get)
            },
            table: &book.tables[table],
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
                        .is_some_and(|b| b.definition.is_some())
                    && table(&r.table)
                    && r.natural.as_ref().is_none_or(table)
                    && r.kind
                        .as_ref()
                        .map_or(r.level == 0 && r.wear.is_none(), kind),
                "invalid harvest",
                &r.block,
            )?;
            self.gather.rules.insert(r.block.clone(), r);
        }
        Ok(())
    }
}
