//! Climate coordinates and geology are independent of any package's biome IDs.
use super::*;
use crate::terrain::dimensions::BiomeRule;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub enum CavernForm {
    Ridges,
    Valley,
    Grove,
    Columns,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CavernBiome {
    pub climate: [i32; 3],
    pub form: CavernForm,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<Material>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shore: Option<Material>,
}

impl CavernBiome {
    pub(in crate::terrain::dimensions) fn valid(self) -> bool {
        let [heat, moisture, bias] = self.climate;
        (-1000..=1000).contains(&heat)
            && (-1000..=1000).contains(&moisture)
            && (0..=1000).contains(&bias)
            && [self.patch, self.shore]
                .into_iter()
                .flatten()
                .all(|m| !matches!(m, Material::Water | Material::Lava | Material::Bedrock))
    }

    fn distance(self, e: Environment) -> u32 {
        let [heat, moisture, bias] = self.climate;
        ((heat - e.temperature).pow(2) + (moisture - e.moisture).pow(2) + bias.pow(2)) as u32
    }
}

impl<'a> Dimension<'a> {
    /// Keep each patch stable across shelves. A vertical range can still
    /// explicitly select a different biome. Blend relief at climate divides.
    pub(in crate::terrain::dimensions) fn select_cavern(
        &self,
        at: Block,
        e: Environment,
    ) -> (Option<&'a BiomeRule>, f64) {
        let candidates = || self.rules.iter().copied().filter(|b| b.accepts(e));
        let rank = |b: &BiomeRule| {
            (
                u8::MAX - b.priority,
                b.cavern.map_or(u32::MAX, |c| c.distance(e)),
            )
        };
        let mut first = None;
        let mut best = (u8::MAX, u32::MAX);
        let mut second = best;
        let mut total = 0u64;
        for b in candidates() {
            let score = rank(b);
            if first.is_none() || score < best {
                second = best;
                best = score;
                first = Some(b);
                total = u64::from(b.weight);
            } else if score == best {
                total += u64::from(b.weight);
            } else {
                second = second.min(score);
            }
        }
        if first.is_some_and(|b| total > u64::from(b.weight)) {
            let [x, y, z] = at.0;
            let domain = if best.1 == u32::MAX {
                515 ^ y.div_euclid(64) as u64
            } else {
                515
            };
            let mut draw = self
                .generator
                .draw(domain, x.div_euclid(96), z.div_euclid(96))
                % total;
            first = candidates().filter(|b| rank(b) == best).find(|b| {
                let weight = u64::from(b.weight);
                if draw < weight {
                    return true;
                }
                draw -= weight;
                false
            });
        }
        let interior = if second.0 == best.0 && second.1 != u32::MAX {
            ramp(f64::from(second.1 - best.1) / 65000.)
        } else {
            1.
        };
        (first, interior)
    }
}
