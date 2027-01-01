use super::{Algorithm, BiomeRule, Dimension, Habitat};
use crate::{
    coords::{Block, Local, SIDE, Section},
    terrain::{Biome, Column, Material, Shore, WaterBody},
    world::{SectionData, Voxel},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Environment {
    pub habitat: Habitat,
    pub temperature: i32,
    pub moisture: i32,
    pub elevation: i32,
    pub depth: i32,
    pub variation: i32,
}

#[derive(Debug)]
pub struct Sample<'a> {
    pub at: Block,
    pub environment: Environment,
    pub biome: Option<&'a BiomeRule>,
    pub material: Option<Material>,
    /// Resolved block of a configured vein, before player edits.
    pub mineral: Option<&'a super::StableId>,
}

impl<'a> Sample<'a> {
    /// Keep the actual substrate on bare outcrops and on patches of other
    /// materials. The host uses the same paint for placement and plant roots.
    pub fn surface_paint(&self) -> Option<&'a super::Paint> {
        self.biome
            .filter(|_| self.mineral.is_none())
            .filter(|b| b.cavern.is_none() || self.material == b.surface)
            .and_then(|b| b.paint.as_ref())
    }
}

impl BiomeRule {
    pub(super) fn accepts(&self, e: Environment) -> bool {
        (self.habitat == Habitat::Any || self.habitat == e.habitat)
            && [
                (self.temperature, e.temperature),
                (self.moisture, e.moisture),
                (self.depth, e.depth),
                (self.elevation, e.elevation),
                (self.variation, e.variation),
            ]
            .into_iter()
            .all(|(range, v)| range.is_none_or(|[l, h]| (l..=h).contains(&v)))
    }
}

impl<'a> Dimension<'a> {
    pub(super) fn select(&self, at: Block, e: Environment) -> Option<&'a BiomeRule> {
        if e.habitat == Habitat::Cavern {
            return self.select_cavern(at, e).0;
        }
        let [x, y, z] = at.0;
        let matches = || self.rules.iter().copied().filter(|b| b.accepts(e));
        let mut best = matches().next()?;
        let mut total = 0;
        for b in matches() {
            if b.priority > best.priority {
                best = b;
                total = 0;
            }
            if b.priority == best.priority {
                total += u64::from(b.weight);
            }
        }
        if total == u64::from(best.weight) {
            return Some(best);
        }
        // One draw per habitat patch. No dependency on registry order or other dimensions.
        let mut rank = self.generator.draw(
            515 ^ y.div_euclid(64) as u64,
            x.div_euclid(96),
            z.div_euclid(96),
        ) % total;
        matches().filter(|b| b.priority == best.priority).find(|b| {
            if rank < u64::from(b.weight) {
                true
            } else {
                rank -= u64::from(b.weight);
                false
            }
        })
    }

    pub fn ground(&self, at: Block, c: Column) -> Sample<'a> {
        let [x, y, z] = at.0;
        let g = &self.generator;
        let mut material = g.layer(c, at);
        let mut mineral = None;
        // A registered vein profile replaces the legacy scatter in both
        // section queries and the playable host's stable block mapping.
        if !self.kind.veins.is_empty() && matches!(material, Some(Material::Rock | Material::Ore)) {
            if g.layer(c, Block([x, y + 1, z])).is_some() {
                mineral = self.ore_at(c, at);
            }
            material = Some(if mineral.is_some() {
                Material::Ore
            } else {
                Material::Rock
            });
        }
        let cave = y < c.height && material.is_none();
        let water = y > c.height && c.water.is_some_and(|top| y <= top);
        let habitat = if cave {
            Habitat::Cave
        } else if water {
            match c.body {
                Some(WaterBody::Ocean) => Habitat::Ocean,
                Some(WaterBody::Lake) => Habitat::Lake,
                _ => Habitat::River,
            }
        } else if c.marine.is_some() {
            Habitat::Seafloor
        } else if c.island && c.shore.is_some() {
            Habitat::SporeShore
        } else if let Some(shore) = c.shore {
            if shore == Shore::Cliff {
                Habitat::Cliff
            } else {
                Habitat::Beach
            }
        } else if c.island {
            Habitat::Island
        } else if c.floodplain {
            Habitat::Wetland
        } else {
            match c.climate.biome {
                Biome::Snowfield => Habitat::Snow,
                Biome::Alpine => Habitat::Alpine,
                _ => Habitat::Land,
            }
        };
        let span = i64::from(g.scales.biome_m);
        let mut e = Environment {
            habitat,
            // Broad continental air masses extend the local mountain climate.
            temperature: c.marine.map_or_else(
                || {
                    if g.wild {
                        c.climate.temperature
                    } else {
                        c.climate.temperature
                            + ((g.field(502, x, z, span * 3) - 0.5) * 320.0) as i32
                    }
                },
                |m| m.surface,
            ),
            moisture: c.climate.moisture,
            elevation: y.clamp(i32::MIN as i64, i32::MAX as i64) as i32,
            depth: if cave {
                c.height.saturating_sub(y).min(i32::MAX as i64) as i32
            } else {
                (c.water.unwrap_or(c.height) - c.height) as i32
            },
            variation: (g.field(501, x, z, span) * 1000.0) as i32,
        };
        if cave {
            // Geothermal gradient, local vents and seepage are volumetric.
            e.temperature = (g.volume(520, at.0) * 440.0 - 130.0) as i32 - e.elevation / 5;
            e.moisture = (g.volume(521, at.0) * 1000.0) as i32;
        }
        // Small sheltered and exposed patches soften long straight biome
        // boundaries without changing the actual elevation or subsurface.
        if g.wild && habitat == Habitat::Land && y == c.height {
            let edge = (g.field(1322, x, z, 24) - 0.5) + 0.48 * (g.field(1323, x, z, 7) - 0.5);
            e.moisture = (e.moisture + (edge * 90.).round() as i32).clamp(0, 1000);
            e.variation = (e.variation + (edge * 56.).round() as i32).clamp(0, 1000);
        }
        if habitat == Habitat::Land && c.height < 400 {
            if g.foothills > 0 {
                // Shift climate boundaries at two scales without changing bed
                // elevations, habitat depth or the regional rain shadow.
                let edge = |key| {
                    (g.field(key, x, z, 52) - 0.5) + (g.field(key + 1, x, z, 15) - 0.5) * 0.38
                };
                if !g.wild {
                    e.temperature += (edge(932) * 12.).round() as i32;
                }
                e.variation = (e.variation + (edge(934) * 96.).round() as i32).clamp(0, 1000);
            }
            let dry = g.aridity(x, z);
            if !g.wild {
                let bias = ((dry - 0.5) * 4.0).clamp(0.0, 1.0);
                e.temperature += (bias * 130.0) as i32;
                e.moisture = (e.moisture - (bias * 390.0) as i32).max(0);
            }
            if dry >= 0.77 && e.temperature >= 200 && e.moisture <= 400 {
                e.habitat = Habitat::Mesa;
                if (1..=24).contains(&c.height.saturating_sub(y))
                    && material == Some(Material::Rock)
                {
                    material = Some(if y.rem_euclid(8) < 3 {
                        Material::Clay
                    } else {
                        Material::RedStone
                    });
                }
            }
        }
        // Line exposed floors from the cavity above. Leave the cavity itself open.
        if material == Some(Material::Rock) && y < c.height - 8 {
            let above = Block([x, y + 1, z]);
            if g.layer(c, above).is_none() {
                let lining = self.ground(above, c).biome.and_then(|b| b.surface);
                material = lining.or(material);
            }
        }
        let biome = self.select(at, e);
        if (y == c.height || c.water == Some(y))
            && let Some(m) = biome.and_then(|b| b.surface)
        {
            material = Some(m);
        }
        Sample {
            at,
            material,
            mineral,
            biome,
            environment: e,
        }
    }

    /// The outdoor top for distant views, including liquid or frozen cover.
    pub fn exposed(&self, x: i64, z: i64) -> Option<Sample<'a>> {
        match self.kind.algorithm {
            Algorithm::Terrain => {
                let c = self.generator.column(x, z);
                let at = Block([x, c.water.unwrap_or(c.height), z]);
                self.contains(at).then(|| self.ground(at, c))
            }
            Algorithm::Cavern => {
                let c = self.cavern_column(x, z);
                let y = c.floor.max(self.kind.lava_level?);
                Some(self.cavern_at(Block([x, y, z]), &c))
            }
            _ => self.surface(x, z),
        }
    }

    pub fn surface(&self, x: i64, z: i64) -> Option<Sample<'a>> {
        self.surface_profile(x, z).map(|(s, _)| s)
    }

    /// The second coordinate is the inclusive underside of a floating mass.
    /// A grounded surface has no exposed underside.
    pub fn surface_profile(&self, x: i64, z: i64) -> Option<(Sample<'a>, Option<i64>)> {
        if self.kind.algorithm == Algorithm::Islands {
            let island = self.island(x, z)?;
            return Some((
                self.sky_at(Block([x, island.1, z]), Some(island)),
                Some(island.0),
            ));
        }
        if self.kind.algorithm == Algorithm::Cavern {
            let c = self.cavern_column(x, z);
            return Some((self.cavern_at(Block([x, c.floor, z]), &c), None));
        }
        if self.kind.algorithm != Algorithm::Terrain {
            return None;
        }
        let c = self.generator.column(x, z);
        let at = Block([x, c.height, z]);
        self.contains(at).then(|| (self.ground(at, c), None))
    }

    fn contains(&self, at: Block) -> bool {
        (self.kind.bounds[0]..self.kind.bounds[1]).contains(&at.0[1])
    }

    pub fn sample(&self, at: Block) -> Option<Sample<'a>> {
        if !self.contains(at) {
            return None;
        }
        let [x, _, z] = at.0;
        match self.kind.algorithm {
            Algorithm::Terrain => Some(self.ground(at, self.generator.column(x, z))),
            Algorithm::Cavern => Some(self.cavern(at)),
            Algorithm::Islands | Algorithm::Empty => Some(self.sky(at)),
        }
    }

    pub fn section(
        &self,
        section: Section,
        map: impl Fn(Material) -> Voxel,
    ) -> Option<SectionData> {
        let mut result = SectionData::default();
        self.visit_section(section, |local, m| {
            result.set(local, Some(map(m)));
        })?;
        Some(result)
    }

    /// Visit non-air cells directly, including for host-owned transfer buffers.
    pub fn visit_section(
        &self,
        section: Section,
        mut visit: impl FnMut(Local, Material),
    ) -> Option<()> {
        let [x0, y0, z0] = section.block(Local::new([0; 3])?)?.0;
        let mut deposits = self.cavern_deposits(
            crate::world::ChunkPos(section.0[0], section.0[2]),
            y0..=y0 + (SIDE - 1),
        );
        for dx in 0..SIDE {
            for dz in 0..SIDE {
                let (x, z) = (x0 + dx, z0 + dz);
                if self.kind.algorithm == Algorithm::Terrain {
                    let c = self.generator.column(x, z);
                    for dy in 0..SIDE {
                        let at = Block([x, y0 + dy, z]);
                        if self.contains(at)
                            && let Some(m) = self.ground(at, c).material
                        {
                            visit(at.split().1, m);
                        }
                    }
                } else if self.kind.algorithm == Algorithm::Cavern {
                    let col = self.cavern_column(x, z);
                    let mut ores = 0u16;
                    deposits.column(x, z, &col, |y, _| ores |= 1u16 << (y - y0));
                    for (lo, hi, m) in col.spans() {
                        for y in lo.max(y0)..=hi.min(y0 + (SIDE - 1)) {
                            let mineral = ores & (1u16 << (y - y0)) != 0;
                            visit(
                                Block([x, y, z]).split().1,
                                if mineral { Material::Ore } else { m },
                            );
                        }
                    }
                } else {
                    self.visit_relief(x, z, |lo, hi, m| {
                        for y in lo.max(y0)..=hi.min(y0 + (SIDE - 1)) {
                            visit(Block([x, y, z]).split().1, m);
                        }
                    });
                }
            }
        }
        Some(())
    }
}

impl Dimension<'_> {
    /// Vertical range across a 193 m cross, used to distinguish local relief
    /// variants without changing the registered ecological community.
    pub fn local_relief(&self, x: i64, z: i64) -> Option<i64> {
        let y = self.surface(x, z)?.at.0[1];
        let (mut low, mut high) = (y, y);
        for (dx, dz) in [(-96, 0), (96, 0), (0, -96), (0, 96)] {
            let h = self.surface(x.checked_add(dx)?, z.checked_add(dz)?)?.at.0[1];
            low = low.min(h);
            high = high.max(h);
        }
        Some(high - low)
    }
}
