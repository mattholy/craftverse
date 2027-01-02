//! Finite authored states. Saved values use named properties, never row numbers.
use super::{Brightness, Facing, Palette, RuntimeId, Slot, StableId, valid_name};
use crate::physics::{Part, Parts, Shape};
use serde::{Deserialize, Deserializer, Serialize, de};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    Cube,
    Slab,
    Stairs,
    Fence,
    Wall,
    Pane,
    Gate,
    Door,
    #[serde(rename = "signal_door")]
    SignalDoor,
    Elements,
    Cross,
}

/// Queues draw in declaration order, independent of collision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaterialQueue {
    Opaque,
    Cutout,
    Translucent,
}

impl MaterialQueue {
    pub const ALL: [Self; 3] = [Self::Opaque, Self::Cutout, Self::Translucent];
}

pub type Properties = BTreeMap<String, String>;

// JSON Schema requires objects and string enums. Serde would otherwise also
// accept positional arrays for structs and e.g. {"cube": null} for "cube".
pub(super) struct Object<T>(pub T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Read<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> de::Visitor<'de> for Read<T> {
            type Value = Object<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<M: de::MapAccess<'de>>(self, map: M) -> Result<Self::Value, M::Error> {
                T::deserialize(de::value::MapAccessDeserializer::new(map)).map(Object)
            }
        }
        d.deserialize_map(Read(std::marker::PhantomData))
    }
}

fn token<'de, T: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<T, D::Error> {
    T::deserialize(de::value::StringDeserializer::new(String::deserialize(d)?))
}

pub(crate) fn properties<'de, D: Deserializer<'de>>(d: D) -> Result<Properties, D::Error> {
    struct Read;
    impl<'de> de::Visitor<'de> for Read {
        type Value = Properties;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a block property map")
        }

        fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<Properties, M::Error> {
            let mut out = Properties::new();
            while let Some((key, value)) = map.next_entry::<String, String>()? {
                if out.len() >= 8
                    || key.len() > 32
                    || !valid_name(&key)
                    || value.is_empty()
                    || value.len() > 32
                    || !value
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
                {
                    return Err(de::Error::custom("invalid block property"));
                }
                if key == "facing" {
                    Facing::deserialize(de::value::StrDeserializer::<M::Error>::new(&value))?;
                }
                if out.insert(key, value).is_some() {
                    return Err(de::Error::custom("duplicate block property"));
                }
            }
            Ok(out)
        }
    }
    d.deserialize_map(Read)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StateRef {
    #[serde(deserialize_with = "block_id")]
    pub id: StableId,
    #[serde(deserialize_with = "properties")]
    pub properties: Properties,
}

fn block_id<'de, D: Deserializer<'de>>(d: D) -> Result<StableId, D::Error> {
    StableId::deserialize(d)?
        .require("block")
        .map_err(de::Error::custom)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    #[serde(deserialize_with = "properties")]
    properties: Properties,
    brightness: Brightness,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Collision {
    Full,
    Empty,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Medium {
    pub drag_milli: u16,
    pub living: u16,
    pub object: u16,
}

fn medium<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Medium>, D::Error> {
    let Object(m) = Object::<Medium>::deserialize(d)?;
    if !(1..=10000).contains(&m.drag_milli) || m.living > 2000 || m.object > 2000 {
        return Err(de::Error::custom("invalid medium"));
    }
    Ok(Some(m))
}

fn movement<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    let percent = u8::deserialize(d)?;
    if !(1..=100).contains(&percent) {
        return Err(de::Error::custom("invalid movement percentage"));
    }
    Ok(Some(percent))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    #[serde(default, rename = "fallDelay", deserialize_with = "fall_delay")]
    fall_delay: Option<u8>,
    #[serde(default, rename = "wallVariant", deserialize_with = "wall_variant")]
    wall_variant: Option<StableId>,
    #[serde(default, rename = "fenceGroup", deserialize_with = "fence_group")]
    fence_group: Option<StableId>,
    #[serde(
        default,
        rename = "noFenceSupport",
        deserialize_with = "no_fence_support"
    )]
    no_fence_support: Option<bool>,
    #[serde(default, deserialize_with = "medium")]
    medium: Option<Medium>,
    #[serde(default, rename = "movePercent", deserialize_with = "movement")]
    move_percent: Option<u8>,
    #[serde(deserialize_with = "token")]
    model: Model,
    #[serde(default, deserialize_with = "elements")]
    elements: Option<Parts>,
    color: [u8; 3],
    #[serde(deserialize_with = "token")]
    queue: MaterialQueue,
    #[serde(deserialize_with = "token")]
    collision: Collision,
    #[serde(deserialize_with = "properties")]
    initial: Properties,
    #[serde(deserialize_with = "rows")]
    states: BTreeMap<Properties, Brightness>,
}

fn rows<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<Properties, Brightness>, D::Error> {
    struct Read;
    impl<'de> de::Visitor<'de> for Read {
        type Value = BTreeMap<Properties, Brightness>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("1 to 256 block states")
        }
        fn visit_seq<S: de::SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
            let mut states = BTreeMap::new();
            while let Some(Object(row)) = seq.next_element::<Object<Row>>()? {
                if states.len() == 256 {
                    return Err(de::Error::custom("too many block states"));
                }
                if states.insert(row.properties, row.brightness).is_some() {
                    return Err(de::Error::custom("ambiguous block state"));
                }
            }
            Ok(states)
        }
    }
    d.deserialize_seq(Read)
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Definition")]
pub struct BlockDefinition {
    pub fall_delay: Option<u8>,
    pub wall_variant: Option<StableId>,
    pub fence_group: Option<StableId>,
    pub no_fence_support: bool,
    pub model: Model,
    elements: Parts,
    pub color: [u8; 3],
    pub queue: MaterialQueue,
    pub collision: Shape,
    pub medium: Option<Medium>,
    pub move_percent: Option<u8>,
    pub initial: Properties,
    states: BTreeMap<Properties, Brightness>,
}

fn wall_variant<'de, D: Deserializer<'de>>(de: D) -> Result<Option<StableId>, D::Error> {
    StableId::deserialize(de)?
        .require("block")
        .map(Some)
        .map_err(de::Error::custom)
}

fn fence_group<'de, D: Deserializer<'de>>(de: D) -> Result<Option<StableId>, D::Error> {
    let group = StableId::deserialize(de)?
        .require("fence_group")
        .map_err(de::Error::custom)?;
    if group.name().len() > 64 {
        return Err(de::Error::custom("invalid fence group name"));
    }
    Ok(Some(group))
}

fn fall_delay<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u8>, D::Error> {
    std::num::NonZeroU8::deserialize(d).map(|n| Some(n.get()))
}

fn no_fence_support<'de, D: Deserializer<'de>>(de: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(de).map(Some)
}

fn elements<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Parts>, D::Error> {
    Parts::checked(&Vec::<Part>::deserialize(de)?)
        .map(Some)
        .ok_or_else(|| de::Error::custom("invalid elements"))
}

impl TryFrom<Definition> for BlockDefinition {
    type Error = &'static str;

    fn try_from(raw: Definition) -> Result<Self, Self::Error> {
        if matches!(raw.collision, Collision::Full)
            && (raw.medium.is_some() || raw.move_percent.is_some())
        {
            return Err("movement modifiers require empty collision");
        }
        if raw.fall_delay.is_some()
            && (raw.model != Model::Cube || !matches!(raw.collision, Collision::Full))
        {
            return Err("falling blocks require a solid cube");
        }
        if (raw.fence_group.is_some() && raw.model != Model::Fence)
            || (raw.no_fence_support.is_some() && raw.model != Model::Cube)
        {
            return Err("invalid fence connection model");
        }
        if raw.wall_variant.is_some()
            && (raw.model != Model::Elements
                || !matches!(raw.collision, Collision::Empty)
                || !raw.initial.is_empty())
        {
            return Err("wall variant needs stateless non-solid elements");
        }
        let switchable = raw.model == Model::Gate
            && (raw.initial.contains_key("open") || raw.initial.contains_key("powered"));
        if switchable
            && (!matches!(raw.collision, Collision::Full)
                || ["open", "powered"]
                    .iter()
                    .any(|&k| raw.initial.get(k).is_none_or(|v| v != "false")))
        {
            return Err("gate must start closed and unpowered");
        }
        let door = matches!(raw.model, Model::Door | Model::SignalDoor);
        if door
            && (!matches!(raw.collision, Collision::Full)
                || raw.initial.len() != 5
                || raw.initial.get("half").is_none_or(|s| s != "lower")
                || ["open", "powered"]
                    .iter()
                    .any(|&k| raw.initial.get(k).is_none_or(|v| v != "false")))
        {
            return Err("door must start lower, closed and unpowered");
        }
        let states = raw.states;
        if states
            .keys()
            .any(|properties| !properties.keys().eq(raw.initial.keys()))
        {
            return Err("inconsistent property keys");
        }
        if !states.contains_key(&raw.initial) {
            return Err("initial state is not declared");
        }
        let elements = match (raw.model, raw.elements) {
            (Model::Elements, Some(parts)) => parts,
            (Model::Elements, None) => return Err("missing elements"),
            (_, None) => Parts::default(),
            _ => return Err("unexpected elements"),
        };
        for props in states.keys() {
            let require = |key: &str, allowed: &[&str]| {
                props
                    .get(key)
                    .is_some_and(|s| allowed.contains(&s.as_str()))
                    && allowed.iter().all(|&s| {
                        let mut other = props.clone();
                        other.insert(key.into(), s.into());
                        states.contains_key(&other)
                    })
            };
            if (raw.model == Model::Elements
                && props.contains_key("layers")
                && (raw.initial.get("layers").map(String::as_str) != Some("1")
                    || !require("layers", &["1", "2", "3", "4", "5", "6", "7", "8"])))
                || (door
                    && (!require("half", &["lower", "upper"])
                        || !require("hinge", &["left", "right"])))
                || ((switchable || door)
                    && (!require("open", &["false", "true"])
                        || !require("powered", &["false", "true"])))
                || (raw.model == Model::Slab && !require("type", &["bottom", "top", "double"]))
                || (raw.model == Model::Stairs && !require("half", &["bottom", "top"]))
                || ((door
                    || matches!(raw.model, Model::Gate | Model::Stairs)
                    || (raw.model == Model::Elements && props.contains_key("facing")))
                    && !require("facing", &["north", "east", "south", "west"]))
            {
                return Err("incomplete model states");
            }
        }
        Ok(Self {
            elements,
            model: raw.model,
            fall_delay: raw.fall_delay,
            wall_variant: raw.wall_variant,
            fence_group: raw.fence_group,
            no_fence_support: raw.no_fence_support.unwrap_or(false),
            color: raw.color,
            queue: raw.queue,
            medium: raw.medium,
            move_percent: raw.move_percent,
            collision: match raw.collision {
                Collision::Full => Shape::Full,
                Collision::Empty => Shape::Empty,
            },
            initial: raw.initial,
            states,
        })
    }
}

impl BlockDefinition {
    /// Called with a state validated by this definition.
    pub fn geometry(&self, props: &Properties) -> Shape {
        let facing = || match props.get("facing").map(String::as_str) {
            Some("east") => 1,
            Some("south") => 2,
            Some("west") => 3,
            _ => 0,
        };
        match self.model {
            Model::Cube => Shape::Full,
            Model::Slab => match props["type"].as_str() {
                "bottom" => Shape::LowerSlab,
                "top" => Shape::UpperSlab,
                _ => Shape::Full,
            },
            Model::Stairs => Shape::Stairs(facing(), props["half"] == "top"),
            Model::Fence => Shape::Fence,
            Model::Wall => Shape::Wall,
            Model::Pane => Shape::Pane,
            Model::Gate if props.get("open").is_some_and(|v| v == "true") => {
                Shape::OpenGate(facing())
            }
            Model::Gate => Shape::Gate(facing()),
            Model::Door | Model::SignalDoor => {
                let turns = match (props["open"].as_str(), props["hinge"].as_str()) {
                    ("true", "left") => 1,
                    ("true", _) => 3,
                    _ => 0,
                };
                Shape::Boxes(
                    Parts::checked(&[[0, 0, 13, 16, 16, 16]])
                        .unwrap()
                        .rotated(facing() + turns),
                )
            }
            Model::Cross => Shape::Cross,
            Model::Elements if props.contains_key("layers") => {
                let height = props["layers"].parse::<u8>().unwrap() * 2;
                Shape::Boxes(Parts::checked(&[[0, 0, 0, 16, height, 16]]).unwrap())
            }
            Model::Elements => Shape::Boxes(self.elements.rotated(facing())),
        }
    }
    pub fn states(&self) -> &BTreeMap<Properties, Brightness> {
        &self.states
    }
}

#[derive(Debug)]
pub struct ResolvedBlock<'a> {
    pub id: RuntimeId,
    pub definition: &'a BlockDefinition,
    pub brightness: Brightness,
}

impl Palette<'_> {
    /// A palette may preserve missing names. Only a declared combination can enter play.
    pub fn resolve_block(&self, state: &StateRef) -> Option<ResolvedBlock<'_>> {
        let id = self.id(state.id.as_str())?;
        let Slot::Present(block) = self.slot(id)? else {
            return None;
        };
        let definition = block.definition.as_ref()?;
        let brightness = *definition.states.get(&state.properties)?;
        Some(ResolvedBlock {
            id,
            definition,
            brightness,
        })
    }
}

pub(super) fn definition<'de, D: Deserializer<'de>>(
    d: D,
) -> Result<Option<BlockDefinition>, D::Error> {
    Object::<BlockDefinition>::deserialize(d).map(|Object(value)| Some(value))
}
