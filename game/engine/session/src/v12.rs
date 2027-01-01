//! Explicit reader for the unlocked v12 surface format only.
use super::*;
use craftverse_engine::registry::StateRef;
type OldEdit = ([i64; 3], Option<(String, BlockState)>);

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
impl Play {
    pub fn legacy_recipe(&self) -> Option<String> {
        (self.game.template.as_str() == "craftverse:template:standard"
            && self.instance.as_str() == "craftverse:world:overworld"
            && self.lock.packages.len() == 1)
            .then(|| self.generator.manifest().unwrap())
    }
    pub fn upgrade_region(&self, data: &str) -> Option<String> {
        self.legacy_recipe()?;
        let old: Vec<OldEdit> = serde_json::from_str(data).ok()?;
        if serde_json::to_string(&old).ok()? != data {
            return None;
        }
        let mut cells = vec![];
        for (xyz, value) in old {
            let state = if let Some((name, old)) = value {
                if !matches!(
                    name.as_str(),
                    "grass"
                        | "rock"
                        | "soil"
                        | "sand"
                        | "snow"
                        | "cedar"
                        | "leaves"
                        | "brick"
                        | "lamp"
                        | "slate"
                ) {
                    return None;
                }
                let state = StateRef {
                    id: StableId::new("craftverse", "block", &name).ok()?,
                    properties: BTreeMap::from([(
                        "facing".into(),
                        serde_json::to_value(old.facing).ok()?.as_str()?.into(),
                    )]),
                };
                if self.materials.resolve(&state)?.state != Some(old) {
                    return None;
                }
                Some(state)
            } else {
                None
            };
            cells.push((xyz, state));
        }
        serde_json::to_string(&(self.instance.as_str(), cells)).ok()
    }
}
