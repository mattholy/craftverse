use super::model_tests::{brick_pack, platform};
use super::*;
use crate::flow::tests::{put, reload};
use serde_json::{Value, json};

#[test]
fn addon_and_standalone_containers_exchange_atomically() {
    for (ns, liquid) in [
        ("bay", "craftverse:block:water"),
        ("shoal", "shoal:block:brine"),
    ] {
        let mut selection = brick_pack(ns == "bay", "cube", &[json!({})]);
        let files = &mut selection["packages"][0]["files"];
        let vial = format!("{ns}:item:vial");
        let sample = format!("{ns}:item:sample");
        let base = format!("{ns}:block:base_tile");
        let finish = format!("{ns}:block:patina");
        for (id, tint) in [(&base, 90), (&finish, 190)] {
            let tile = json!({"id":id,"name":"Tile","definition":{
                "model":"cube","collision":"full","initial":{},"queue":"opaque",
                "color":[42,tint,80],"states":[{"properties":{},"brightness":0}]}});
            files[format!("data/blocks/{}.json", id.split(':').next_back().unwrap())] =
                json!(tile.to_string());
        }
        let path = "data/workshop.json";
        let mut book: Value = serde_json::from_str(files[path].as_str().unwrap()).unwrap();
        book["items"].as_array_mut().unwrap().extend([
            json!({"id":vial,"limit":16}),
            json!({"id":sample,"limit":1}),
        ]);
        let fill = json!({"item":vial,"block":liquid,"output":sample});
        let apply = json!({"item":sample,"block":base,"result":finish,"output":vial});
        let open = |rules: Value| {
            let mut s = selection.clone();
            let mut b = book.clone();
            b["gathering"]["exchanges"] = rules;
            s["packages"][0]["files"][path] = json!(b.to_string());
            Play::open(42, false, &s.to_string())
        };
        assert!(open(json!([fill, fill])).is_none());
        let mut invalid = apply.clone();
        invalid["result"] = json!(liquid);
        assert!(open(json!([invalid])).is_none());
        let start = || open(json!([fill, apply])).unwrap();
        let mut p = start();
        assert!(p.bind_world("local:save:exchange"));
        let [x, y, z] = platform(&mut p);
        let at = [x + 2, y, z];
        let water = p.materials.liquid;
        let tile = p.materials.initial[base.as_str()];
        put(&mut p, at, Some(water));
        let use_item = |p: &mut Play| {
            p.command(
                p.epoch(),
                r#"{"verb":"use","slot":0,"yaw":0,"pitch":-0.51}"#,
            )
        };
        let stack = serde_json::from_value(json!({"item":vial,"count":2})).unwrap();
        p.items.backpack = vec![Some(stack); p.rules.capacity];
        let before = p.items();
        assert_eq!(use_item(&mut p), "full");
        assert_eq!(p.items(), before);
        p.items.backpack[0].as_mut().unwrap().count = std::num::NonZeroU16::MIN;
        assert_eq!(use_item(&mut p), "ok");
        assert_eq!(p.items.backpack[0].as_ref().unwrap().item.as_str(), sample);
        p.input.advance();
        put(&mut p, at, Some(tile));
        p.set_permissions(Permissions {
            place: false,
            ..Permissions::LOCAL
        });
        assert_eq!(use_item(&mut p), "rejected");
        assert_eq!(p.block_name(at).unwrap().as_str(), base);
        p.set_permissions(Permissions::LOCAL);
        assert_eq!(use_item(&mut p), "ok");
        let q = reload(&mut p, start());
        assert_eq!(q.block_name(at).unwrap().as_str(), finish);
        assert_eq!(q.items.backpack[0].as_ref().unwrap().item.as_str(), vial);
    }
}
