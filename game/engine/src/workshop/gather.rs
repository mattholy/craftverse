//! A block owner defines what breaks it. Other packs can supply compatible tools.
use super::*;
use crate::{
    physics::Shape,
    registry::{BlockDefinition, Model, Properties},
};
use std::num::NonZeroU8;

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields, default, rename_all = "camelCase")]
pub(super) struct Gathering {
    tool_kinds: Vec<StableId>,
    tools: Vec<Tool>,
    tables: Vec<Table>,
    harvest: Vec<Rule>,
    transforms: Vec<Transform>,
    covered: Vec<Covered>,
    cover_states: Vec<CoverState>,
    reactions: Vec<Reaction>,
    exchanges: Vec<Exchange>,
    absorbents: Vec<Absorbent>,
}
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Freezing {
    pub delay: u16,
    pub interval: u16,
    pub damage: u16,
    pub drag_milli: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cracking {
    pub interval: u16,
    #[serde(rename = "minInterval")]
    pub min_interval: Option<u16>,
    pub colors: [[u8; 3]; 3],
}
impl Cracking {
    pub fn delay(&self, roll: u64) -> u16 {
        let min = self.min_interval.unwrap_or(self.interval);
        min + (roll % u64::from(self.interval - min + 1)) as u16
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reaction {
    pub cracking: Option<Cracking>,
    #[serde(rename = "sideFreeze")]
    pub side_freeze: Option<StableId>,
    pub freeze: Option<Freezing>,
    pub block: StableId,
    pub next: Option<StableId>,
    pub waxed: Option<StableId>,
    pub wax: Option<StableId>,
    pub scraped: Option<StableId>,
    pub scraper: Option<StableId>,
    pub spread: Option<StableId>,
    pub fertilizer: Option<StableId>,
    pub fade: Option<StableId>,
    pub melt: Option<u8>,
    pub traction: Option<u16>,
    #[serde(default)]
    pub thaw: bool,
    #[serde(default)]
    pub evaporates: BTreeSet<StableId>,
    #[serde(default)]
    pub buds: Vec<StableId>,
    pub catalyst: Option<StableId>,
    pub dry: Option<StableId>,
    pub gas: Option<StableId>,
    pub vents: Option<[StableId; 2]>,
    pub tip: Option<NonZeroU8>,
    #[serde(default)]
    pub drips: Vec<[StableId; 3]>,
    #[serde(default)]
    pub hanging: bool,
    #[serde(default)]
    pub glow: bool,
}
impl Reaction {
    pub fn blocks(&self) -> impl Iterator<Item = &StableId> {
        std::iter::once(&self.block)
            .chain(self.side_freeze.iter())
            .chain(self.next.iter())
            .chain(self.waxed.iter())
            .chain(self.scraped.iter())
            .chain(self.spread.iter())
            .chain(self.fade.iter())
            .chain(self.buds.iter())
            .chain(self.dry.iter())
            .chain(self.drips.iter().flat_map(|[_, empty, full]| [empty, full]))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CoverState {
    block: StableId,
    property: String,
    covers: Vec<StableId>,
    color: [u8; 3],
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Covered {
    block: StableId,
    result: StableId,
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
    #[serde(default)]
    fortune: u8,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Transform {
    block: StableId,
    kind: StableId,
    result: StableId,
    wear: NonZeroU16,
    #[serde(default)]
    reset_state: bool,
    #[serde(default)]
    clear_above: bool,
    drop: Option<Stack>,
}
pub struct ToolChange<'a> {
    pub result: &'a StableId,
    pub reset_state: bool,
    pub wear: u16,
    pub clear_above: bool,
    pub drop: Option<&'a Stack>,
}

// A transformation cannot extend the collision volume into a player.
fn surface_height(b: &BlockDefinition) -> Option<u8> {
    if b.fall_delay.is_some() || b.collision != Shape::Full {
        return None;
    }
    match (b.model, b.geometry(&b.initial)) {
        (Model::Cube, Shape::Full) => Some(16),
        (Model::Elements, Shape::Boxes(parts)) => match parts.boxes() {
            [[0, 0, 0, 16, h, 16]] => Some(*h),
            _ => None,
        },
        _ => None,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(rename_all = "camelCase")]
pub struct Absorbent {
    pub dry: StableId,
    pub wet: StableId,
    pub radius: u8,
    pub capacity: u8,
    #[serde(default)]
    pub dry_in: BTreeSet<StableId>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Exchange {
    #[serde(default)]
    collect: bool,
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
    #[serde(default)]
    silk_only: bool,
    #[serde(default)]
    fortune: bool,
    scaled_drops: Option<String>,
    #[serde(default)]
    experience: [u8; 2],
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
    transforms: BTreeMap<StableId, BTreeMap<StableId, Transform>>,
    covered: BTreeMap<StableId, StableId>,
    cover_states: BTreeMap<StableId, CoverState>,
    reactions: BTreeMap<StableId, Reaction>,
    exchanges: BTreeMap<StableId, BTreeMap<StableId, Exchange>>,
    returns: BTreeMap<StableId, StableId>,
    collectible: BTreeSet<StableId>,
    absorbents: BTreeMap<StableId, Absorbent>,
    wet: BTreeMap<StableId, StableId>,
}

pub struct Harvest<'a> {
    pub world_drop: bool,
    pub missed_silk: bool,
    pub ticks: u16,
    pub wear: u16,
    pub experience: [u8; 2],
    scale: u16,
    fortune: u8,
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
        let scale = self.scale;
        let multiplier = (seed.rotate_left(29) % (u64::from(self.fortune) + 2)).max(1) as u16;
        table.into_iter().flat_map(|t| &t.drops).map(move |d| {
            let mut stack = d.stack.clone();
            if let Some(min) = d.min {
                let width = stack.count.get() - min.get() + 1;
                stack.count =
                    NonZeroU16::new(min.get() + (seed % u64::from(width)) as u16).unwrap();
            }
            if multiplier > 1 {
                stack.count = NonZeroU16::new(stack.count.get() * multiplier).unwrap();
            }
            if scale > 1 {
                stack.count = NonZeroU16::new(scale).unwrap();
            }
            stack
        })
    }
}

impl Workshop {
    pub fn absorbent(&self, id: &StableId) -> Option<&Absorbent> {
        self.gather.absorbents.get(id)
    }
    pub fn dry_on_placement(&self, id: &StableId, world: &StableId) -> Option<&StableId> {
        let dry = self.gather.wet.get(id)?;
        self.absorbent(dry)?.dry_in.contains(world).then_some(dry)
    }
    pub fn has_absorbents(&self) -> bool {
        !self.gather.absorbents.is_empty()
    }
    pub fn empty_container(&self, filled: &StableId) -> Option<&StableId> {
        self.gather.returns.get(filled)
    }
    pub fn collectible(&self, block: &StableId) -> bool {
        self.gather.collectible.contains(block)
    }
    pub fn targets_medium(&self, item: &StableId) -> bool {
        self.gather
            .exchanges
            .get(item)
            .is_some_and(|rules| rules.values().any(|r| r.result.is_none()))
    }
    pub fn exchange(
        &self,
        held: &Slot,
        block: &StableId,
    ) -> Option<(&StableId, Option<&StableId>, bool)> {
        let rule = self
            .gather
            .exchanges
            .get(&held.as_ref()?.item)?
            .get(block)?;
        Some((&rule.output, rule.result.as_ref(), rule.collect))
    }

    pub fn exchange_blocks(&self) -> impl Iterator<Item = (&StableId, Option<&StableId>, bool)> {
        self.gather
            .exchanges
            .values()
            .flat_map(|rules| rules.values())
            .map(|rule| (&rule.block, rule.result.as_ref(), rule.collect))
    }

    pub fn transform_blocks(&self) -> impl Iterator<Item = &StableId> {
        self.gather
            .transforms
            .values()
            .flat_map(|rules| rules.values())
            .flat_map(|r| [&r.block, &r.result])
            .chain(self.gather.absorbents.keys())
            .chain(self.gather.wet.keys())
            .chain(self.gather.cover_states.keys())
            .chain(self.gather.covered.iter().flat_map(|(a, b)| [a, b]))
    }

    pub fn cover_states(&self) -> impl Iterator<Item = (&StableId, &[StableId], [u8; 3])> {
        self.gather
            .cover_states
            .values()
            .map(|r| (&r.block, r.covers.as_slice(), r.color))
    }

    pub fn reaction(&self, id: &StableId) -> Option<&Reaction> {
        self.gather.reactions.get(id)
    }
    pub fn reactions(&self) -> impl Iterator<Item = &Reaction> {
        self.gather.reactions.values()
    }
    pub fn matches_tool(&self, held: &Slot, kind: &StableId) -> bool {
        held.as_ref()
            .and_then(|s| self.gather.tools.get(&s.item))
            .is_some_and(|t| &t.kind == kind)
    }
    pub fn covered_result(&self, block: &StableId) -> Option<&StableId> {
        self.gather.covered.get(block)
    }

    pub fn transform(&self, state: &StateRef, held: &Slot) -> Option<ToolChange<'_>> {
        let tool = self.gather.tools.get(&held.as_ref()?.item)?;
        let rule = self.gather.transforms.get(&state.id)?.get(&tool.kind)?;
        Some(ToolChange {
            result: &rule.result,
            reset_state: rule.reset_state,
            wear: rule.wear.get(),
            clear_above: rule.clear_above,
            drop: rule.drop.as_ref(),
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
        let silk = matching.is_some_and(|t| t.silk_touch) && rule.silk_table.is_some();
        let table = table.filter(|_| !rule.silk_only || silk);
        let scale = rule
            .scaled_drops
            .as_ref()
            .and_then(|k| state.properties.get(k))
            .and_then(|s| s.parse::<u16>().ok())
            .unwrap_or(1);
        Some(Harvest {
            experience: if natural && table.is_some() && !silk {
                rule.experience
            } else {
                [0; 2]
            },
            fortune: if rule.fortune && !silk {
                matching.map_or(0, |t| t.fortune)
            } else {
                0
            },
            scale,
            world_drop: rule.world_drop,
            missed_silk: rule.silk_only && !matching.is_some_and(|t| t.silk_touch),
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
                t.fortune <= 3
                    && !(t.silk_touch && t.fortune > 0)
                    && kind(&t.kind)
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
        let block = |id: &StableId| registry.block(id.as_str())?.definition.as_ref();
        let mut side_targets = Vec::new();
        for r in data.reactions {
            if let Some(target) = &r.side_freeze {
                side_targets.push(target.clone());
            }
            for id in r.blocks() {
                definition(pack, id, "block")?;
            }
            let valid = block(&r.block).is_some_and(|a| {
                let same = |id: &StableId| {
                    block(id).is_some_and(|b| {
                        a.model == b.model
                            && a.collision == b.collision
                            && a.states().keys().eq(b.states().keys())
                            && a.states()
                                .keys()
                                .all(|props| a.geometry(props) == b.geometry(props))
                    })
                };
                let plain = |id: &StableId| {
                    visible(pack, id) && self.items.get(id).is_some_and(|t| t.durability.is_none())
                };
                !self.gather.reactions.contains_key(&r.block)
                    && r.blocks().all(|id| {
                        block(id)
                            .is_some_and(|b| b.fall_delay.is_none() && b.wall_variant.is_none())
                    })
                    && r.side_freeze.as_ref().is_none_or(|id| {
                        id != &r.block
                            && a.model == Model::Cube
                            && surface_height(a) == Some(16)
                            && a.states().len() == 1
                    })
                    && r.cracking.as_ref().is_none_or(|c| {
                        (1..=600).contains(&c.interval)
                            && c.min_interval
                                .is_none_or(|n| r.thaw && (1..=c.interval).contains(&n))
                            && a.model == Model::Cube
                            && surface_height(a) == Some(16)
                            && a.initial.get("age").is_some_and(|v| v == "0")
                            && a.states().len() == 4
                            && (0..4).all(|age| {
                                a.states().contains_key(&Properties::from([(
                                    "age".into(),
                                    age.to_string(),
                                )]))
                            })
                            && r.next.is_none()
                            && r.spread.is_none()
                            && r.fade.is_none()
                            && r.dry.is_none()
                            && r.buds.is_empty()
                    })
                    && r.freeze.is_none_or(|cold| {
                        a.model == Model::Cube
                            && a.collision == Shape::Empty
                            && a.medium.is_none()
                            && a.states().len() == 1
                            && (1..=3600).contains(&cold.delay)
                            && (1..=600).contains(&cold.interval)
                            && (1..=20).contains(&cold.damage)
                            && (1..=10000).contains(&cold.drag_milli)
                    })
                    && r.tip
                        .is_none_or(|_| a.model == Model::Cross && a.collision == Shape::Empty)
                    && r.vents.as_ref().is_none_or(|ids| {
                        r.gas.is_some()
                            && ids
                                .iter()
                                .all(|id| visible(pack, id) && block(id).is_some())
                    })
                    && r.drips.len() <= 8
                    && r.drips.iter().all(|[fluid, empty, filled]| {
                        r.tip.is_some()
                            && visible(pack, fluid)
                            && block(fluid).is_some()
                            && block(empty).zip(block(filled)).is_some_and(|(e, f)| {
                                e.geometry(&e.initial) == f.geometry(&f.initial)
                            })
                    })
                    && r.gas
                        .as_ref()
                        .is_none_or(|id| visible(pack, id) && block(id).is_some())
                    && (!r.glow
                        || (a.model == Model::Cube
                            && a.initial.get("lit").is_some_and(|v| v == "false")
                            && a.states().len() == 2
                            && a.states()
                                .keys()
                                .any(|p| p.get("lit").is_some_and(|v| v == "true"))))
                    && r.next.as_ref().is_none_or(same)
                    && r.waxed.as_ref().is_none_or(same)
                    && r.wax.as_ref().is_none_or(plain)
                    && r.waxed.is_some() == r.wax.is_some()
                    && r.scraped.as_ref().is_none_or(same)
                    && r.scraper.as_ref().is_none_or(kind)
                    && r.scraped.is_some() == r.scraper.is_some()
                    && r.fertilizer.as_ref().is_none_or(plain)
                    && r.spread.iter().chain(r.fade.iter()).all(|id| {
                        surface_height(a) == Some(16)
                            && block(id).and_then(surface_height) == Some(16)
                    })
                    && r.traction.is_none_or(|n| {
                        (1..=1000).contains(&n)
                            && a.model == Model::Cube
                            && surface_height(a) == Some(16)
                    })
                    && r.evaporates
                        .iter()
                        .all(|id| r.thaw && id.kind() == "world" && visible(pack, id))
                    && (!r.thaw
                        || (r.melt.is_some()
                            && a.model == Model::Cube
                            && surface_height(a) == Some(16)
                            && (a.states().len() == 1 || r.cracking.is_some())
                            && r.next.is_none()
                            && !r.glow))
                    && r.melt.is_none_or(|n| {
                        (1..=15).contains(&n) && (r.thaw || a.model == Model::Elements)
                    })
                    && r.buds.len() <= 8
                    && r.buds
                        .iter()
                        .all(|id| block(id).is_some_and(|b| b.collision == Shape::Empty))
                    && r.catalyst.is_some() == r.dry.is_some()
                    && r.catalyst
                        .as_ref()
                        .is_none_or(|id| visible(pack, id) && block(id).is_some())
                    && r.dry.as_ref().is_none_or(|id| {
                        surface_height(a).is_some()
                            && block(id).and_then(surface_height) == Some(16)
                    })
            });
            require(valid, "invalid material reaction", &r.block)?;
            self.gather.reactions.insert(r.block.clone(), r);
        }
        for target in side_targets {
            require(
                self.reaction(&target)
                    .is_some_and(|r| r.cracking.is_some() && !r.thaw),
                "invalid side freeze target",
                &target,
            )?;
        }
        for r in data.cover_states {
            definition(pack, &r.block, "block")?;
            let mut seen = BTreeSet::new();
            let valid = block(&r.block).is_some_and(|b| {
                let active = Properties::from([(r.property.clone(), "true".into())]);
                b.model == Model::Cube
                    && surface_height(b) == Some(16)
                    && b.initial.len() == 1
                    && b.initial.get(&r.property).is_some_and(|v| v == "false")
                    && b.states().len() == 2
                    && b.states().get(&active) == b.states().get(&b.initial)
            });
            require(
                valid
                    && !self.gather.cover_states.contains_key(&r.block)
                    && !r.covers.is_empty()
                    && r.covers
                        .iter()
                        .all(|id| visible(pack, id) && block(id).is_some() && seen.insert(id)),
                "invalid cover state",
                &r.block,
            )?;
            self.gather.cover_states.insert(r.block.clone(), r);
        }
        for r in data.covered {
            definition(pack, &r.block, "block")?;
            definition(pack, &r.result, "block")?;
            require(
                !self.gather.covered.contains_key(&r.block)
                    && block(&r.block)
                        .and_then(surface_height)
                        .is_some_and(|h| h < 16)
                    && block(&r.result)
                        .is_some_and(|b| b.model == Model::Cube && surface_height(b) == Some(16)),
                "invalid cover conversion",
                &r.block,
            )?;
            self.gather.covered.insert(r.block, r.result);
        }
        for r in data.transforms {
            definition(pack, &r.block, "block")?;
            definition(pack, &r.result, "block")?;
            if let Some(stack) = &r.drop {
                self.product(pack, stack)?;
            }
            let compatible = block(&r.block).zip(block(&r.result)).is_some_and(|(a, b)| {
                if r.reset_state {
                    surface_height(a)
                        .zip(surface_height(b))
                        .is_some_and(|(from, to)| to <= from)
                } else {
                    [a, b]
                        .iter()
                        .all(|d| d.model == Model::Cube && d.collision == Shape::Full)
                        && a.states()
                            .keys()
                            .all(|props| b.states().contains_key(props))
                }
            });
            let rules = self.gather.transforms.entry(r.block.clone()).or_default();
            require(
                r.block != r.result && kind(&r.kind) && compatible && !rules.contains_key(&r.kind),
                "invalid transform",
                &r.block,
            )?;
            rules.insert(r.kind.clone(), r);
        }
        for r in data.absorbents {
            for id in [&r.dry, &r.wet] {
                definition(pack, id, "block")?;
                require(
                    !self.gather.absorbents.contains_key(id)
                        && !self.gather.wet.contains_key(id)
                        && block(id).is_some_and(|b| {
                            b.model == Model::Cube
                                && b.states().len() == 1
                                && surface_height(b) == Some(16)
                        }),
                    "invalid absorbent block",
                    id,
                )?;
            }
            require(
                r.dry != r.wet
                    && (1..=7).contains(&r.radius)
                    && (1..=64).contains(&r.capacity)
                    && r.dry_in
                        .iter()
                        .all(|id| id.kind() == "world" && visible(pack, id)),
                "invalid absorbent rule",
                &r.dry,
            )?;
            self.gather.wet.insert(r.wet.clone(), r.dry.clone());
            self.gather.absorbents.insert(r.dry.clone(), r);
        }
        for r in data.exchanges {
            definition(pack, &r.item, "item")?;
            let plain = |id: &StableId| {
                visible(pack, id) && self.items.get(id).is_some_and(|v| v.durability.is_none())
            };
            let valid = if r.collect {
                definition(pack, &r.block, "block")?;
                definition(pack, &r.output, "item")?;
                r.result.is_none()
                    && self.items.get(&r.item).is_some_and(|i| i.places.is_none())
                    && self.items.get(&r.output).is_some_and(|i| {
                        i.limit.get() == 1 && i.places.as_ref().is_some_and(|p| p.id == r.block)
                    })
                    && block(&r.block).is_some_and(|b| {
                        b.model == Model::Cube && b.fall_delay.is_none() && b.states().len() == 1
                    })
                    && !self.gather.returns.contains_key(&r.output)
            } else if let Some(result) = &r.result {
                definition(pack, &r.block, "block")?;
                definition(pack, result, "block")?;
                result != &r.block
                    && block(result)
                        .is_some_and(|b| surface_height(b).is_some() && b.states().len() == 1)
                    && block(&r.block)
                        .is_some_and(|b| b.model == Model::Cube && surface_height(b).is_some())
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
            if r.collect {
                self.gather.returns.insert(r.output.clone(), r.item.clone());
                self.gather.collectible.insert(r.block.clone());
            }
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
                    && (!r.fortune
                        || (r.natural.is_none()
                            && r.chance_table.is_none()
                            && r.state_table.is_none()
                            && r.scaled_drops.is_none()
                            && self.gather.tables.get(&r.table).is_some_and(|t| {
                                t.drops.iter().all(|d| {
                                    d.stack.count.get() <= self.items[&d.stack.item].limit.get() / 4
                                })
                            })))
                    && r.experience[0] <= r.experience[1]
                    && r.scaled_drops.as_ref().is_none_or(|key| {
                        key == "layers"
                            && block(&r.block).is_some_and(|d| {
                                d.model == Model::Elements && d.initial.contains_key(key)
                            })
                            && std::iter::once(&r.table)
                                .chain(r.silk_table.iter())
                                .all(|id| {
                                    self.gather.tables.get(id).is_some_and(|t| {
                                        t.drops.iter().all(|d| {
                                            d.stack.count.get() == 1
                                                && self.items[&d.stack.item].limit.get() >= 8
                                        })
                                    })
                                })
                            && r.natural.is_none()
                            && r.state_table.is_none()
                            && r.chance_table.is_none()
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
