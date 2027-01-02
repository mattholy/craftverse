//! The selected start binds semantic roles to package attributes.
use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attribute {
    pub id: StableId,
    pub max: NonZeroU16,
    pub initial: NonZeroU16,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Food {
    pub effect: Option<StableId>,
    pub item: StableId,
    pub restore: BTreeMap<StableId, NonZeroU16>,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamina {
    pub id: StableId,
    pub interval: NonZeroU16,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Need {
    pub id: StableId,
    pub interval: NonZeroU16,
    pub damage: NonZeroU16,
    pub period: NonZeroU16,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fall {
    pub safe: u16,
    pub damage: NonZeroU16,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Life {
    #[serde(default)]
    pub respawn: Respawn,
    pub growth: Option<Growth>,
    pub health: StableId,
    pub stamina: Option<Stamina>,
    pub hunger: Option<Need>,
    pub air: Option<Need>,
    pub fall: Option<Fall>,
}
impl Life {
    pub fn roles(&self) -> impl Iterator<Item = (&'static str, &StableId)> {
        std::iter::once(("health", &self.health))
            .chain(self.stamina.iter().map(|s| ("stamina", &s.id)))
            .chain(self.hunger.iter().map(|s| ("hunger", &s.id)))
            .chain(self.air.iter().map(|s| ("air", &s.id)))
    }
}
impl Workshop {
    pub fn attribute(&self, id: &StableId) -> &Attribute {
        &self.attributes[id]
    }
    pub fn food(&self, id: &StableId) -> Option<&Food> {
        self.foods.get(id)
    }
    pub(super) fn check_life(&self, pack: &Manifest, life: &Life) -> Result<(), String> {
        require(
            life.respawn.offset.iter().all(|d| d.unsigned_abs() <= 4),
            "invalid respawn",
            &life.health,
        )?;
        if let Some(Growth::Reward { reward, .. }) = &life.growth {
            self.product(pack, reward)?;
        }
        let mut seen = BTreeSet::new();
        for (_, id) in life.roles() {
            require(
                visible(pack, id) && self.attributes.contains_key(id) && seen.insert(id),
                "invalid role",
                id,
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ArmorSlot {
    Head,
    #[default]
    Chest,
    Legs,
    Feet,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrostWalk {
    pub block: StableId,
    pub radius: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Equipment {
    #[serde(rename = "frostWalk")]
    pub frost_walk: Option<FrostWalk>,
    #[serde(default)]
    pub insulated: bool,
    #[serde(default)]
    pub slot: ArmorSlot,
    pub item: StableId,
    pub attribute: StableId,
    pub bonus: Option<NonZeroU16>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Effect {
    pub id: StableId,
    pub attribute: StableId,
    pub bonus: NonZeroU16,
    pub ticks: NonZeroU16,
    pub layers: u8,
}
impl Workshop {
    pub fn equipment(&self, id: &StableId) -> Option<&Equipment> {
        self.equipment.get(id)
    }
    pub fn effect(&self, id: &StableId) -> Option<&Effect> {
        self.effects.get(id)
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Respawn {
    pub offset: [i64; 2],
    pub keep_items: bool,
    pub keep_xp: bool,
}
impl Default for Respawn {
    fn default() -> Self {
        Self {
            offset: [0, 0],
            keep_items: true,
            keep_xp: true,
        }
    }
}
#[derive(Clone, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Growth {
    #[serde(deserialize_with = "experience")]
    Experience,
    Reward {
        threshold: NonZeroU16,
        reward: Stack,
    },
}

fn experience<'de, D: serde::Deserializer<'de>>(d: D) -> Result<(), D::Error> {
    let name = String::deserialize(d)?;
    if name == "experience" {
        Ok(())
    } else {
        Err(serde::de::Error::unknown_variant(&name, &["experience"]))
    }
}
