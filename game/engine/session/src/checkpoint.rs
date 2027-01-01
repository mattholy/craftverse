//! Live-world records use stable material names, exact fixed-point positions and
//! a versioned generator recipe. GPU data, lighting and streaming jobs are rebuilt.
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    #[serde(default, skip_serializing_if = "party::Receipts::empty")]
    receipts: party::Receipts,
    #[serde(default, skip_serializing_if = "modes::Mode::base")]
    mode: modes::Mode,
    #[serde(default, skip_serializing_if = "travel::Journey::empty")]
    journey: travel::Journey,
    #[serde(default, skip_serializing_if = "atlas::Atlas::empty")]
    atlas: atlas::Atlas,
    base: [i64; 3],
    offset: [i32; 3],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    crouched: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    crawling: bool,
    flying: bool,
    grounded: bool,
    vertical: i32,
    #[serde(default)]
    horizontal: [i32; 2],
    #[serde(default)]
    remainder: [i32; 3],
}

use craftverse_engine::registry::StateRef;
type Edit = ([i64; 3], Option<StateRef>);

fn valid(pos: [i64; 3]) -> bool {
    pos.iter().all(|n| n.unsigned_abs() < 1 << 30)
}

impl Play {
    /// Project a validated player into the opposite world mode without
    /// mutating this session. The destination host validates the result.
    pub(super) fn alternate_mode_checkpoint(&self) -> Option<String> {
        if self.mode == modes::Mode::Hardcore || !self.permissions.modes || self.dead() {
            return None;
        }
        let mut body: Body = serde_json::from_str(&self.player()).ok()?;
        let mut items = self.items.clone();
        let w = &mut items.workshop;
        if self.creative {
            w.life = w.paused_life.take().or_else(|| {
                let start = self.rules.catalog.start(self.game.start.as_str())?;
                Some(life::State::from_spec(&self.rules, start.life.as_ref()?))
            });
            if body.mode != modes::Mode::Spectator && body.flying {
                body.flying = false;
                body.vertical = 0;
                body.horizontal = [0; 2];
                body.remainder = [0; 3];
            }
        } else {
            w.paused_life = w.life.take();
        }
        Some(
            serde_json::json!({
                "body": serde_json::to_string(&body).ok()?,
                "backpack": items.backpack,
                "workshop": items.workshop,
            })
            .to_string(),
        )
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn recipe(&self) -> String {
        let mut recipe = serde_json::json!({
            "format":2,
            "start":self.game.start,
            "template":self.game.template,
            "instance":self.start_id,
            "generator":self.start_generator.manifest().unwrap()
        });
        if self.painted {
            recipe["worldgen"] =
                serde_json::json!({"bindings":1,"versions":self.catalog.versions()})
        }
        recipe["terrain_columns"] = 2.into();
        if self.catalog.relief_version() != 0 {
            recipe["relief"] = self.catalog.relief_version().into();
        }
        recipe.to_string()
    }

    pub fn check_realm(&self, world: &str, lock: &str, bytes: &[u8]) -> bool {
        use craftverse_engine::save::{Archive, Error, Extension};
        if self.package_lock() != lock {
            return false;
        }
        let installed: Vec<_> = self
            .lock
            .packages
            .iter()
            .map(|p| Extension {
                namespace: p.id.clone(),
                version: p.version.clone(),
                digest: p.digest.clone(),
            })
            .collect();
        let Ok(archive) = Archive::read(bytes, &self.catalog, &installed) else {
            return false;
        };
        let key = format!("local:save:w{}", world.replace('-', ""));
        archive.manifest().world.as_str() == key
            && archive.manifest().template == self.game.template
            && archive.manifest().generator() == Ok(self.start_generator)
            && archive
                .restore(&self.catalog, &self.registry, |_, _, _| Err(Error::Invalid))
                .is_ok()
    }
    pub fn transfer_realm(
        &self,
        source: &str,
        target: &str,
        lock: &str,
        bytes: &[u8],
    ) -> Option<Vec<u8>> {
        if !self.check_realm(source, lock, bytes) {
            return None;
        }
        let id = |s: &str| StableId::try_from(format!("local:save:w{}", s.replace('-', ""))).ok();
        craftverse_engine::save::Archive::portable(
            bytes,
            &self.catalog,
            &self.registry,
            &id(source)?,
            id(target)?,
        )
        .ok()
    }

    pub fn player(&self) -> String {
        let (base, offset) = self.actor.body.origin();
        serde_json::to_string(&Body {
            receipts: self.receipts.clone(),
            mode: self.mode,
            journey: self.journey.clone(),
            atlas: self.atlas.clone(),
            base: base.0,
            offset,
            crouched: self.current_posture() == Posture::Crouch,
            crawling: self.current_posture() == Posture::Crawl,
            flying: self.flying,
            grounded: self.grounded,
            vertical: self.velocity.raw[1],
            remainder: self.velocity.remainder,
            horizontal: [self.velocity.raw[0], self.velocity.raw[2]],
        })
        .unwrap()
    }

    pub fn take_regions(&mut self) -> Vec<String> {
        let sim = std::mem::take(&mut self.sim.dirty);
        std::mem::take(&mut self.dirty)
            .into_iter()
            .map(|(id, p)| self.key(&id, p))
            .chain(sim.then(|| "simulation".to_owned()))
            .collect()
    }

    pub fn region(&self, key: &str) -> Option<String> {
        if key == "simulation" {
            return serde_json::to_string(&self.sim).ok();
        }
        let (id, pos) = self.parse_key(key)?;
        let edits = if id == self.instance {
            &self.window.journal
        } else {
            self.away.get(&id)?
        }
        .get(&pos)?;
        let cells: Vec<Edit> = edits
            .iter()
            .map(|(b, cell)| {
                (
                    b.0,
                    cell.map(|v| self.materials.entries[v.id.index() as usize].state.clone()),
                )
            })
            .collect();
        serde_json::to_string(&(id.as_str(), cells)).ok()
    }

    /// Restore into a fresh host before the first draw. Invalid input is never
    /// rendered or allowed to replace the saved generation.
    pub fn restore_region(&mut self, key: &str, data: &str) -> bool {
        if key == "simulation" {
            if self.sim.loaded {
                return false;
            }
            let Some(s) = self.decode_sim(data) else {
                return false;
            };
            self.sim = s;
            self.sim.loaded = true;
            return true;
        }
        self.decode_region(key, data).is_some()
    }

    /// Validate a portable record without accumulating a second live journal.
    pub fn inspect_region(&mut self, key: &str, data: &str) -> bool {
        if key == "simulation" {
            return self.decode_sim(data).is_some();
        }
        let Some((id, pos)) = self.parse_key(key) else {
            return false;
        };
        if self.decode_region(key, data).is_none() {
            return false;
        }
        let valid = self.region(key).as_deref() == Some(data);
        self.journal(&id).remove(&pos);
        valid
    }

    /// Sharing or copying creates a different world with no inherited player capabilities.
    pub fn shared_simulation(&self, data: &str) -> Option<String> {
        let mut snapshot = self.decode_sim(data)?;
        for t in snapshot.cycles.values_mut() {
            for mob in &mut t.mobs {
                mob.owner = None;
            }
        }
        serde_json::to_string(&snapshot).ok()
    }

    pub fn restore_player(&mut self, data: &str) -> bool {
        let Ok(player) = serde_json::from_str::<Body>(data) else {
            return false;
        };
        let [x, z] = player.horizontal;
        let velocity = Velocity {
            raw: [x, player.vertical, z],
            remainder: player.remainder,
        };
        if !self.supports(player.mode)
            || !player.atlas.valid(self)
            || !valid(player.base)
            || player.offset.iter().any(|&n| !(0..UNIT).contains(&n))
            || !velocity.valid()
            || (player.flying && !self.creative && player.mode != modes::Mode::Spectator)
        {
            return false;
        }
        if !player.journey.valid(self) {
            return false;
        }
        let id = player.journey.active.as_ref().unwrap_or(&self.start_id);
        let Some(target) = self.destination(id) else {
            return false;
        };
        let height = self
            .game
            .actor
            .height_for(match (player.crouched, player.crawling) {
                (true, true) => return false,
                (true, false) => Posture::Crouch,
                (false, true) => Posture::Crawl,
                (false, false) => Posture::Stand,
            });
        let head = player.base[1] + i64::from((player.offset[1] + height - 1) / UNIT);
        if !target.bounds.heights().contains(&player.base[1])
            || !target.bounds.heights().contains(&head)
        {
            return false;
        }
        let Ok(body) = Aabb::new(
            Block(player.base),
            player.offset,
            [2 * self.game.actor.half, height, 2 * self.game.actor.half],
        ) else {
            return false;
        };
        self.change_instance(target);
        self.receipts = player.receipts;
        self.mode = player.mode;
        self.input.cancel();
        self.journey = player.journey;
        if !self.game.travel.is_empty() {
            self.journey.active = Some(self.instance.clone())
        }
        self.actor.body = body;
        self.actor.eye_height = self.game.actor.eye_for(height);
        self.atlas = player.atlas;

        self.flying = player.flying;
        self.grounded = player.grounded;
        self.velocity = velocity;
        self.rebuild();
        true
    }
}
impl Play {
    fn key(&self, id: &StableId, pos: ChunkPos) -> String {
        let mut k = format!("surface/{}/{}", pos.0, pos.1);
        if *id != self.start_id {
            k.push('/');
            k.push_str(id.as_str())
        }
        k
    }
    fn parse_key(&self, key: &str) -> Option<(StableId, ChunkPos)> {
        let mut parts = key.strip_prefix("surface/")?.split('/');
        let pos = ChunkPos(parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let id = match parts.next() {
            Some(s) => self.game.travel.iter().find(|id| id.as_str() == s)?,
            None => &self.start_id,
        };
        (key == self.key(id, pos)).then(|| (id.clone(), pos))
    }
    fn journal(&mut self, id: &StableId) -> &mut window::Journal {
        if *id == self.instance {
            &mut self.window.journal
        } else {
            self.away.entry(id.clone()).or_default()
        }
    }
    fn decode_region(&mut self, key: &str, data: &str) -> Option<()> {
        let (id, pos) = self.parse_key(key)?;
        let bounds = self.destination(&id)?.bounds;
        let (instance, cells): (StableId, Vec<Edit>) = serde_json::from_str(data).ok()?;
        if instance != id || serde_json::to_string(&(&instance, &cells)).ok()? != data {
            return None;
        }
        if cells.is_empty() || self.journal(&id).contains_key(&pos) {
            return None;
        }
        let mut edits = BTreeMap::new();
        for (xyz, value) in cells {
            let b = Block(xyz);
            if !bounds.contains(b) || !valid(xyz) || ChunkPos::from(b) != pos {
                return None;
            }
            let cell = match value {
                Some(state) => Some(self.materials.resolve(&state)?),
                None => None,
            };
            if edits.insert(b, cell).is_some() {
                return None;
            }
        }
        self.journal(&id).insert(pos, edits);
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
    let mut bad: serde_json::Value = serde_json::from_str(&host.player()).unwrap();
    bad["base"][1] = serde_json::json!(copy.bounds.heights().end - 1);
    assert!(!copy.restore_player(&bad.to_string()));
    assert!(copy.restore_player(&host.player()));
    assert_eq!(copy.player(), host.player());
    assert_eq!(copy.window.journal, host.window.journal);
    assert_eq!(copy.target(0., -0.48), host.target(0., -0.48));
}
