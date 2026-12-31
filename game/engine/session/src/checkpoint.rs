//! Live-world records use stable material names, exact fixed-point positions and
//! a versioned generator recipe. GPU data, lighting and streaming jobs are rebuilt.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    base: [i64; 3],
    offset: [i32; 3],
    flying: bool,
    grounded: bool,
    vertical: i32,
}

// TODO(CV-07): Restrict short names and the bundled catalog to the legacy save reader.
type Edit = ([i64; 3], Option<(String, BlockState)>);

fn valid(pos: [i64; 3]) -> bool {
    pos.iter().all(|n| n.unsigned_abs() < 1 << 30)
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn recipe(&self) -> String {
        self.generator.manifest().unwrap()
    }

    /// Check the optional full engine archive against this world before opening
    /// the surface journal. Leave the original bytes intact for the realm host.
    pub fn check_realm(&self, world: &str, catalog: &str, bytes: &[u8]) -> bool {
        use craftverse_engine::{
            save::{Archive, Error},
            terrain::dimensions::Catalog,
        };
        let Ok(catalog) = Catalog::freeze([("craftverse", catalog)]) else {
            return false;
        };
        let Ok(archive) = Archive::read(bytes, &catalog, &[]) else {
            return false;
        };
        let key = format!("local:w{}", world.replace('-', ""));
        archive.manifest().world.as_str() == key
            && archive.manifest().generator() == Ok(self.generator)
            && archive
                .restore(&catalog, &Registry::default(), |_, _, _| {
                    Err(Error::Invalid)
                })
                .is_ok()
    }

    pub fn transfer_realm(
        &self,
        source: &str,
        target: &str,
        catalog: &str,
        bytes: &[u8],
    ) -> Option<Vec<u8>> {
        use craftverse_engine::{registry::StableId, save::Archive, terrain::dimensions::Catalog};
        let catalog = Catalog::freeze([("craftverse", catalog)]).ok()?;
        let id = |s: &str| StableId::try_from(format!("local:w{}", s.replace('-', ""))).ok();
        Archive::portable(bytes, &catalog, &id(source)?, id(target)?).ok()
    }

    pub fn player(&self) -> String {
        let (base, offset) = self.actor.body.origin();
        serde_json::to_string(&Body {
            base: base.0,
            offset,
            flying: self.flying,
            grounded: self.grounded,
            vertical: self.vertical,
        })
        .unwrap()
    }

    pub fn take_regions(&mut self) -> Vec<String> {
        std::mem::take(&mut self.dirty)
            .into_iter()
            .map(|p| format!("surface/{}/{}", p.0, p.1))
            .collect()
    }

    pub fn region(&self, key: &str) -> Option<String> {
        let edits = self.window.journal.get(&parse_key(key)?)?;
        let cells: Vec<Edit> = edits
            .iter()
            .map(|(b, cell)| {
                (
                    b.0,
                    cell.map(|v| {
                        let id = &self.materials.entries[v.id.index() as usize].state.id;
                        (
                            id.as_str()
                                .strip_prefix("craftverse:")
                                .unwrap_or(id.as_str())
                                .to_owned(),
                            v.state.unwrap(),
                        )
                    }),
                )
            })
            .collect();
        serde_json::to_string(&cells).ok()
    }

    /// Restore into a fresh host before the first draw. Invalid input is never
    /// rendered or allowed to replace the saved generation.
    pub fn restore_region(&mut self, key: &str, data: &str) -> bool {
        self.decode_region(key, data).is_some()
    }

    /// Validate a portable record without accumulating a second live journal.
    pub fn inspect_region(&mut self, key: &str, data: &str) -> bool {
        let Some(pos) = parse_key(key) else {
            return false;
        };
        if key != format!("surface/{}/{}", pos.0, pos.1) || self.decode_region(key, data).is_none()
        {
            return false;
        }
        let valid = self.region(key).as_deref() == Some(data);
        self.window.journal.remove(&pos);
        valid
    }

    pub fn restore_player(&mut self, data: &str) -> bool {
        let Ok(player) = serde_json::from_str::<Body>(data) else {
            return false;
        };
        if !valid(player.base)
            || player.offset.iter().any(|&n| !(0..UNIT).contains(&n))
            || !(-640..=160).contains(&player.vertical)
            || (player.flying && !self.creative)
        {
            return false;
        }
        let Ok(body) = Aabb::new(
            Block(player.base),
            player.offset,
            [
                2 * self.game.actor.half,
                self.game.actor.height,
                2 * self.game.actor.half,
            ],
        ) else {
            return false;
        };
        self.actor.body = body;
        self.flying = player.flying;
        self.grounded = player.grounded;
        self.vertical = player.vertical;
        // Discard the seed-only spawn chunk, keeping the restored journal.
        let journal = std::mem::take(&mut self.window.journal);
        self.clear_window();
        self.window.journal = journal;
        self.stream();
        true
    }
}

fn parse_key(key: &str) -> Option<ChunkPos> {
    let (x, z) = key.strip_prefix("surface/")?.split_once('/')?;
    Some(ChunkPos(x.parse().ok()?, z.parse().ok()?))
}

impl Play {
    fn decode_region(&mut self, key: &str, data: &str) -> Option<()> {
        let pos = parse_key(key)?;
        let cells: Vec<Edit> = serde_json::from_str(data).ok()?;
        if cells.is_empty() || self.window.journal.contains_key(&pos) {
            return None;
        }
        let mut edits = BTreeMap::new();
        for (xyz, value) in cells {
            let b = Block(xyz);
            if !valid(xyz) || ChunkPos::from(b) != pos {
                return None;
            }
            let cell = if let Some((name, state)) = value {
                let id = if name.contains(':') {
                    name
                } else {
                    format!("craftverse:{name}")
                };
                let index = self
                    .materials
                    .build
                    .iter()
                    .position(|(_, i)| self.materials.entries[*i].state.id.as_str() == id)?;
                let v = self.materials.placement(index, state.facing);
                if v.state != Some(state) {
                    return None;
                }
                Some(v)
            } else {
                None
            };
            if edits.insert(b, cell).is_some() {
                return None;
            }
        }
        self.window.journal.insert(pos, edits);
        Some(())
    }
}

#[test]
fn replay_keeps_exact_position_facing_light_and_excavation() {
    let mut host = Play::new(42, true);
    assert!(host.edit(0., -0.48, false, 0));
    assert!(host.edit(0., -0.48, true, 8));
    host.step(0., -100., 0., true, false, true);
    let mut copy = Play::new(42, true);
    for key in host.take_regions() {
        let bytes = host.region(&key).unwrap();
        assert!(!copy.restore_region("surface/999/999", &bytes));
        assert!(copy.restore_region(&key, &bytes));
        assert!(!copy.restore_region(&key, &bytes));
    }
    assert!(host.take_regions().is_empty());
    assert!(copy.take_regions().is_empty());
    assert!(!copy.restore_player("{}"));
    assert!(copy.restore_player(&host.player()));
    assert_eq!(copy.player(), host.player());
    assert_eq!(copy.window.journal, host.window.journal);
    assert_eq!(copy.target(0., -0.48), host.target(0., -0.48));
}
