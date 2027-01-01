use super::{Block, Registry, StableId};
use std::collections::BTreeMap;

/// Scoped to a single palette. Persist names only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RuntimeId(u32);

impl RuntimeId {
    pub fn index(self) -> u32 {
        self.0
    }
}

#[derive(Debug)]
pub enum Slot<'a> {
    Present(&'a Block),
    Missing(&'a StableId),
}

pub struct Palette<'a> {
    registry: &'a Registry,
    names: Vec<StableId>,
    ids: BTreeMap<StableId, RuntimeId>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PaletteError {
    NotBlock(StableId),
    TooManyBlocks,
}

impl Registry {
    /// Preserve a mapping for every saved slot, including absent definitions.
    pub fn palette(
        &self,
        saved: &[StableId],
    ) -> Result<(Palette<'_>, Vec<RuntimeId>), PaletteError> {
        let mut palette = Palette {
            registry: self,
            names: Vec::new(),
            ids: BTreeMap::new(),
        };
        for name in self.blocks.keys() {
            palette.intern(name)?;
        }
        let remap = saved
            .iter()
            .map(|name| palette.intern(name))
            .collect::<Result<_, _>>()?;
        Ok((palette, remap))
    }
}

impl Palette<'_> {
    fn intern(&mut self, name: &StableId) -> Result<RuntimeId, PaletteError> {
        if name.kind() != "block" {
            return Err(PaletteError::NotBlock(name.clone()));
        }
        if let Some(&id) = self.ids.get(name) {
            return Ok(id);
        }
        let id = RuntimeId(
            self.names
                .len()
                .try_into()
                .map_err(|_| PaletteError::TooManyBlocks)?,
        );
        self.names.push(name.clone());
        self.ids.insert(name.clone(), id);
        Ok(id)
    }

    pub fn id(&self, name: &str) -> Option<RuntimeId> {
        self.ids.get(name).copied()
    }

    pub fn names(&self) -> &[StableId] {
        &self.names
    }

    pub fn slot(&self, id: RuntimeId) -> Option<Slot<'_>> {
        let name = self.names.get(id.0 as usize)?;
        Some(match self.registry.block(name.as_str()) {
            Some(block) => Slot::Present(block),
            None => Slot::Missing(name),
        })
    }
}

impl Registry {
    /// A mesh material slot identifies one complete authored state in this world.
    pub fn state_slots(
        &self,
        order: &BTreeMap<String, usize>,
    ) -> impl Iterator<Item = (RuntimeId, &Block, &super::Properties, super::Brightness)> {
        let mut blocks: Vec<_> = self.blocks.values().collect();
        blocks.sort_by_key(|(block, _)| {
            let owner = block.id.package();
            order.get(owner).copied().unwrap_or(usize::MAX)
        });
        blocks
            .into_iter()
            .flat_map(|(block, _)| {
                block.definition.iter().flat_map(move |definition| {
                    definition
                        .states()
                        .iter()
                        .map(move |(properties, brightness)| (block, properties, *brightness))
                })
            })
            .enumerate()
            .map(|(i, (block, properties, brightness))| {
                (
                    RuntimeId(i.try_into().unwrap()),
                    block,
                    properties,
                    brightness,
                )
            })
    }
}
