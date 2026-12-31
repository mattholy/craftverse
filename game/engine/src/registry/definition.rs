//! Finite authored states. Saved values use named properties, never row numbers.
use super::{Brightness, Facing, Palette, RuntimeId, Slot, StableId, valid_name};
use crate::physics::Shape;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Model {
    Cube,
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

fn properties<'de, D: Deserializer<'de>>(d: D) -> Result<Properties, D::Error> {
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
    pub id: StableId,
    #[serde(deserialize_with = "properties")]
    pub properties: Properties,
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

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    #[serde(deserialize_with = "token")]
    model: Model,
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
    pub model: Model,
    pub color: [u8; 3],
    pub queue: MaterialQueue,
    pub collision: Shape,
    pub initial: Properties,
    states: BTreeMap<Properties, Brightness>,
}

impl TryFrom<Definition> for BlockDefinition {
    type Error = &'static str;

    fn try_from(raw: Definition) -> Result<Self, Self::Error> {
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
        Ok(Self {
            model: raw.model,
            color: raw.color,
            queue: raw.queue,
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
