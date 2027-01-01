//! Stable block bindings are deliberately separate from generator classes.
mod marine;
use super::*;
use crate::registry::Registry;
use std::num::NonZeroU16;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Paint {
    pub top: StableId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    strata: Vec<(StableId, NonZeroU16)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steep: Option<(StableId, NonZeroU16)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub understory: Vec<(StableId, NonZeroU16)>,
    pub plant: Option<(StableId, NonZeroU16)>,
    pub ore: Option<(StableId, NonZeroU16)>,
    pub structure: Option<StableId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marine: Vec<marine::Patch>,
}
impl Paint {
    pub(super) fn valid_ids(&self) -> bool {
        self.blocks().all(|id| id.kind() == "block")
            && self
                .structure
                .as_ref()
                .is_none_or(|id| id.kind() == "structure")
    }

    /// Beds remain aligned across neighbouring columns and negative Y.
    pub fn stratum(&self, y: i64) -> Option<&StableId> {
        if self.strata.is_empty() {
            return None;
        }
        let period = self.strata.iter().map(|(_, h)| i64::from(h.get())).sum();
        let mut offset = y.rem_euclid(period);
        self.strata.iter().find_map(|(id, thickness)| {
            offset -= i64::from(thickness.get());
            (offset < 0).then_some(id)
        })
    }

    /// Test natural gradients in world space, independent of chunk residency.
    pub fn steep_top(&self, g: &crate::terrain::Generator, x: i64, z: i64) -> Option<&StableId> {
        let (block, percent) = self.steep.as_ref()?;
        let dx = g.ground_height(x.saturating_add(4), z) - g.ground_height(x.saturating_sub(4), z);
        let dz = g.ground_height(x, z.saturating_add(4)) - g.ground_height(x, z.saturating_sub(4));
        // Vary the exposed rock boundary over small outcrops in wild terrain.
        let mut limit = 8. * f64::from(percent.get());
        if g.wild {
            limit *=
                1. + 0.32 * (g.field(1320, x, z, 18) - 0.5) + 0.12 * (g.field(1321, x, z, 5) - 0.5);
        }
        if (dx * dx + dz * dz) * 10000. < limit * limit {
            return None;
        }
        if self.strata.is_empty() {
            return Some(block);
        }
        self.stratum(g.ground_height(x, z).round() as i64)
    }

    fn blocks(&self) -> impl Iterator<Item = &StableId> {
        std::iter::once(&self.top)
            .chain(
                self.plant
                    .iter()
                    .chain(&self.understory)
                    .chain(&self.ore)
                    .chain(&self.steep)
                    .chain(&self.strata)
                    .map(|(id, _)| id),
            )
            .chain(self.marine.iter().flat_map(marine::Patch::blocks))
    }
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Structure {
    pub id: StableId,
    pub parts: Vec<([i64; 3], [i64; 3], Option<StableId>)>,
}
impl Structure {
    pub(crate) fn bounded(&self) -> bool {
        self.id.kind() == "structure"
            && (1..=32).contains(&self.parts.len())
            && self
                .parts
                .iter()
                .filter_map(|p| p.2.as_ref())
                .all(|id| id.kind() == "block")
            && self.parts.iter().all(|(o, s, _)| {
                [3, 32, 3].into_iter().enumerate().all(|(i, r)| {
                    (-r..=r).contains(&o[i]) && (1..=r - o[i] + i64::from(i != 1)).contains(&s[i])
                })
            })
            && self
                .parts
                .iter()
                .map(|(_, s, _)| s.iter().product::<i64>())
                .sum::<i64>()
                <= 2048
    }
}
impl Catalog {
    pub fn structure(&self, id: &StableId) -> Option<&Structure> {
        self.structures.get(id)
    }
    pub fn versions(&self) -> &BTreeMap<String, u32> {
        &self.versions
    }
    pub(crate) fn validate_bindings(&self, registry: &Registry) -> Result<(), String> {
        let check = |owner: &StableId, id: &StableId| {
            let (a, b) = (owner.package(), id.package());
            a == b
                || registry
                    .manifest(a)
                    .is_some_and(|m| m.dependencies.contains_key(b))
        };
        let block = |owner: &StableId, id: &StableId| {
            check(owner, id)
                && registry
                    .block(id.as_str())
                    .is_some_and(|b| b.definition.is_some())
        };
        for d in self.dimensions.values() {
            if d.deep
                .iter()
                .map(|(_, id)| id)
                .chain(d.materials.iter().map(|(_, id)| id))
                .chain(
                    d.veins
                        .iter()
                        .flat_map(|v| std::iter::once(&v.block).chain(&v.deep_block)),
                )
                .any(|id| !block(&d.id, id))
            {
                return Err(format!("invalid geology {}", d.id.as_str()));
            }
        }
        for s in self.structures.values() {
            if s.parts
                .iter()
                .filter_map(|p| p.2.as_ref())
                .any(|id| !block(&s.id, id))
            {
                return Err(format!("invalid structure {}", s.id.as_str()));
            }
        }
        for b in self.biomes() {
            if let Some(p) = &b.paint
                && (p.understory.len() > 8
                    || p.strata.len() > 16
                    || !p.valid_marine(b.habitat)
                    || !p.blocks().all(|id| block(&b.id, id))
                    || p.structure
                        .as_ref()
                        .is_some_and(|id| !check(&b.id, id) || !self.structures.contains_key(id)))
            {
                return Err(format!("invalid paint {}", b.id.as_str()));
            }
        }
        Ok(())
    }
}
