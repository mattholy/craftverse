//! The host swaps personal records, but remote gestures must still pass
//! through the panel protocol with a current actor-specific revision.
use super::*;
use crate::flow::tests::{put, tick};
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

fn patch(p: &mut Play, key: &str) -> Value {
    let session = p.active_session(key).unwrap();
    let text = p.patch_for(key, &session).unwrap();
    assert!(text.len() <= MAX_PATCH);
    let packet: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(packet["last"], p.last_order(key, &session).unwrap());
    assert!(packet.get("panel").is_some());
    packet
}

fn submit(p: &mut Play, key: &str, action: Value, expected: &str) -> String {
    if p.party[key].spent == Some(p.clock) {
        p.party_tick(false);
    }
    let session = p.active_session(key).unwrap();
    let n = p.last_order(key, &session).unwrap() + 1;
    let text = json!({"n":n, "tick":p.clock, "scope":p.instance(), "action":action}).to_string();
    assert_eq!(p.order(key, &session, &text), expected, "{text}");
    assert_eq!(p.last_order(key, &session), Some(n));
    text
}

fn open(p: &mut Play, key: &str) -> Value {
    let session = p.active_session(key).unwrap();
    let pose: Value = serde_json::from_str(&p.pose_for(key, &session, 0.).unwrap()).unwrap();
    let action = json!({"panel":{"open":{"slot":0,"target":pose["target"]}}});
    submit(p, key, action, "ok");
    patch(p, key)["panel"].take()
}

fn gesture(view: &Value, action: Value) -> Value {
    json!({"panel":{"table":{"revision":view["revision"], "action":action}}})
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
fn hopper_and_two_storage_viewers_cannot_double_spend_the_last_item() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    p.items.backpack = serde_json::from_value(json!([
        {"item":"craftverse:item:chest","count":2},
        {"item":WOOD,"count":2}
    ]))
    .unwrap();
    let place = p.request_edit(0., -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&place), "ok");
    p.step(0., 0., 0., false, false, false);
    let [x, y, z] = p.pick(0., -0.48).unwrap().block.0;
    // The hopper is next to the second inventory, while the only stack
    // is in the first. Both players must see the same authoritative order.
    let second = p.request_edit(-0.55, -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&second), "ok");
    p.input.advance();
    let circuit = p.game.circuit.as_ref().unwrap();
    let index = p.materials.initial[&circuit.hopper];
    let interval = usize::from(circuit.interval);
    let hopper = [x + 1, y, z];
    put(&mut p, hopper, Some(index));
    p.track_port(Block(hopper), Some(p.voxel(index)));
    assert_eq!(p.command(p.epoch(), USE), "ok");
    click(&mut p, "backpack", 1, false);
    click(&mut p, "grid", 26, false);
    assert!(p.admit("shared", A, "1", "", true));
    assert!(p.admit("shared", B, "2", "", false));
    let a = open(&mut p, A);
    assert_eq!(a["slots"].as_array().unwrap().len(), 54);
    let take = |view: &Value| gesture(view, json!({"quick":["grid",26]}));
    assert_eq!(a["slots"][26], json!({"item":WOOD,"count":2}));
    assert!(a.get("recipes").is_none());
    let spectator = patch(&mut p, B);
    assert!(spectator["panel"].is_null());
    assert!(!spectator.to_string().contains(WOOD));
    submit(&mut p, B, take(&a), "denied");
    assert!(p.set_member_build(B, "2", true));
    assert!(patch(&mut p, B)["panel"].is_null());
    p.party.get_mut(B).unwrap().yaw = -0.55;
    let b = open(&mut p, B);
    assert_ne!(a["revision"], b["revision"]);
    submit(&mut p, A, take(&b), "rejected");
    tick(&mut p, interval);
    submit(&mut p, A, take(&a), "rejected");
    assert_eq!(
        p.port_at(Block(hopper)).unwrap().cargo[0]
            .as_ref()
            .unwrap()
            .count
            .get(),
        1
    );
    let a = patch(&mut p, A)["panel"].take();
    let b = patch(&mut p, B)["panel"].take();
    assert_eq!(a["slots"], b["slots"]);
    assert_eq!(a["slots"][26]["count"], 1);
    let won = submit(&mut p, A, take(&a), "ok");
    let same_tick = p.clock;
    submit(&mut p, B, take(&b), "rejected");
    assert_eq!(same_tick, p.clock);
    assert_eq!(p.order(A, "1", &won), "ok");
    submit(&mut p, A, take(&a), "rejected");
    for (key, expected) in [(A, 1), (B, 0)] {
        p.member(key, |actor, _| {
            assert!(panel(actor)["slots"][26].is_null());
            assert_eq!(count(actor, WOOD), expected);
        })
        .unwrap();
    }
    assert!(panel(&mut p)["slots"][26].is_null());
    // Reverse the hopper. An insertion through either half starts in the first.
    let ports = &mut p.sim.cycles.get_mut(&p.instance).unwrap().ports;
    ports
        .iter_mut()
        .find(|port| port.at == hopper)
        .unwrap()
        .facing = 2;
    tick(&mut p, interval);
    assert!(p.port_at(Block(hopper)).unwrap().empty());
    let again = patch(&mut p, B)["panel"].take();
    assert_eq!(again["slots"][0]["count"], 1);
    assert_eq!(count(&p, WOOD), 0);
    assert!(p.sim.drops.is_empty());
}

#[test]
fn remote_table_requires_the_aimed_target_and_only_accepts_panel_gestures() {
    let (mut p, _) = fixture();
    assert!(p.admit("shared", A, "1", "", true));
    p.party.get_mut(A).unwrap().items.backpack =
        serde_json::from_value(json!([{"item":WOOD,"count":3}])).unwrap();
    let target = p.target(0., -0.48);
    for (slot, aim, expected) in [
        (9, json!(target), "rejected"),
        (0, json!([]), "stale"),
        (0, json!(vec![0; 6]), "stale"),
    ] {
        let action = json!({"panel":{"open":{"slot":slot,"target":aim}}});
        submit(&mut p, A, action, expected);
        assert!(patch(&mut p, A)["panel"].is_null());
    }
    let view = open(&mut p, A);
    assert_eq!(
        view["recipes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|entry| entry["id"].as_str().unwrap().ends_with("_slab"))
            .count(),
        105
    );
    let recipe = view["recipes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["id"] == "craftverse:recipe:stick")
        .unwrap();
    assert_eq!(recipe["available"], true);
    assert_eq!(recipe["inputs"].as_array().unwrap().len(), 9);
    let lay = gesture(&view, json!({"recipe":recipe["id"]}));
    for bad in [
        json!({"game":"craft"}),
        json!({"game":lay["panel"]}),
        json!({"game":{"table_craft":recipe["id"]}}),
        json!({"panel":{"table_craft":recipe["id"]}}),
        json!({"edit":{"target":target, "place":false, "item":"0"}}),
        gesture(&view, json!({"quick":["chest",0]})),
    ] {
        submit(&mut p, A, bad, "rejected");
    }
    assert_eq!(patch(&mut p, A)["panel"], view);
    submit(&mut p, A, lay, "ok");
    let ready = patch(&mut p, A)["panel"].take();
    assert_eq!(ready["output"]["count"], 4);
    submit(&mut p, A, gesture(&ready, json!("craft")), "ok");
    let made = patch(&mut p, A)["panel"].take();
    assert_eq!(made["cursor"], ready["output"]);
    let close = submit(&mut p, A, json!({"panel":"close"}), "ok");
    assert_eq!(p.order(A, "1", &close), "ok");
    assert!(patch(&mut p, A)["panel"].is_null());
    p.member(A, |actor, _| {
        assert_eq!(count(actor, WOOD), 1);
        assert_eq!(count(actor, "craftverse:item:stick"), 4);
    })
    .unwrap();
}

#[test]
fn stale_panel_cannot_survive_a_restart_replacement_revocation_or_turn() {
    let (mut p, _) = fixture();
    assert!(p.admit("shared", A, "1", "", true));
    p.party.get_mut(A).unwrap().items.backpack =
        serde_json::from_value(json!([{"item":WOOD,"count":3}])).unwrap();
    let first = open(&mut p, A);
    let take = |view: &Value| gesture(view, json!({"click":{"slot":["backpack",0],"right":false}}));
    let click = submit(&mut p, A, take(&first), "ok");
    let held = patch(&mut p, A)["panel"].take();
    assert_eq!(held["cursor"]["count"], 3);
    let records: Value = serde_json::from_str(&p.party_records()).unwrap();
    p.depart(A, "1");
    assert!(p.patch_for(A, "1").is_none());
    assert_returned(&mut p, A, WOOD);

    let (mut p, at) = fixture();
    assert!(p.admit("shared", A, "2", records[A].as_str().unwrap(), true));
    assert_eq!(p.order(A, "2", &click), "ok");
    assert!(patch(&mut p, A)["panel"].is_null());
    assert_returned(&mut p, A, WOOD);
    let restored = open(&mut p, A);
    assert!(restored["revision"].as_u64() > held["revision"].as_u64());
    submit(&mut p, A, take(&first), "rejected");
    let index = p.world.get(at).unwrap().unwrap().id.index() as usize;
    put(&mut p, at.0, None);
    put(&mut p, at.0, Some(index));
    submit(&mut p, A, take(&restored), "rejected");
    assert!(patch(&mut p, A)["panel"].is_null());
    let fresh = open(&mut p, A);
    submit(&mut p, A, take(&restored), "rejected");
    let accepted = submit(&mut p, A, take(&fresh), "ok");
    assert!(p.set_member_build(A, "2", false));
    assert_eq!(p.order(A, "2", &accepted), "ok");
    assert!(patch(&mut p, A)["panel"].is_null());
    assert_returned(&mut p, A, WOOD);
    assert!(p.set_member_build(A, "2", true));
    let fresh = open(&mut p, A);
    submit(&mut p, A, take(&fresh), "ok");
    for (seq, pitch) in [(1, 1.), (2, -0.48)] {
        let drive = json!({"seq":seq,"tick":p.clock,"yaw":0,"pitch":pitch,
                           "forward":0,"right":0,"jump":false});
        assert!(p.drive(A, "2", &drive.to_string()));
    }
    assert!(patch(&mut p, A)["panel"].is_null());
    assert_returned(&mut p, A, WOOD);
}

#[test]
fn survival_guest_places_from_selected_slot_and_smelts_in_world() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    assert!(p.admit("shared", A, "1", "", true));
    p.party.get_mut(A).unwrap().items.backpack = serde_json::from_value(json!([
        {"item":STONE,"count":1},{"item":WOOD,"count":1},
        {"item":"craftverse:item:furnace","count":1}
    ]))
    .unwrap();
    let edit = json!({"edit":{"target":p.target(0.,-0.48),"place":true,"item":"2"}});
    submit(&mut p, A, edit, "ok");
    let empty = open(&mut p, A);
    assert_eq!(empty["kind"], "processing");
    assert!(empty["backpack"][2].is_null() && empty.get("recipes").is_none());
    let quick = |view: &Value, group: &str, i| gesture(view, json!({"quick":[group,i]}));
    submit(&mut p, A, quick(&empty, "backpack", 0), "ok");
    let loaded = patch(&mut p, A)["panel"].take();
    submit(&mut p, A, quick(&loaded, "backpack", 1), "ok");
    let cold = patch(&mut p, A)["panel"].take();
    tick(&mut p, 300);
    submit(&mut p, A, quick(&cold, "grid", 1), "rejected");
    let burning = patch(&mut p, A)["panel"].take();
    assert_eq!(burning["progress"], 50);
    assert!(burning["fuel"].as_u64().unwrap() > 0);
    tick(&mut p, 300);
    let done = patch(&mut p, A)["panel"].take();
    assert_eq!(done["output"]["item"], "craftverse:item:stone");
    submit(&mut p, A, quick(&done, "output", 0), "ok");
    assert!(patch(&mut p, A)["panel"]["output"].is_null());
    assert_eq!(
        p.member(A, |actor, _| count(actor, "craftverse:item:stone")),
        Some(1)
    );
}

#[test]
fn optional_lists_are_bounded_without_truncating_an_entry_or_the_panel() {
    let huge = "木".repeat(MAX_RECIPES_BYTES / 5);
    assert_eq!(
        bounded_list(["ok", &huge], 256, MAX_PALETTE_BYTES),
        json!(["ok"])
    );
    assert_eq!(
        bounded_list(0..MAX_RECIPES + 1, MAX_RECIPES, MAX_RECIPES_BYTES)
            .as_array()
            .unwrap()
            .len(),
        MAX_RECIPES
    );
    assert_eq!(
        bounded_list([&huge, &huge], MAX_RECIPES, MAX_RECIPES_BYTES),
        json!([huge])
    );
    let panel = json!({"revision":7,"slots":[null],"recipes":[huge]});
    let packet = json!({"panel":panel,"edits":["a".repeat(MAX_PATCH - 128)]});
    let encoded = encode_patch(packet).unwrap();
    assert!(encoded.len() <= MAX_PATCH);
    let sent: Value = serde_json::from_str(&encoded).unwrap();
    assert_eq!(sent["panel"], json!({"revision":7,"slots":[null]}));
    assert!(encode_patch(json!({"edits":["a".repeat(MAX_PATCH)]})).is_none());
}

#[test]
fn guest_must_use_the_bottle_ray_and_cannot_fill_twice() {
    let (mut p, at) = fixture();
    let water = p.materials.liquid;
    put(&mut p, at.0, Some(water));
    assert!(p.admit("shared", A, "1", "", true));
    p.party.get_mut(A).unwrap().items.backpack =
        serde_json::from_value(json!([null,{"item":"craftverse:item:glass_bottle","count":2}]))
            .unwrap();
    let pose: Value = serde_json::from_str(&p.pose_for(A, "1", 0.).unwrap()).unwrap();
    let request = |target: &Value| json!({"panel":{"open":{"slot":1,"target":target}}});
    assert_eq!(pose["liquidUse"]["slots"], json!([1]));
    submit(&mut p, A, request(&pose["target"]), "stale");
    let action = request(&pose["liquidUse"]["target"]);
    let receipt = submit(&mut p, A, action, "ok");
    assert_eq!(p.order(A, "1", &receipt), "ok");
    p.member(A, |guest, _| {
        assert_eq!(count(guest, "craftverse:item:glass_bottle"), 1);
        assert_eq!(count(guest, "craftverse:item:water_bottle"), 1);
    })
    .unwrap();
}

#[test]
fn two_guests_cannot_strip_the_same_log_twice() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    p.items.backpack =
        serde_json::from_value(json!([{"item":"craftverse:item:oak_log","count":1}])).unwrap();
    let request = p.request_edit(0., -0.48, true, "0").unwrap();
    assert_eq!(p.commit_edit(&request), "ok");
    let at = p.pick(0., -0.48).unwrap().block;
    for key in [A, B] {
        assert!(p.admit("shared", key, "1", "", true));
        p.party.get_mut(key).unwrap().items.backpack = serde_json::from_value(
            json!([{"item":"craftverse:item:wooden_axe","count":1,"durability":1}]),
        )
        .unwrap();
    }
    let use_log = json!({"panel":{"open":{"slot":0,"target":p.target(0.,-0.48)}}});
    submit(
        &mut p,
        A,
        json!({"game":{"verb":"use","slot":0,"yaw":0,"pitch":-0.48}}),
        "rejected",
    );
    assert!(p.set_member_build(A, "1", false));
    submit(&mut p, A, use_log.clone(), "denied");
    assert!(p.set_member_build(A, "1", true));
    let receipt = submit(&mut p, A, use_log.clone(), "ok");
    assert_eq!(p.order(A, "1", &receipt), "ok");
    submit(&mut p, B, use_log, "rejected");
    assert_eq!(p.block_name(at.0).unwrap().name(), "stripped_oak_log");
    assert!(p.party[A].items.backpack[0].is_none());
    assert_eq!(
        p.party[B].items.backpack[0].as_ref().unwrap().durability,
        Some(1)
    );
    assert!(p.sim.drops.is_empty());
}

#[test]
fn competing_slab_placements_charge_only_the_first_guest() {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    let slab = json!([{"item":"craftverse:item:oak_slab","count":1}]);
    p.items.backpack = serde_json::from_value(slab.clone()).unwrap();
    let request = p.request_edit(0., -1.1, true, "0").unwrap();
    assert_eq!(p.commit_edit(&request), "ok");
    let pitch = -0.94;
    let at = p.pick(0., pitch).unwrap().block;
    assert_eq!(p.block_name(at.0).unwrap().name(), "oak_slab");
    assert_eq!(p.pick(0., pitch).unwrap().normal, [0, 1, 0]);
    for key in [A, B] {
        assert!(p.admit("shared", key, "1", "", true));
        let guest = p.party.get_mut(key).unwrap();
        guest.items.backpack = serde_json::from_value(slab.clone()).unwrap();
        guest.pitch = pitch;
    }
    let action = json!({"edit":{"place":true,"item":"0","target":p.target(0.,pitch)}});
    assert!(p.set_member_build(B, "1", false));
    submit(&mut p, B, action.clone(), "denied");
    assert!(p.set_member_build(B, "1", true));
    let receipt = submit(&mut p, A, action.clone(), "ok");
    assert_eq!(p.order(A, "1", &receipt), "ok");
    submit(&mut p, B, action, "stale");
    assert!(p.world.get(at).unwrap().unwrap().opaque);
    assert!(p.party[A].items.backpack[0].is_none());
    assert_eq!(
        p.party[B].items.backpack[0].as_ref().unwrap().count.get(),
        1
    );
}

#[test]
fn guest_can_craft_from_the_end_of_the_stairs_book() {
    guest_crafts_recipe(
        json!([{"item":"craftverse:item:yellow_wool","count":6}]),
        "_stairs",
        102,
        "craftverse:recipe:yellow_wool_stairs",
        json!({"item":"craftverse:item:yellow_wool_stairs","count":4}),
    );
}

#[test]
fn guest_can_craft_from_the_end_of_the_fence_book() {
    guest_crafts_recipe(
        json!([{"item":"craftverse:item:warped_planks","count":4},{"item":"craftverse:item:stick","count":2}]),
        "_fence",
        14,
        "craftverse:recipe:warped_fence",
        json!({"item":"craftverse:item:warped_fence","count":3}),
    );
}

#[test]
fn guest_can_craft_the_last_fence_gate_in_the_full_book() {
    guest_crafts_recipe(
        json!([{"item":"craftverse:item:warped_planks","count":2},{"item":"craftverse:item:stick","count":4}]),
        "_fence_gate",
        13,
        "craftverse:recipe:warped_fence_gate",
        json!({"item":"craftverse:item:warped_fence_gate","count":1}),
    );
}

#[test]
fn guest_can_craft_doors_with_the_full_book() {
    guest_crafts_recipe(
        json!([{"item":"craftverse:item:warped_planks","count":6}]),
        "_door",
        19,
        "craftverse:recipe:warped_door",
        json!({"item":"craftverse:item:warped_door","count":3}),
    );
}

fn guest_crafts_recipe(items: Value, suffix: &str, count: usize, id: &str, expected: Value) {
    let (mut p, _) = fixture();
    assert!(p.admit("shared", A, "1", "", true));
    p.party.get_mut(A).unwrap().items.backpack = serde_json::from_value(items).unwrap();
    let view = open(&mut p, A);
    let book = view["recipes"].as_array().unwrap();
    let expected_count = p
        .member(A, |actor, _| actor.panel_recipes().unwrap().len())
        .unwrap();
    assert_eq!(book.len(), expected_count);
    assert_eq!(
        book.iter()
            .filter(|r| r["id"].as_str().unwrap().ends_with(suffix))
            .count(),
        count
    );
    let recipe = book.iter().find(|r| r["id"] == id).unwrap();
    assert_eq!(recipe["available"], true);
    submit(
        &mut p,
        A,
        gesture(&view, json!({"recipe":recipe["id"]})),
        "ok",
    );
    let laid = patch(&mut p, A)["panel"].take();
    assert_eq!(laid["output"], expected);
    submit(&mut p, A, gesture(&laid, json!("craft")), "ok");
    let made = patch(&mut p, A)["panel"].take();
    assert_eq!(made["cursor"], laid["output"]);
    assert!(made["slots"].as_array().unwrap().iter().all(Value::is_null));
}

fn entrance(item: &str) -> (Play, Block, Aabb) {
    let mut p = Play::new(42, false);
    assert!(p.bind_world("local:save:shared"));
    while p.stream() {}
    let [x, ground, z] = p.actor.body.origin().0.0;
    let y = ground + 20;
    let floor = p.materials.initial[&p.game.layers.base];
    for i in 0..4 {
        put(&mut p, [x + i, y - 1, z], Some(floor));
    }
    let start = p.game.actor.body(Block([x, y, z])).unwrap();
    p.actor.body = start;
    p.items.backpack = serde_json::from_value(json!([{"item":item,"count":1}])).unwrap();
    let event = p.request_edit(0., -0.68, true, "0").unwrap();
    assert_eq!(p.commit_edit(&event), "ok");
    let at = Block([x + 2, y, z]);
    assert!(p.admit("shared", A, "1", "", true));
    let m = p.party.get_mut(A).unwrap();
    m.actor.body = start;
    m.pitch = -0.51;
    (p, at, start)
}

#[test]
fn guest_torch_recipe_and_non_solid_model() {
    guest_crafts_recipe(
        json!([{"item":"craftverse:item:charcoal","count":1},{"item":"craftverse:item:stick","count":1}]),
        "torch",
        3,
        "craftverse:recipe:torch",
        json!({"item":"craftverse:item:torch","count":4}),
    );
    let (mut p, at, _) = entrance("craftverse:item:torch");
    let packet = patch(&mut p, A);
    assert!(
        packet["models"]
            .as_array()
            .unwrap()
            .contains(&json!([at.0, [[7, 0, 7, 9, 10, 9]]]))
    );
}

#[test]
fn guest_door_order_targets_both_halves_once_and_requires_permission() {
    let (mut p, at, _) = entrance("craftverse:item:oak_door");
    let models = |p: &mut Play| {
        let packet = patch(p, A);
        [at.0, flow::around(at.0)[5]].map(|pos| {
            packet["models"]
                .as_array()
                .unwrap()
                .iter()
                .find(|m| m[0] == json!(pos))
                .unwrap()[1]
                .clone()
        })
    };
    let closed = json!([[0, 0, 0, 3, 16, 16]]);
    assert_eq!(models(&mut p), [closed.clone(), closed.clone()]);
    p.party.get_mut(A).unwrap().pitch = 0.;
    let request = json!({"panel":{"open":{"slot":0,"target":p.target(0.,0.)}}});
    assert!(p.set_member_build(A, "1", false));
    submit(&mut p, A, request.clone(), "denied");
    assert_eq!(models(&mut p), [closed.clone(), closed]);
    assert!(p.set_member_build(A, "1", true));
    let order = submit(&mut p, A, request, "ok");
    assert_eq!(p.order(A, "1", &order), "ok");
    let open = json!([[0, 0, 0, 16, 16, 3]]);
    assert_eq!(models(&mut p), [open.clone(), open]);
}

#[test]
fn guest_gate_changes_shape_without_changing_color_and_respects_occupants() {
    let (mut p, at, start) = entrance("craftverse:item:oak_fence_gate");
    let parts = |p: &mut Play| {
        let packet = patch(p, A);
        packet["models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m[0] == json!(at.0))
            .map(|m| m[1].as_array().unwrap().len())
    };
    assert_eq!(parts(&mut p), Some(5));
    let action = |p: &Play, yaw| json!({"panel":{"open":{"slot":0,"target":p.target(yaw,-0.51)}}});
    let request = action(&p, 0.);
    let order = submit(&mut p, A, request, "ok");
    assert_eq!(p.order(A, "1", &order), "ok");
    assert_eq!(parts(&mut p), Some(8));
    assert!(p.mask_materials("craftverse:block:oak_fence_gate"));
    assert_eq!(parts(&mut p), None);
    let close = action(&p, 0.2);
    p.party.get_mut(A).unwrap().yaw = 0.2;
    assert_eq!(parts(&mut p), Some(8));
    p.actor.body = p.game.actor.body(at).unwrap();
    submit(&mut p, A, close.clone(), "rejected");
    assert_eq!(parts(&mut p), Some(8));
    p.actor.body = start;
    assert!(p.set_member_build(A, "1", false));
    submit(&mut p, A, close.clone(), "denied");
    assert!(p.set_member_build(A, "1", true));
    submit(&mut p, A, close, "ok");
    p.party.get_mut(A).unwrap().yaw = 0.;
    assert_eq!(parts(&mut p), Some(5));
}

#[test]
fn guest_bucket_rechecks_lava_and_only_one_player_collects_it() {
    let (mut p, at) = fixture();
    let lava = p.materials.initial["craftverse:block:lava"];
    put(&mut p, at.0, Some(lava));
    for key in [A, B] {
        assert!(p.admit("shared", key, "1", "", true));
        p.party.get_mut(key).unwrap().items.backpack =
            serde_json::from_value(json!([{"item":"craftverse:item:bucket","count":1}])).unwrap();
    }
    let pose: Value = serde_json::from_str(&p.pose_for(A, "1", 0.).unwrap()).unwrap();
    assert_eq!(pose["liquidUse"]["slots"], json!([0]));
    let action = json!({"panel":{"open":{"slot":0,"target":pose["liquidUse"]["target"]}}});
    let receipt = submit(&mut p, A, action.clone(), "ok");
    assert_eq!(p.order(A, "1", &receipt), "ok");
    submit(&mut p, B, action, "stale");
    assert!(p.block_name(at.0).is_none());
    for (key, item) in [(A, "lava_bucket"), (B, "bucket")] {
        assert_eq!(
            p.party.get(key).unwrap().items.backpack[0]
                .as_ref()
                .unwrap()
                .item
                .name(),
            item
        );
    }
}
