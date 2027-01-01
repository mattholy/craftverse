use super::*;
use serde::{Deserialize, Serialize};

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Mode {
    #[default]
    Base,
    Adventure,
    Spectator,
    Hardcore,
}
impl Mode {
    pub fn base(&self) -> bool {
        *self == Self::Base
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Policy {
    name: Mode,
    dig: bool,
    place: bool,
    items: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Choose {
    mode: Mode,
}
pub(super) fn valid(game: &Game) -> bool {
    let mut seen = BTreeSet::new();
    game.policies.iter().flatten().all(|p| {
        seen.insert(p.name)
            && !p.name.base()
            && (p.name != Mode::Spectator || !(p.dig || p.place || p.items))
    })
}
impl Play {
    pub(super) fn observing(&self) -> bool {
        self.mode == Mode::Spectator
    }
    pub(super) fn supports(&self, name: Mode) -> bool {
        name.base()
            || ((name != Mode::Hardcore || self.rules.life.is_some())
                && self.game.policies.iter().flatten().any(|p| p.name == name))
    }
    pub(super) fn permit(&self) -> Permissions {
        let mut rights = self.permissions;
        if let Some(p) = self
            .game
            .policies
            .iter()
            .flatten()
            .find(|p| p.name == self.mode)
        {
            rights.dig &= p.dig;
            rights.place &= p.place;
            rights.use_items &= p.items;
        }
        rights
    }
    pub(super) fn choices(&self) -> String {
        let mut options = vec![Mode::Base];
        if self.permissions.modes {
            options.extend(
                self.game
                    .policies
                    .iter()
                    .flatten()
                    .map(|p| p.name)
                    .filter(|&m| self.supports(m)),
            );
        }
        serde_json::json!({"active":self.mode,"options":options}).to_string()
    }
    pub(super) fn choose_mode(&mut self, request: Choose) -> bool {
        if !self.permissions.modes
            || self.mode == Mode::Hardcore
            || self.dead()
            || !self.supports(request.mode)
        {
            return false;
        }
        self.cancel_input();
        if self.observing() || request.mode == Mode::Spectator {
            self.velocity = Velocity::default();
            self.flying = request.mode == Mode::Spectator;
        }
        self.mode = request.mode;
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use flow::tests::*;
    fn mode(p: &mut Play, name: &str) -> String {
        p.command(p.epoch(), &serde_json::json!({"mode":name}).to_string())
    }
    #[test]
    fn per_root_restrictions_do_not_elevate_host_grants() {
        for (mut p, item, allow) in [
            (other(), "shoal:item:key", true),
            (Play::new(42, true), "craftverse:item:stone", false),
        ] {
            assert!(p.bind_world("local:save:rules"));
            assert_eq!(mode(&mut p, "hardcore"), "rejected");
            assert_eq!(mode(&mut p, "adventure"), "ok");
            assert!(p.request_edit(0., -0.48, false, item).is_none());
            assert_eq!(p.request_edit(0., -0.48, true, item).is_some(), allow);
            p.set_permissions(Permissions {
                place: false,
                ..Permissions::LOCAL
            });
            assert!(p.request_edit(0., -0.48, true, item).is_none());
            assert_eq!(mode(&mut p, "spectator"), "ok");
            let bag = p.items();
            let at = p.eye();
            p.step(0., 0., 0., true, false, false);
            assert!(p.eye()[1] > at[1]);
            assert!(p.take_regions().is_empty());
            assert_eq!(p.command(p.epoch(), r#""pin""#), "rejected");
            assert!(p.request_edit(0., -0.48, false, item).is_none());
            assert!(!p.inventory_action(r#"{"drop":["backpack",0]}"#));
            assert_eq!(bag, p.items());
            p.set_permissions(Permissions {
                modes: false,
                ..Permissions::LOCAL
            });
            assert_eq!(mode(&mut p, "base"), "rejected");
        }
    }
    #[test]
    fn hardcore_death_survives_reload() {
        let mut p = Play::new(42, false);
        assert_eq!(mode(&mut p, "hardcore"), "ok");
        assert_eq!(mode(&mut p, "base"), "rejected");
        p.hurt(1000);
        assert!(p.dead());
        let mut q = reload(&mut p, Play::new(42, false));
        assert!(q.dead());
        assert_eq!(q.mode, Mode::Hardcore);
        assert_eq!(q.command(q.epoch(), r#""respawn""#), "rejected");
        assert_eq!(mode(&mut q, "spectator"), "rejected");
    }
}
