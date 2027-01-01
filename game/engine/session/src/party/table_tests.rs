//! Simulate two authenticated operators through the host's actor swap. The
//! general guest order channel still has no permission to drive these slots.
use super::*;
use crate::table_pack_tests::{click, count, panel};

const A: &str = "player/wood";
const B: &str = "player/stone";
use setup::{STONE, USE, WOOD, fixture, place};

#[cfg(test)]
mod setup {
    use super::*;
    pub(super) const WOOD: &str = "craftverse:item:oak_planks";
    pub(super) const STONE: &str = "craftverse:item:cobblestone";
    pub(super) const USE: &str = r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.48}"#;

    pub(super) fn place(p: &mut Play) -> Block {
        let event = p.request_edit(0., -0.48, true, "0").unwrap();
        assert_eq!(p.commit_edit(&event), "ok");
        let at = p.pick(0., -0.48).unwrap().block;
        assert_eq!(
            p.block_name(at.0).unwrap().as_str(),
            "craftverse:block:crafting_table"
        );
        at
    }

    pub(super) fn fixture() -> (Play, Block) {
        let mut p = Play::new(42, false);
        assert!(p.bind_world("local:save:shared"));
        p.items.backpack = serde_json::from_value(json!([
            {"item":"craftverse:item:crafting_table","count":2}
        ]))
        .unwrap();
        let at = place(&mut p);
        p.step(0., 0., 0., false, false, false);
        (p, at)
    }
}

fn stage(p: &mut Play, key: &str, item: &str) -> Value {
    assert!(p.admit("shared", key, "1", "", true));
    p.member(key, |actor, _| {
        actor.items.backpack = serde_json::from_value(json!([{"item":item,"count":3}])).unwrap();
        assert_eq!(actor.command(actor.epoch(), USE), "ok");
        let empty = panel(actor);
        assert_eq!(empty["slots"], json!(vec![Value::Null; 9]));
        assert!(empty["cursor"].is_null());
        click(actor, "backpack", 0, false);
        click(actor, "grid", 8, true);
        let view = panel(actor);
        assert_eq!(view["slots"][8], json!({"item":item,"count":1}));
        assert_eq!(view["cursor"], json!({"item":item,"count":2}));
        assert_eq!(count(actor, item), 0);
        view
    })
    .unwrap()
}

fn assert_returned(p: &mut Play, key: &str, item: &str) {
    p.member(key, |actor, _| {
        assert_eq!(count(actor, item), 3);
        assert!(panel(actor).is_null());
        assert_eq!(actor.command(actor.epoch(), r#""cancel""#), "ok");
        assert_eq!(count(actor, item), 3);
        assert_eq!(actor.items.backpack.iter().flatten().count(), 1);
    })
    .unwrap();
    assert!(p.sim.drops.is_empty());
}

#[test]
fn shared_table_returns_private_items_on_departure_or_revocation() {
    let (mut p, _) = fixture();
    let wood = stage(&mut p, A, WOOD);
    let stone = stage(&mut p, B, STONE);
    assert_eq!(p.member(A, |actor, _| panel(actor)).unwrap(), wood);
    let panel_action = json!({"table":{
        "revision":wood["revision"],"action":{"quick":["grid",8]}
    }});
    let request = json!({"n":1,"tick":p.clock,"scope":p.instance(),"action":{"game":panel_action}});
    assert_eq!(p.order(A, "1", &request.to_string()), "rejected");
    assert_eq!(p.member(A, |actor, _| panel(actor)).unwrap(), wood);

    // A checkpoint may be taken before either player closes the panel.
    // A fresh room restores both personal records without the old grants.
    let active: Value = serde_json::from_str(&p.party_records()).unwrap();
    let (mut restarted, _) = fixture();
    for (key, item) in [(A, WOOD), (B, STONE)] {
        assert!(restarted.admit("shared", key, "2", active[key].as_str().unwrap(), true));
        assert_returned(&mut restarted, key, item);
    }
    assert_eq!(p.member(A, |actor, _| panel(actor)).unwrap(), wood);
    assert!(p.set_member_build(A, "1", false));
    assert_returned(&mut p, A, WOOD);
    assert_eq!(p.member(B, |actor, _| panel(actor)).unwrap(), stone);
    p.depart(B, "stale");
    assert_eq!(p.member(B, |actor, _| panel(actor)).unwrap(), stone);
    p.depart(B, "1");
    p.depart(B, "1");
    // The disconnected player has no UI left to trigger a lazy close.
    let records: Value = serde_json::from_str(&p.party_records()).unwrap();
    let saved: Value = serde_json::from_str(records[B].as_str().unwrap()).unwrap();
    assert_eq!(saved["backpack"][0], json!({"item":STONE,"count":3}));
    assert_returned(&mut p, B, STONE);
    assert!(p.set_member_build(A, "1", true));
    assert!(p.admit("shared", B, "2", "", true));
    assert_returned(&mut p, A, WOOD);
    assert_returned(&mut p, B, STONE);
    assert_eq!(count(&p, WOOD) + count(&p, STONE), 0);
}

#[test]
fn identical_replacement_invalidates_the_visitors_grant_between_reads() {
    let (mut p, at) = fixture();
    let old = stage(&mut p, A, WOOD);
    for tick in 1..=225 {
        p.step(0., 0., 0., false, false, false);
        let dig = p.request_edit(0., -0.48, false, "0").unwrap();
        assert_eq!(
            p.commit_edit(&dig),
            if tick == 225 { "ok" } else { "working" }
        );
    }
    assert!(p.block_name(at.0).is_none());
    p.step(0., 0., 0., false, false, false);
    assert_eq!(place(&mut p), at);
    p.member(A, |actor, _| {
        assert!(panel(actor).is_null());
        assert_eq!(count(actor, WOOD), 3);
        assert_eq!(actor.command(actor.epoch(), USE), "ok");
        let reopened = panel(actor);
        assert!(reopened["cursor"].is_null());
        assert_eq!(reopened["slots"], json!(vec![Value::Null; 9]));
        // A stale click would pick up the returned planks from the new view.
        let click = json!({"table":{"revision":old["revision"],
            "action":{"click":{"slot":["backpack",0],"right":false}}}});
        assert_eq!(actor.command(actor.epoch(), &click.to_string()), "rejected");
        assert_eq!(panel(actor), reopened);
    })
    .unwrap();
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(
        drops[0].stack.item.as_str(),
        "craftverse:item:crafting_table"
    );
    assert_eq!(drops[0].stack.count.get(), 1);
    assert_eq!(count(&p, WOOD), 0);
}

#[test]
fn leaving_reach_returns_cursor_and_grid_once_even_after_walking_back() {
    let (mut p, _) = fixture();
    stage(&mut p, A, WOOD);
    p.member(A, |actor, _| {
        let before = actor.actor.body;
        let [x, y, z] = actor.spawn_point.0;
        actor.actor.body = actor.game.actor.body(Block([x, y + 15, z])).unwrap();
        assert!(panel(actor).is_null());
        assert_eq!(count(actor, WOOD), 3);
        actor.actor.body = before;
        assert!(panel(actor).is_null());
        assert_eq!(actor.command(actor.epoch(), USE), "ok");
        assert_eq!(actor.command(actor.epoch(), r#""cancel""#), "ok");
    })
    .unwrap();
    assert_returned(&mut p, A, WOOD);
}

#[test]
fn two_storage_viewers_cannot_both_take_the_last_item() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:chest","count":1},
        {"item":WOOD,"count":1}
    ]))
    .unwrap();
    let place = p.request_edit(0., -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&place), "ok");
    p.step(0., 0., 0., false, false, false);
    assert_eq!(p.command(p.epoch(), USE), "ok");
    click(&mut p, "backpack", 1, false);
    click(&mut p, "grid", 26, false);
    let mut requests = vec![];
    for key in [A, B] {
        assert!(p.admit("shared", key, "1", "", true));
        p.member(key, |actor, _| {
            assert_eq!(actor.command(actor.epoch(), USE), "ok");
            let before = panel(actor);
            assert_eq!(before["slots"][26], json!({"item":WOOD,"count":1}));
            requests.push(
                json!({"table":{"revision":before["revision"],
                "action":{"quick":["grid",26]}}})
                .to_string(),
            );
        })
        .unwrap();
    }
    assert_ne!(requests[0], requests[1]);
    for (key, index, outcome) in [
        (A, 1, "rejected"),
        (A, 0, "ok"),
        (B, 1, "rejected"),
        (A, 0, "rejected"),
    ] {
        p.member(key, |actor, _| {
            assert_eq!(actor.command(actor.epoch(), &requests[index]), outcome);
        })
        .unwrap();
    }
    for (key, expected) in [(A, 1), (B, 0)] {
        p.member(key, |actor, _| {
            assert!(panel(actor)["slots"][26].is_null());
            assert_eq!(count(actor, WOOD), expected);
        })
        .unwrap();
    }
    assert!(panel(&mut p)["slots"][26].is_null());
    assert_eq!(count(&p, WOOD), 0);
    assert!(p.sim.drops.is_empty());
}
