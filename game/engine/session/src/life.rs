use super::*;
use craftverse_engine::{
    inventory::{Slot, take},
    workshop::vitals::{Growth, Life, Need},
};
use items::Rules;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Meter {
    value: u16,
    elapsed: u16,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct State {
    #[serde(default, skip_serializing_if = "Cold::clear")]
    cold: Cold,
    values: BTreeMap<StableId, Meter>,
    falling: u32,
    resting: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) head: Slot,
    pub(super) gear: Slot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) legs: Slot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) feet: Slot,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) offhand: Slot,
    pub(super) xp: u16,
    pub(super) claimed: bool,
    effects: BTreeMap<StableId, ActiveEffect>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Cold {
    exposure: u16,
    elapsed: u16,
}
impl Cold {
    pub fn clear(&self) -> bool {
        self.exposure == 0 && self.elapsed == 0
    }
    pub fn valid(&self) -> bool {
        self.exposure <= 3600 && self.elapsed < 600 && (self.exposure != 0 || self.elapsed == 0)
    }
    pub fn advance(&mut self, rule: Option<craftverse_engine::workshop::Freezing>) -> u16 {
        let Some(cold) = rule else {
            self.exposure = self.exposure.saturating_sub(2);
            self.elapsed = 0;
            return 0;
        };
        if self.exposure < cold.delay {
            self.exposure += 1;
            self.elapsed = 0;
            if self.exposure < cold.delay {
                return 0;
            }
        } else {
            self.exposure = cold.delay;
            self.elapsed += 1;
            if self.elapsed < cold.interval {
                return 0;
            }
            self.elapsed = 0;
        }
        cold.damage
    }
}
impl State {
    pub(super) fn armor(&self) -> [&Slot; 4] {
        [&self.head, &self.gear, &self.legs, &self.feet]
    }
    pub(super) fn armor_mut(&mut self) -> [&mut Slot; 4] {
        [
            &mut self.head,
            &mut self.gear,
            &mut self.legs,
            &mut self.feet,
        ]
    }
    pub fn new(r: &Rules) -> Option<Self> {
        Some(Self::from_spec(r, r.life.as_ref()?))
    }
    pub(super) fn from_spec(r: &Rules, spec: &Life) -> Self {
        let mut s = Self::default();
        for (_, id) in spec.roles() {
            s.values.insert(
                id.clone(),
                Meter {
                    value: r.catalog.attribute(id).initial.get(),
                    elapsed: 0,
                },
            );
        }
        s
    }
    pub fn valid(&self, r: &Rules, life: &Life) -> bool {
        let valid_growth = match &life.growth {
            None => self.xp == 0 && !self.claimed,
            Some(Growth::Experience) => !self.claimed,
            Some(Growth::Reward { threshold, .. }) => self.claimed || self.xp < threshold.get(),
        };
        valid_growth
            && self.cold.valid()
            && self.sources_valid(r)
            && self.values.len() == life.roles().count()
            && life.roles().all(|(_, id)| {
                self.values.get(id).is_some_and(|m| {
                    m.value <= self.max(r, id) && m.elapsed < self.interval(life, id, m.value)
                })
            })
    }
    fn interval(&self, life: &Life, id: &StableId, value: u16) -> u16 {
        if let Some(s) = &life.stamina
            && &s.id == id
        {
            return s.interval.get();
        }
        for n in life.hunger.iter().chain(&life.air) {
            if &n.id == id {
                return if value == 0 {
                    n.period.get()
                } else {
                    n.interval.get()
                };
            }
        }
        1
    }
    fn max(&self, r: &Rules, id: &StableId) -> u16 {
        let mut max = r.catalog.attribute(id).max.get();
        for stack in self.armor().into_iter().flatten() {
            if let Some(e) = r.catalog.equipment(&stack.item)
                && &e.attribute == id
            {
                max = max.saturating_add(e.bonus.map_or(0, |n| n.get()));
            }
        }
        for (key, a) in &self.effects {
            let e = r.catalog.effect(key).unwrap();
            if &e.attribute == id {
                max = max.saturating_add(e.bonus.get().saturating_mul(u16::from(a.layers)))
            }
        }
        max
    }
    pub fn view(&self, r: &Rules) -> serde_json::Value {
        let mut view = serde_json::json!({});
        for (name, id) in r.life.as_ref().unwrap().roles() {
            view[name] = serde_json::json!([self.values[id].value, self.max(r, id)]);
        }
        view
    }
    pub fn eat(&mut self, r: &Rules, slot: &mut Slot) -> Option<()> {
        let food = r.catalog.food(&slot.as_ref()?.item)?;
        let mut changed = if let Some(id) = &food.effect {
            self.apply_effect(r, id)?
        } else {
            false
        };
        for (id, n) in &food.restore {
            let max = self.max(r, id);
            if let Some(m) = self.values.get_mut(id)
                && m.value < max
            {
                m.value = m.value.saturating_add(n.get()).min(max);
                m.elapsed = 0;
                changed = true;
            }
        }
        changed.then_some(())?;
        take(slot, 1)?;
        Some(())
    }
    fn drain(&mut self, n: &Need) -> u16 {
        let m = self.values.get_mut(&n.id).unwrap();
        m.elapsed += 1;
        if m.value == 0 && m.elapsed == n.period.get() {
            m.elapsed = 0;
            return n.damage.get();
        }
        if m.value > 0 && m.elapsed == n.interval.get() {
            m.elapsed = 0;
            m.value -= 1;
        }
        0
    }
    fn advance(
        &mut self,
        r: &Rules,
        airless: bool,
        wet: bool,
        moved: bool,
        down: u32,
        landed: bool,
    ) {
        let spec = r.life.as_ref().unwrap();
        let count = self.effects.len();
        self.effects.retain(|_, a| {
            a.remaining -= 1;
            a.remaining > 0
        });
        if count != self.effects.len() {
            self.clamp(r)
        }
        let mut damage = 0u16;
        if let Some(n) = &spec.hunger {
            damage = self.drain(n)
        }
        if let Some(n) = &spec.air {
            if airless {
                damage = damage.saturating_add(self.drain(n))
            } else {
                let max = self.max(r, &n.id);
                let m = self.values.get_mut(&n.id).unwrap();
                m.value = max;
                m.elapsed = 0;
            }
        }
        if let Some(s) = &spec.stamina {
            let max = self.max(r, &s.id);
            let m = self.values.get_mut(&s.id).unwrap();
            if self.resting == moved {
                self.resting = !moved;
                m.elapsed = 0
            }
            m.elapsed += 1;
            if m.elapsed == s.interval.get() {
                m.elapsed = 0;
                m.value = if moved {
                    m.value.saturating_sub(1)
                } else {
                    m.value.saturating_add(1).min(max)
                };
            }
        }
        if let Some(f) = &spec.fall {
            if wet || airless {
                self.falling = 0
            } else {
                self.falling = self.falling.saturating_add(down);
                if landed {
                    let blocks = (self.falling / UNIT as u32).min(u32::from(u16::MAX)) as u16;
                    damage = damage.saturating_add(
                        blocks.saturating_sub(f.safe).saturating_mul(f.damage.get()),
                    );
                    self.falling = 0;
                }
            }
        }
        let hp = self.values.get_mut(&spec.health).unwrap();
        hp.value = hp.value.saturating_sub(damage);
    }
}

impl Play {
    pub(super) fn exhausted(&self) -> bool {
        self.rules
            .life
            .as_ref()
            .and_then(|s| s.stamina.as_ref())
            .is_some_and(|s| self.items.workshop.life.as_ref().unwrap().values[&s.id].value == 0)
    }
    pub(super) fn in_void(&self) -> bool {
        self.algorithm == Algorithm::Islands
            && self.actor.body.origin().0.0[1] <= self.bounds.heights().start + 1
    }
    pub(super) fn submerged(&self, height: i32) -> bool {
        self.at_height(height).liquid.is_some()
    }
    pub(super) fn insulated_feet(&self) -> bool {
        self.items
            .workshop
            .life
            .as_ref()
            .and_then(|s| s.feet.as_ref())
            .and_then(|s| self.rules.catalog.equipment(&s.item))
            .is_some_and(|e| e.insulated)
    }
    pub(super) fn metabolism(&mut self, delta: [i32; 3]) -> bool {
        if self.rules.life.is_none() {
            return false;
        }
        if self.in_void() {
            let life = self.rules.life.as_ref().unwrap();
            self.items
                .workshop
                .life
                .as_mut()
                .unwrap()
                .values
                .get_mut(&life.health)
                .unwrap()
                .value = 0;
            return true;
        }
        self.material_contact();
        self.material_hazard(delta[1]);
        let wet = self.submerged(0);
        let submerged = self.submerged(self.actor.eye_height) || (wet && self.gas_exposure());
        let cold = self
            .at_height(0)
            .freeze
            .or_else(|| self.at_height(self.actor.eye_height).freeze);
        let state = self.items.workshop.life.as_mut().unwrap();
        let protected = cold.is_some()
            && state.armor().into_iter().flatten().any(|s| {
                self.rules
                    .catalog
                    .equipment(&s.item)
                    .is_some_and(|e| e.insulated)
            });
        let damage = state.cold.advance(cold.filter(|_| !protected));
        if damage > 0 {
            let hp = state
                .values
                .get_mut(&self.rules.life.as_ref().unwrap().health)
                .unwrap();
            hp.value = hp.value.saturating_sub(damage);
        }
        state.advance(
            &self.rules,
            submerged,
            wet,
            delta[0] != 0 || delta[2] != 0,
            delta[1].min(0).unsigned_abs(),
            self.grounded,
        );
        true
    }
}

#[test]
fn hunger_food_air_landing_and_checkpoint_boundaries() {
    let mut p = Play::new(42, false);
    let hp = |p: &Play| {
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:heart"].value
    };
    let step = |p: &mut Play, air, down, landed| {
        p.items
            .workshop
            .life
            .as_mut()
            .unwrap()
            .advance(&p.rules, air, false, false, down, landed);
    };
    step(&mut p, false, 3072, true);
    assert_eq!(hp(&p), 20);
    step(&mut p, false, 4096, true);
    assert_eq!(hp(&p), 18);
    step(&mut p, false, 5000, false);
    step(&mut p, true, 5000, true);
    assert_eq!(hp(&p), 18);
    for _ in 1..659 {
        step(&mut p, true, 0, false)
    }
    let checkpoint = p.items();
    for _ in 0..12 {
        let _ = p.inventory_view();
    }
    assert_eq!(p.items(), checkpoint);
    assert_eq!(hp(&p), 18);
    step(&mut p, true, 0, false);
    assert_eq!(hp(&p), 16);
    step(&mut p, false, 0, false);
    assert_eq!(
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:breath"].value,
        10
    );
    assert!(p.restore_items(&checkpoint));
    step(&mut p, true, 0, false);
    assert_eq!(hp(&p), 16);
    for _ in 0..22000 {
        step(&mut p, false, 0, false)
    }
    assert_eq!(
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:satiety"].value,
        0
    );
    assert!(hp(&p) < 16);
    p.items.backpack.resize(1, None);
    p.items.backpack[0] =
        serde_json::from_str(r#"{"item":"craftverse:item:bulb","count":16}"#).unwrap();
    assert!(p.inventory_action(r#"{"eat":0}"#));
    assert_eq!(
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:satiety"].value,
        4
    );
    while p.inventory_action(r#"{"eat":0}"#) {}
    let full = p.items();
    assert!(!p.inventory_action(r#"{"eat":0}"#));
    assert_eq!(p.items(), full);
    assert_eq!(hp(&p), 20);
    for _ in 0..600 {
        p.items
            .workshop
            .life
            .as_mut()
            .unwrap()
            .advance(&p.rules, false, false, true, 0, true)
    }
    assert!(!p.exhausted());
    assert!(!p.inventory_view().contains("stamina"));
    assert!(!p.items().contains("craftverse:attribute:energy"));
    for _ in 0..30 {
        step(&mut p, false, 0, true)
    }
    assert!(!p.exhausted());
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActiveEffect {
    layers: u8,
    remaining: u16,
}
impl State {
    fn sources_valid(&self, r: &Rules) -> bool {
        self.offhand.as_ref().is_none_or(|s| r.catalog.valid(s))
            && self.armor().iter().enumerate().all(|(i, slot)| {
                slot.as_ref().is_none_or(|g| {
                    r.catalog.valid(g)
                        && r.catalog.equipment(&g.item).is_some_and(|e| {
                            e.slot as usize == i && self.values.contains_key(&e.attribute)
                        })
                })
            })
            && self.effects.len() <= 16
            && self.effects.iter().all(|(id, a)| {
                r.catalog.effect(id).is_some_and(|e| {
                    self.values.contains_key(&e.attribute)
                        && (1..=e.layers).contains(&a.layers)
                        && (1..=e.ticks.get()).contains(&a.remaining)
                })
            })
    }
    pub(super) fn clamp(&mut self, r: &Rules) {
        for (_, id) in r.life.as_ref().unwrap().roles() {
            let cap = self.max(r, id);
            let m = self.values.get_mut(id).unwrap();
            m.value = m.value.min(cap);
        }
    }
    pub fn equip(&mut self, r: &Rules, slot: &mut Slot) -> Option<()> {
        let e = r.catalog.equipment(&slot.as_ref()?.item)?;
        self.values.get(&e.attribute)?;
        std::mem::swap(self.armor_mut()[e.slot as usize], slot);
        self.clamp(r);
        Some(())
    }
    pub fn unequip(&mut self, r: &Rules, bag: &mut [Slot]) -> Option<()> {
        let empty = bag.iter_mut().find(|s| s.is_none())?;
        *empty = Some(self.armor_mut().into_iter().find_map(Option::take)?);
        self.clamp(r);
        Some(())
    }
    pub fn dispel(&mut self, r: &Rules, id: &StableId) -> Option<()> {
        self.effects.remove(id)?;
        self.clamp(r);
        Some(())
    }
    fn apply_effect(&mut self, r: &Rules, id: &StableId) -> Option<bool> {
        let spec = r.catalog.effect(id)?;
        self.values.get(&spec.attribute)?;
        if self.effects.len() == 16 && !self.effects.contains_key(id) {
            return None;
        }
        let active = self.effects.entry(id.clone()).or_insert(ActiveEffect {
            layers: 0,
            remaining: 0,
        });
        let changed = active.layers < spec.layers || active.remaining < spec.ticks.get();
        active.layers = (active.layers + 1).min(spec.layers);
        active.remaining = spec.ticks.get();
        Some(changed)
    }
}

#[test]
fn equipment_and_effect_sources_are_not_baked_into_saves() {
    let mut p = legacy::p10(false);
    let cap = |p: &Play| {
        serde_json::from_str::<serde_json::Value>(&p.inventory_view()).unwrap()["vitals"]["stamina"]
            [1]
        .as_u64()
        .unwrap()
    };
    p.items.backpack = serde_json::from_str(
        r#"[{"item":"craftverse:item:sash","count":1},{"item":"craftverse:item:bulb","count":4}]"#,
    )
    .unwrap();
    assert!(!p.inventory_action(r#"{"equip":1}"#));
    assert!(p.inventory_action(r#"{"equip":0}"#));
    assert_eq!(cap(&p), 26);
    for expected in [29, 32] {
        assert!(p.inventory_action(r#"{"eat":1}"#));
        assert_eq!(cap(&p), expected);
    }
    assert!(!p.inventory_action(r#"{"eat":1}"#));
    let save = p.items();
    let mut q = legacy::p10(false);
    assert!(!q.restore_items(&save.replace("craftverse:effect:wind", "craftverse:effect:missing")));
    assert!(!q.restore_items(&save.replace("\"layers\":2", "\"layers\":3")));
    assert!(!q.restore_items(&save.replace("\"remaining\":1800", "\"remaining\":0")));
    for _ in 0..2 {
        assert!(q.restore_items(&save));
        assert_eq!(cap(&q), 32)
    }
    assert!(q.inventory_action(r#"{"dispel":"craftverse:effect:wind"}"#));
    assert!(!q.inventory_action(r#"{"dispel":"craftverse:effect:wind"}"#));
    assert_eq!(cap(&q), 26);
    assert!(q.inventory_action(r#""unequip""#));
    assert_eq!(cap(&q), 20);
    assert!(q.restore_items(&save));
    for _ in 0..1799 {
        q.step(0., 0., 0., false, false, false);
    }
    assert_eq!(cap(&q), 32);
    assert!(p.restore_items(&q.items()));
    p.step(0., 0., 0., false, false, false);
    assert_eq!(cap(&p), 26);
    assert!(p.inventory_action(r#""unequip""#));
    assert_eq!(cap(&p), 20);
}

impl State {
    pub(super) fn gain_amount(&mut self, r: &Rules, bag: &mut [Slot], amount: u32) -> bool {
        let Some(growth) = r.growth() else {
            return true;
        };
        self.xp = self
            .xp
            .saturating_add(amount.try_into().unwrap_or(u16::MAX));
        if let Growth::Reward { threshold, reward } = growth
            && !self.claimed
            && self.xp >= threshold.get()
        {
            let mut reward = Some(reward.clone());
            let limit = r.catalog.limit(&reward);
            craftverse_engine::inventory::deposit(&mut reward, bag, limit);
            if reward.is_some() {
                return false;
            }
            self.claimed = true;
        }
        true
    }
}

#[cfg(test)]
impl Play {
    pub(super) fn reward_fixture() -> Self {
        use serde_json::{Value, json};
        let pack = craftverse_content::official_package("reward-fixture");
        let mut files: BTreeMap<_, _> = pack.files.iter().map(|f| (f.path, f.json)).collect();
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path]).unwrap();
        book["starts"][0]["life"]["growth"] = json!({
            "threshold":2,"reward":{"item":"craftverse:item:glowstone","count":1}
        });
        let data = book.to_string();
        files.insert(path, &data);
        let selection = json!({"root":"craftverse","roots":{"craftverse":"*"},"packages":[{
            "manifest":pack.manifest,"digest":pack.digest,"files":files,
            "game":include_str!("../../../content/game.json")
        }]});
        Play::open(42, false, &selection.to_string()).unwrap()
    }
}

#[test]
fn growth_rejects_unknown_modes_and_invalid_rewards_and_can_be_omitted() {
    use serde_json::{Value, json};
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let file = "data/workshop.json";
    let source = &selection["packages"][0]["files"][file];
    let mut book: Value = serde_json::from_str(source.as_str().unwrap()).unwrap();
    let open = |book: &Value| {
        let mut selection = selection.clone();
        selection["packages"][0]["files"][file] = json!(book.to_string());
        Play::open(42, false, &selection.to_string())
    };
    let original = open(&book).unwrap();
    let view: Value = serde_json::from_str(&original.inventory_view()).unwrap();
    assert_eq!(view["growth"], 2);
    assert_eq!(view["experienceOnly"], false);
    let reward = book["starts"][0]["life"]["growth"]["reward"].clone();
    for bad in [
        json!("other"),
        json!({"experience":null}),
        json!({"threshold":0,"reward":reward}),
        json!({"threshold":2,"reward":reward,"extra":0}),
        json!({"threshold":1,"reward":{"item":"shoal:item:missing","count":1}}),
    ] {
        book["starts"][0]["life"]["growth"] = bad.clone();
        assert!(open(&book).is_none(), "{bad}");
    }
    book["starts"][0]["life"]
        .as_object_mut()
        .unwrap()
        .remove("growth");
    let mut disabled = open(&book).unwrap();
    let view: Value = serde_json::from_str(&disabled.inventory_view()).unwrap();
    assert!(view["growth"].is_null());
    assert_eq!(view["experienceOnly"], false);
    let state = disabled.items.workshop.life.as_mut().unwrap();
    assert!(state.gain_amount(&disabled.rules, &mut disabled.items.backpack, 5));
    assert_eq!(state.xp, 0);
    let mut invalid: Value = serde_json::from_str(&disabled.items()).unwrap();
    invalid["workshop"]["life"]["xp"] = json!(1);
    assert!(!disabled.restore_items(&invalid.to_string()));
}

impl Play {
    pub(super) fn dead(&self) -> bool {
        self.rules.life.as_ref().is_some_and(|l| {
            self.items.workshop.life.as_ref().unwrap().values[&l.health].value == 0
        })
    }
}

impl Play {
    pub(super) fn hurt(&mut self, amount: u16) {
        let (Some(spec), Some(state), Some(c)) = (
            &self.rules.life,
            &mut self.items.workshop.life,
            &self.game.combat,
        ) else {
            return;
        };
        let damage = amount.saturating_sub(if state.armor().iter().any(|slot| slot.is_some()) {
            c.guard
        } else {
            0
        });
        let hp = state.values.get_mut(&spec.health).unwrap();
        hp.value = hp.value.saturating_sub(damage);
    }
}
#[test]
fn combat_gear_reduces_incoming_damage() {
    let mut p = Play::new(42, false);
    p.hurt(4);
    let hp = |p: &Play| {
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:heart"].value
    };
    let after = hp(&p);
    p.items.workshop.life.as_mut().unwrap().gear =
        Some(serde_json::from_str(r#"{"item":"craftverse:item:sash","count":1}"#).unwrap());
    p.hurt(4);
    assert_eq!(hp(&p), after - 2);
}

#[test]
fn powder_snow_boot_support_sinking_freeze_and_checkpoint() {
    use crate::flow::tests::{put, reload};
    let mut p = Play::new(42, false);
    let save = "local:save:powder";
    assert!(p.bind_world(save));
    let [x, y, z] = p.actor.body.origin().0.0;
    let y = y + 10;
    let snow = p.materials.initial["craftverse:block:powder_snow"];
    let base = p.materials.initial["craftverse:block:cobblestone"];
    put(&mut p, [x, y - 1, z], Some(base));
    put(&mut p, [x, y, z], Some(snow));
    let top = Block([x, y + 1, z]);
    p.actor.body = p.game.actor.body(top).unwrap();
    p.items.backpack =
        serde_json::from_str(r#"[{"item":"craftverse:item:leather_boots","count":1}]"#).unwrap();
    assert!(p.inventory_action(r#"{"equip":0}"#));
    let hp = |p: &Play| {
        p.items.workshop.life.as_ref().unwrap().values["craftverse:attribute:heart"].value
    };
    let advance = |p: &mut Play, n, lower| {
        for _ in 0..n {
            p.step(0., 0., 0., false, lower, false);
        }
    };
    advance(&mut p, 60, false);
    assert_eq!(p.actor.body.origin().0, top);
    assert!(p.grounded);
    advance(&mut p, 90, true);
    assert_eq!(p.actor.body.origin().0, Block([x, y, z]));
    assert!(p.items.workshop.life.as_ref().unwrap().cold.clear());
    assert!(p.inventory_action(r#""unequip""#));
    advance(&mut p, 419, false);
    assert_eq!(hp(&p), 20);
    let mut q = reload(&mut p, Play::new(42, false));
    assert!(q.bind_world(save));
    advance(&mut q, 1, false);
    assert_eq!(hp(&q), 19);
    advance(&mut q, 120, false);
    assert_eq!(hp(&q), 18);
    assert!(!q.submerged(0));
    assert!(q.inventory_action(r#"{"equip":0}"#));
    advance(&mut q, 210, false);
    assert!(q.items.workshop.life.as_ref().unwrap().cold.clear());
    assert_eq!(hp(&q), 18);
}
