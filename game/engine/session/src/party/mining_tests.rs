//! The network clock pays for work. Reliable edits start and finish it.
use super::*;

const KEY: &str = "player/miner";
const SESSION: &str = "1";

fn join(mut p: Play) -> Play {
    assert!(p.bind_world("local:save:mining"));
    assert!(p.admit("room", KEY, SESSION, "", true));
    p
}

fn pose(p: &mut Play) -> Value {
    serde_json::from_str(&p.pose_for(KEY, SESSION, f32::NAN).unwrap()).unwrap()
}

fn dig(p: &mut Play, slot: &str) -> String {
    let v = pose(p);
    let request = json!({
        "n":v["last"].as_u64().unwrap()+1, "tick":v["tick"], "scope":v["scope"],
        "action":{"edit":{"place":false,"item":slot,"target":v["target"]}}
    });
    p.order(KEY, SESSION, &request.to_string())
}

fn drive(p: &mut Play, mining: bool, pitch: f32) {
    let data = json!({
        "seq":p.party[KEY].drive.seq + 1,"tick":p.clock,"yaw":0,"pitch":pitch,
        "forward":0,"right":0,"jump":false,"mining":mining
    });
    assert!(p.drive(KEY, SESSION, &data.to_string()));
}

#[test]
fn reliable_only_drivers_get_three_steps_per_tick_and_lose_work_on_a_gap() {
    let mut p = join(Play::new(42, false));
    let initial = pose(&mut p)["target"].take();
    assert_eq!(dig(&mut p, "0"), "working");
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 5);
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 0);
    // The first terrain cell takes 54 simulation steps when dug by hand.
    for i in 0..18 {
        assert_eq!(pose(&mut p)["target"], initial);
        assert_eq!(dig(&mut p, "0"), "working");
        assert_eq!(dig(&mut p, "0"), "busy");
        assert_eq!(pose(&mut p)["mining"], (i * 3 + 1) * 100 / 54);
        p.party_tick(true);
    }
    assert_eq!(dig(&mut p, "0"), "ok");
    assert_ne!(pose(&mut p)["target"], initial);
    assert_eq!(pose(&mut p)["mining"], 0);
    assert!(p.party[KEY].items.backpack.iter().all(Option::is_none));
    let drops = &p.sim.drops[&p.instance];
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].stack.item.as_str(), "craftverse:item:dirt");
}

#[test]
fn held_input_cannot_start_or_commit_an_edit_and_does_not_bank_time() {
    let mut p = join(Play::new(42, false));
    let target = pose(&mut p)["target"].take();
    for _ in 0..10 {
        drive(&mut p, true, -0.48);
        p.party_tick(false);
    }
    assert_eq!(pose(&mut p)["mining"], 0);
    drive(&mut p, false, -0.48);
    assert_eq!(dig(&mut p, "0"), "working");
    // The reliable press can arrive before its first held datagram.
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 5);
    for i in 2..=22 {
        for _ in 0..3 {
            drive(&mut p, true, -0.48);
        }
        p.party_tick(false);
        assert_eq!(pose(&mut p)["mining"], (3 * i).min(53) * 100 / 54);
        assert_eq!(pose(&mut p)["target"], target);
    }
    assert!(p.party[KEY].items.backpack.iter().all(Option::is_none));
    assert_eq!(dig(&mut p, "0"), "ok");
    assert_eq!(pose(&mut p)["mining"], 0);
}

#[test]
fn turning_away_releasing_and_expiry_revoke_work_without_waiting_for_an_edit() {
    let mut p = join(Play::new(42, false));
    drive(&mut p, true, -0.48);
    assert_eq!(dig(&mut p, "0"), "working");
    p.party_tick(false);
    drive(&mut p, true, 1.);
    drive(&mut p, true, -0.48);
    assert_eq!(pose(&mut p)["mining"], 0);
    assert_eq!(dig(&mut p, "0"), "working");
    p.party_tick(false);
    drive(&mut p, false, -0.48);
    assert_eq!(pose(&mut p)["mining"], 0);
    drive(&mut p, true, -0.48);
    assert_eq!(dig(&mut p, "0"), "working");
    for _ in 0..6 {
        p.party_tick(false);
    }
    assert_eq!(pose(&mut p)["mining"], 33);
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 0);
}

#[test]
fn held_work_tracks_the_tool_slot_target_revision_and_permissions() {
    let mut p = join(Play::new(42, false));
    drive(&mut p, true, -0.48);
    assert_eq!(dig(&mut p, "0"), "working");
    p.party_tick(false);
    assert_eq!(dig(&mut p, "1"), "working");
    assert_eq!(pose(&mut p)["mining"], 1);
    p.party.get_mut(KEY).unwrap().items.backpack = serde_json::from_value(
        json!([null,{"item":"craftverse:item:spade","count":1,"durability":24}]),
    )
    .unwrap();
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 0);
    assert_eq!(dig(&mut p, "1"), "working");
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 11);
    let block = p.pick(0., -0.48).unwrap().block;
    let cell = p.world.get(block).unwrap();
    p.world.set(block, None).unwrap();
    p.world.set(block, cell).unwrap();
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 0);
    assert_eq!(dig(&mut p, "1"), "working");
    assert!(p.set_member_build(KEY, SESSION, false));
    assert_eq!(pose(&mut p)["mining"], 0);
    assert_eq!(
        p.party[KEY].items.backpack[1].as_ref().unwrap().durability,
        Some(24)
    );
}

#[test]
fn standalone_pack_controls_guest_duration_and_wears_the_tool_once() {
    let mut selection = ecology::tests::selection();
    selection["roots"] = json!({"shoal":"*"});
    selection["packages"].as_array_mut().unwrap().truncate(1);
    let mut p = join(Play::open(42, false, &selection.to_string()).unwrap());
    drive(&mut p, true, -0.48);
    assert_eq!(dig(&mut p, "0"), "working");
    p.party_tick(false);
    assert_eq!(pose(&mut p)["mining"], 75);
    assert_eq!(
        p.party[KEY].items.backpack[0].as_ref().unwrap().durability,
        Some(8)
    );
    assert_eq!(dig(&mut p, "0"), "ok");
    let bag = &p.party[KEY].items.backpack;
    assert_eq!(bag[0].as_ref().unwrap().durability, Some(7));
    assert_eq!(bag[1].as_ref().unwrap().item.as_str(), "shoal:item:salt");
}
