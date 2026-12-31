//! Host-only input. A panel or package never receives Play or the right to issue intents.
use super::*;

#[derive(Default)]
pub(super) struct Input {
    world: Option<StableId>,
    serial: u32,
    pending: Option<Intent>,
}
impl Input {
    pub(super) fn cancel(&mut self) {
        self.pending = None;
    }
}
struct Intent {
    yaw: f32,
    pitch: f32,
    place: bool,
    index: usize,
    event: String,
}

impl Play {
    fn event(&self, yaw: f32, pitch: f32, place: bool, index: usize) -> Option<String> {
        if self.epoch == 0 || !yaw.is_finite() || !pitch.is_finite() {
            return None;
        }
        let hit = self.pick(yaw, pitch)?;
        let voxel = self.world.get(hit.block).ok()??;
        let state = &self.materials.entries[voxel.id.index() as usize].state;
        let item = &self.materials.build.get(index)?.0;
        Some(serde_json::json!({
          "version":1,"epoch":self.epoch,"request":self.input.serial,
          "world":self.input.world.as_ref()?,"instance":self.instance,"actor":format!("local:p{}",self.epoch),
          "position":hit.block.0,"face":hit.normal,"target":state,
          "revision":self.world.chunk(hit.block.into()).ok()?.revision().to_string(),
          "command":if place{serde_json::json!({"place":item})}else{serde_json::json!("dig")}
        }).to_string())
    }
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Bind once after restoring the journal. Use an opaque session actor, never a public key.
    pub fn bind_world(&mut self, world: &str) -> bool {
        if self.epoch == 0 || self.input.world.is_some() || world.len() > 96 {
            return false;
        }
        self.input.world = StableId::try_from(world.to_owned()).ok();
        self.input.world.is_some()
    }
    pub fn request_edit(
        &mut self,
        yaw: f32,
        pitch: f32,
        place: bool,
        item: &str,
    ) -> Option<String> {
        self.input.pending = None;
        self.input.serial = self.input.serial.checked_add(1)?;
        let index = self
            .materials
            .build
            .iter()
            .position(|(id, _)| id.as_str() == item)?;
        let event = self.event(yaw, pitch, place, index)?;
        self.input.pending = Some(Intent {
            yaw,
            pitch,
            place,
            index,
            event: event.clone(),
        });
        Some(event)
    }
    pub fn commit_edit(&mut self, event: &str) -> String {
        let Some(intent) = &self.input.pending else {
            return "stale".into();
        };
        if self.epoch == 0 || event != intent.event {
            return "stale".into();
        }
        let Intent {
            yaw,
            pitch,
            place,
            index,
            ..
        } = self.input.pending.take().unwrap();
        if !self.creative {
            return "denied".into();
        }
        if self.event(yaw, pitch, place, index).as_deref() != Some(event) {
            return "stale".into();
        }
        if self.edit(yaw, pitch, place, index) {
            "ok"
        } else {
            "rejected"
        }
        .into()
    }
}

#[test]
fn intents_are_scoped_and_single_use() {
    use serde_json::{Value, json};
    let mut p = Play::new(42, true);
    assert!(p.bind_world("local:one"));
    assert!(!p.bind_world("local:two"));
    let item = "craftverse:lamp";
    let e = p.request_edit(0., -0.48, true, item).unwrap();
    let before = p.target(0., -0.48);
    for field in [
        "actor", "instance", "world", "command", "position", "target", "revision", "epoch", "face",
        "request",
    ] {
        let mut forged: Value = serde_json::from_str(&e).unwrap();
        forged[field] = json!("other:fake");
        assert_eq!(p.commit_edit(&forged.to_string()), "stale");
        assert_eq!(p.target(0., -0.48), before);
        assert!(p.take_regions().is_empty());
    }
    assert_eq!(p.commit_edit(&e), "ok");
    assert_eq!(p.commit_edit(&e), "stale");
    let stale = p.request_edit(0., -0.48, false, item).unwrap();
    let hit = p.pick(0., -0.48).unwrap();
    p.world.set(hit.block, None).unwrap();
    assert_eq!(p.commit_edit(&stale), "stale");
    let mut other = Play::new(42, false);
    assert!(other.bind_world("local:one"));
    let denied = other.request_edit(0., -0.48, false, item).unwrap();
    assert_eq!(other.commit_edit(&e), "stale");
    assert_eq!(other.commit_edit(&denied), "denied");
    assert!(other.take_regions().is_empty());
    other.close();
    assert!(other.request_edit(0., -0.48, true, item).is_none());
}
