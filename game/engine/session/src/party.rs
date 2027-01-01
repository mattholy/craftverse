//! Authenticated host adapter. Swap only personal state, never duplicate the journal.
use super::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::mem::swap;

pub(super) struct Member {
    actor: Actor,
    mode: modes::Mode,
    permissions: Permissions,
    items: items::Items,
    journey: travel::Journey,
    atlas: atlas::Atlas,
    input: interaction::Input,
    participant: Option<String>,
    flying: bool,
    grounded: bool,
    vertical: i32,
    pub(super) yaw: f32,
    pitch: f32,
    slots: Value,
    selected: u8,
    pub(super) session: String,
}
impl Member {
    fn swap(&mut self, p: &mut Play) {
        macro_rules! fields { ($($f:ident),*)=>{$(swap(&mut self.$f,&mut p.$f);)*}; }
        fields!(
            actor,
            mode,
            permissions,
            items,
            journey,
            atlas,
            input,
            participant,
            flying,
            grounded,
            vertical
        );
        let target = p.journey.active.as_ref().unwrap_or(&p.start_id);
        if *target != p.instance {
            let d = p.destination(target).expect("validated destination");
            p.change_instance(d);
            p.rebuild();
        }
    }
}
impl Play {
    fn member<T>(&mut self, key: &str, run: impl FnOnce(&mut Play, &mut Member) -> T) -> Option<T> {
        let mut member = self.party.remove(key)?;
        member.swap(self);
        let result = run(self, &mut member);
        member.swap(self);
        self.party.insert(key.to_owned(), member);
        Some(result)
    }
}
#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    /// Called only by the host after proof. Data comes exclusively from its own checkpoint.
    pub fn admit(
        &mut self,
        world: &str,
        key: &str,
        session: &str,
        saved: &str,
        build: bool,
    ) -> bool {
        let actor = format!("player/{:x}", Sha256::digest(format!("{world}/{key}")));
        if !mob::valid_actor(key)
            || self.participant.as_ref() == Some(&actor)
            || self.participant.as_deref() == Some(key)
            || session.is_empty()
            || self.epoch == 0
        {
            return false;
        }
        let rights = Permissions {
            dig: build,
            place: build,
            use_items: build,
            modes: false,
        };
        if let Some(m) = self.party.get_mut(key) {
            m.input.cancel();
            m.session = session.into();
            m.permissions = rights;
            return true;
        }
        if self.party.len() >= 64 {
            return false;
        }
        let Some(body) = self.game.actor.body(self.start_spawn) else {
            return false;
        };
        let mut journey = travel::Journey::default();
        if !self.game.travel.is_empty() {
            journey.active = Some(self.start_id.clone())
        }
        let mut input = interaction::Input::default();
        input.world = self.input.world.clone();
        self.party.insert(
            key.into(),
            Member {
                actor: Actor {
                    body,
                    eye_height: self.actor.eye_height,
                    reach: self.actor.reach,
                },
                items: self.initial.clone(),
                participant: Some(actor),
                permissions: rights,
                journey,
                atlas: Default::default(),
                input,
                mode: Default::default(),
                flying: false,
                grounded: true,
                vertical: 0,
                yaw: 0.,
                pitch: -0.48,
                slots: json!(vec![Value::Null; 9]),
                selected: 0,
                session: session.into(),
            },
        );
        if !saved.is_empty()
            && self
                .member(key, |p, m| {
                    let v = serde_json::from_str::<Value>(saved).ok()?;
                    m.yaw = v["yaw"].as_f64()? as f32;
                    m.pitch = v["pitch"].as_f64()? as f32;
                    m.slots = v["slots"].clone();
                    m.selected = v["selected"].as_u64()?.try_into().ok()?;
                    (m.yaw.is_finite()
                        && m.pitch.is_finite()
                        && p.restore_player(v["body"].as_str()?)
                        && p.restore_items(
                            &json!({"backpack":v["backpack"],"workshop":v["workshop"]}).to_string(),
                        ))
                    .then_some(())
                })
                .flatten()
                .is_none()
        {
            self.party.remove(key);
            return false;
        }
        true
    }
    pub fn active_session(&self, key: &str) -> Option<String> {
        self.party
            .get(key)
            .map(|p| p.session.clone())
            .filter(|s| !s.is_empty())
    }
    pub fn depart(&mut self, key: &str, session: &str) {
        if let Some(m) = self.party.get_mut(key)
            && m.session == session
        {
            m.session.clear();
            m.input.cancel()
        }
    }
    pub fn party_records(&mut self) -> String {
        let mut records = BTreeMap::new();
        for key in self.party.keys().cloned().collect::<Vec<_>>() {
            let data=self.member(&key,|p,m|json!({"yaw":m.yaw,"pitch":m.pitch,"selected":m.selected,"slots":m.slots,"body":p.player(),"backpack":p.items.backpack,"workshop":p.items.workshop}).to_string()).unwrap();
            records.insert(key, data);
        }
        serde_json::to_string(&records).unwrap()
    }
}
