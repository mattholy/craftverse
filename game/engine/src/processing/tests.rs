use super::*;
use crate::registry::{Manifest, Registry, Source};
use serde_json::{Value, json};

fn kiln() -> Value {
    json!({
        "format": 1,
        "items": (["clay", "mud", "brick", "peat", "twig"].map(|name| {
            json!({"id": format!("shore:item:{name}"), "limit": 64})
        })),
        "tags": [
            {"id": "shore:tag:earth", "items": ["shore:item:clay", "shore:item:mud"]},
            {"id": "shore:tag:kindling", "items": ["shore:item:twig"]}
        ],
        "stations": [{
            "id": "shore:station:kiln", "slots": [64, 32], "output": 64,
            "fuels": [
                {"item": "shore:item:peat", "ticks": 900},
                {"tag": "shore:tag:kindling", "ticks": 1}
            ]
        }],
        "processes": [{
            "id": "shore:process:fire", "station": "shore:station:kiln",
            "inputs": [{"tag": "shore:tag:earth", "count": 1}],
            "output": {"item": "shore:item:brick", "count": 1},
            "ticks": 600, "experienceHundredths": 10
        }]
    })
}

fn load(data: &Value) -> Result<Workshop, String> {
    let pack = Manifest::parse(Source {
        path: "manifest.json",
        json: r#"{"format":1,"type":"mod","id":"shore","name":"Kiln","version":"1.0.0"}"#,
    })
    .unwrap();
    let mut book = Workshop::default();
    book.append(
        &pack,
        Source {
            path: "data/workshop.json",
            json: &data.to_string(),
        },
        &Registry::default(),
    )?;
    Ok(book)
}

fn stack(name: &str, count: u16) -> Slot {
    serde_json::from_value(json!({"item": format!("shore:item:{name}"), "count": count})).unwrap()
}

#[test]
fn loader_rejects_invalid_or_ambiguous_fuels_and_layouts() {
    for fuels in [
        json!(null),
        json!([]),
        json!([{"item":"shore:item:peat", "ticks":0}]),
        json!([{"item":"shore:item:peat", "ticks":65536}]),
        json!([{"item":"shore:item:absent", "ticks":2}]),
        json!([{"tag":"shore:tag:absent", "ticks":2}]),
        json!([{"item":"shore:tag:earth", "ticks":2}]),
        json!([{"item":"shore:item:peat", "tag":"shore:tag:earth", "ticks":2}]),
        json!([{"item":"shore:item:clay", "ticks":2}, {"tag":"shore:tag:earth", "ticks":3}]),
    ] {
        let mut data = kiln();
        data["stations"][0]["fuels"] = fuels;
        assert!(load(&data).is_err(), "{data}");
    }
    for (path, bad) in [
        ("/stations/0/slots", json!([64])),
        ("/stations/0/slots", json!([64, 64, 64])),
        ("/processes/0/inputs", json!([])),
        (
            "/processes/0/inputs",
            json!(vec![json!({"item":"shore:item:clay","count":1}); 2]),
        ),
        ("/processes/0/experienceHundredths", json!(65536)),
    ] {
        let mut data = kiln();
        *data.pointer_mut(path).unwrap() = bad;
        assert!(load(&data).is_err(), "{data}");
    }
}

#[test]
fn manual_input_accepts_idle_stacks_but_auto_feed_selects_the_proper_slot() {
    let book = load(&kiln()).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    assert!(p.fueled());
    assert_eq!(
        [p.slot_limit(0), p.slot_limit(1), p.slot_limit(2)],
        [64, 32, 0]
    );
    let mut m = p.station.create();
    m.slots[1] = stack("twig", 2);
    assert!(p.valid(&m));
    assert!(!p.step(&mut m));
    m.slots[0] = stack("peat", 1);
    assert!(p.valid(&m));
    assert!(!p.step(&mut m));
    assert_eq!(m.slots[1], stack("twig", 2));
    for name in ["peat", "twig", "mud", "brick"] {
        let item = stack(name, 1).unwrap();
        assert_eq!(p.accepts(0, &item), name == "mud");
        assert_eq!(p.accepts(1, &item), matches!(name, "peat" | "twig"));
        assert!(!p.accepts(2, &item));
    }
    for bad in [stack("mud", 1), stack("twig", 33)] {
        m.slots[1] = bad;
        assert!(!p.valid(&m));
    }
}

#[test]
fn reload_on_the_last_step_preserves_heat_progress_and_xp() {
    let book = load(&kiln()).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("clay", 2), stack("peat", 1)];
    assert!(p.step(&mut m));
    assert_eq!((m.elapsed, m.remaining, m.duration), (1, 899, 900));
    assert!(m.slots[1].is_none());
    for _ in 1..599 {
        assert!(p.step(&mut m));
    }
    assert_eq!(p.progress(&m), 99);
    assert_eq!(m.output, None);
    let bytes = serde_json::to_vec(&m).unwrap();
    let mut m: Machine = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(serde_json::to_vec(&m).unwrap(), bytes);
    assert!(p.step(&mut m));
    assert_eq!((m.elapsed, m.remaining, m.duration), (0, 300, 900));
    assert_eq!(m.slots, [stack("clay", 1), None]);
    assert_eq!(m.output, stack("brick", 1));
    assert_eq!(m.recipes_used["shore:process:fire"], 1);
    m.output = None; // automated extraction
    for _ in 0..300 {
        assert!(p.step(&mut m));
    }
    assert_eq!((m.elapsed, m.remaining, m.duration), (300, 0, 0));
    assert!(p.step(&mut m));
    assert_eq!(m.elapsed, 298);
    for _ in 0..149 {
        assert!(p.step(&mut m));
    }
    assert_eq!(m.elapsed, 0);
    assert!(!p.step(&mut m));
    let mut restored: Machine = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
    assert!(p.valid(&restored));
    assert_eq!(p.take_experience(&mut restored, || 100), 0);
    assert_eq!(p.take_experience(&mut restored, || 9), 1);
    assert_eq!(p.take_experience(&mut restored, || 0), 0);
    assert_eq!(p.take_experience(&mut m, || 10), 0);
    assert!(m.recipes_used.is_empty());
}

#[test]
fn a_full_output_burns_existing_heat_but_never_ignites_another_fuel() {
    let book = load(&kiln()).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("mud", 2), stack("peat", 2)];
    m.output = stack("brick", 63);
    for _ in 0..900 {
        assert!(p.step(&mut m));
    }
    assert!(p.full(&m));
    assert_eq!(m.output, stack("brick", 64));
    assert!(!p.step(&mut m));
    assert_eq!(m.slots, [stack("mud", 1), stack("peat", 1)]);
    assert_eq!(m.recipes_used["shore:process:fire"], 1);
    m.output = None;
    assert!(p.step(&mut m));
    assert_eq!(m.remaining, 899);
}

#[test]
fn changes_to_the_input_stack_do_not_transfer_progress_between_tag_members() {
    let book = load(&kiln()).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("clay", 1), stack("peat", 1)];
    assert!(p.step(&mut m));
    for (input, expected) in [(stack("clay", 2), 1), (stack("mud", 2), 0), (None, 0)] {
        let old = m.clone();
        m.slots[0] = input;
        p.changed(&old, &mut m);
        assert_eq!(m.elapsed, expected);
        assert!(p.step(&mut m));
    }
    assert_eq!((m.elapsed, m.remaining), (0, 896));
}

#[test]
fn one_step_fuel_works_on_ignition_and_cannot_be_reused() {
    let mut data = kiln();
    data["processes"][0]["ticks"] = json!(1);
    data["processes"][0]["experienceHundredths"] = json!(170);
    let book = load(&data).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("clay", 3), stack("twig", 2)];
    assert!(p.step(&mut m));
    assert!(p.step(&mut m));
    assert!(!p.step(&mut m));
    assert_eq!((m.remaining, m.duration), (0, 0));
    assert_eq!(m.output, stack("brick", 2));
    assert_eq!(m.recipes_used["shore:process:fire"], 2);
    assert_eq!(p.take_experience(&mut m.clone(), || 40), 3);
    assert_eq!(p.take_experience(&mut m, || 39), 4);
    assert_eq!(p.take_experience(&mut m, || 0), 0);
}

#[test]
fn mixed_recipes_roll_each_fraction_independently_after_reload() {
    let mut data = kiln();
    data["processes"] = json!([
        {
            "id":"shore:process:dry", "station":"shore:station:kiln",
            "inputs":[{"item":"shore:item:mud","count":1}],
            "output":{"item":"shore:item:clay","count":1},
            "ticks":1, "experienceHundredths":15
        },
        {
            "id":"shore:process:fire", "station":"shore:station:kiln",
            "inputs":[{"item":"shore:item:clay","count":1}],
            "output":{"item":"shore:item:brick","count":1},
            "ticks":1, "experienceHundredths":35
        }
    ]);
    let book = load(&data).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("mud", 3), stack("peat", 1)];
    for _ in 0..3 {
        assert!(p.step(&mut m));
    }
    assert_eq!(m.recipes_used["shore:process:dry"], 3);
    m.slots[0] = m.output.take(); // automated transfer never settles XP
    let mut m: Machine = serde_json::from_slice(&serde_json::to_vec(&m).unwrap()).unwrap();
    for _ in 0..3 {
        assert!(p.step(&mut m));
    }
    assert_eq!(m.output, stack("brick", 3));
    let wire = serde_json::to_value(&m).unwrap();
    assert_eq!(
        wire["recipesUsed"],
        json!({"shore:process:dry":3, "shore:process:fire":3})
    );
    let mut m: Machine = serde_json::from_value(wire).unwrap();
    // 0.45 + 1.05 offers two independent chances to round up.
    for (draws, expected) in [([45, 5], 1), ([44, 5], 2), ([45, 4], 2), ([44, 4], 3)] {
        let mut copy = m.clone();
        let mut rolls = draws.into_iter();
        assert_eq!(
            p.take_experience(&mut copy, || rolls.next().unwrap()),
            expected
        );
        assert!(rolls.next().is_none());
        assert!(copy.recipes_used.is_empty());
    }
    let mut invalid = [0, 100].into_iter();
    assert_eq!(p.take_experience(&mut m, || invalid.next().unwrap()), 0);
    assert_eq!(m.recipes_used.len(), 2);
    assert_eq!(p.take_experience(&mut m, || 0), 3);
    assert_eq!(p.take_experience(&mut m, || unreachable!()), 0);
    assert!(
        serde_json::to_value(m)
            .unwrap()
            .get("recipesUsed")
            .is_none()
    );
}

#[test]
fn saved_recipe_counts_reject_invalid_bindings_and_zero_rewards() {
    let mut data = kiln();
    let mut other = data["stations"][0].clone();
    other["id"] = json!("shore:station:oven");
    data["stations"].as_array_mut().unwrap().push(other);
    let mut other_rule = data["processes"][0].clone();
    other_rule["id"] = json!("shore:process:bake");
    other_rule["station"] = json!("shore:station:oven");
    data["processes"].as_array_mut().unwrap().push(other_rule);
    data["processes"][0]["experienceHundredths"] = json!(0);
    data["processes"][0]["ticks"] = json!(1);
    let book = load(&data).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.slots = vec![stack("clay", 1), stack("twig", 1)];
    assert!(p.step(&mut m));
    assert!(m.recipes_used.is_empty());
    let mut wire = serde_json::to_value(&m).unwrap();
    for invalid in [
        json!({"shore:process:fire":1}),
        json!({"shore:process:bake":1}),
        json!({"shore:process:missing":1}),
        json!({"shore:process:fire":1,"shore:process:bake":1}),
    ] {
        wire["recipesUsed"] = invalid;
        let mut forged: Machine = serde_json::from_value(wire.clone()).unwrap();
        assert!(!p.valid(&forged));
        assert_eq!(p.take_experience(&mut forged, || unreachable!()), 0);
        assert_eq!(serde_json::to_value(&forged).unwrap(), wire);
    }
    wire["recipesUsed"] = json!({"shore:process:bake":0});
    let forged = serde_json::from_value(wire).unwrap();
    assert!(!book.processor("shore:station:oven").unwrap().valid(&forged));
}

#[test]
fn recipe_counts_and_awards_saturate_without_wrapping() {
    let mut data = kiln();
    data["processes"][0]["experienceHundredths"] = json!(65535);
    data["processes"][0]["ticks"] = json!(1);
    let book = load(&data).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    let mut m = p.station.create();
    m.recipes_used = serde_json::from_value(json!({"shore:process:fire":u32::MAX})).unwrap();
    m.slots = vec![stack("clay", 1), stack("twig", 1)];
    assert!(p.step(&mut m));
    assert_eq!(m.recipes_used["shore:process:fire"], u32::MAX);
    assert_eq!(p.take_experience(&mut m, || 0), u32::MAX);
    assert!(m.recipes_used.is_empty());
}

#[test]
fn invalid_saved_heat_and_progress_are_rejected_without_mutation() {
    let book = load(&kiln()).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    for (remaining, duration, elapsed) in [
        (901, 900, 0),
        (0, 900, 0),
        (1, 0, 0),
        (2, 5, 0),
        (10, 900, 600),
    ] {
        let mut m = Machine {
            slots: vec![stack("clay", 1), None],
            remaining,
            duration,
            elapsed,
            ..Default::default()
        };
        let before = serde_json::to_vec(&m).unwrap();
        assert!(!p.valid(&m));
        assert!(!p.step(&mut m));
        assert_eq!(serde_json::to_vec(&m).unwrap(), before);
    }
}

#[test]
fn ordinary_stations_keep_their_old_save_bytes_and_consume_all_slots_together() {
    let mut data = kiln();
    data["stations"][0].as_object_mut().unwrap().remove("fuels");
    data["processes"][0]["inputs"]
        .as_array_mut()
        .unwrap()
        .push(json!({"item":"shore:item:peat","count":1}));
    assert!(load(&data).is_err());
    data["processes"][0]
        .as_object_mut()
        .unwrap()
        .remove("experienceHundredths");
    data["processes"][0]["ticks"] = json!(2);
    let book = load(&data).unwrap();
    let p = book.processor("shore:station:kiln").unwrap();
    assert!(!p.fueled());
    let bytes = r#"{"slots":[null,null],"output":null,"elapsed":0}"#;
    let mut m: Machine = serde_json::from_str(bytes).unwrap();
    assert_eq!(serde_json::to_string(&m).unwrap(), bytes);
    m.slots = vec![stack("clay", 1), stack("peat", 1)];
    assert!(p.step(&mut m));
    assert!(m.slots.iter().all(Option::is_some));
    assert!(p.step(&mut m));
    assert_eq!(m.slots, [None, None]);
    assert_eq!(m.output, stack("brick", 1));
    m.recipes_used = serde_json::from_value(json!({"shore:process:fire":1})).unwrap();
    assert!(!p.valid(&m));
}
