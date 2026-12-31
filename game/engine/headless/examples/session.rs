//! Machine-only replay probe. Input is supplied by the host, never by a save.
use craftverse_session::Play;
use serde_json::{Value, json};
fn main() {
    let input: Value = serde_json::from_reader(std::io::stdin()).unwrap();
    let Some(mut play) = Play::open(
        input["seed"].as_u64().unwrap(),
        input["creative"] == true,
        false,
        &input["selection"].to_string(),
    ) else {
        println!("{}", json!({"error":"dependency"}));
        return;
    };
    let epoch = play.epoch();
    assert!(play.bind_world("local:probe"));
    let outcomes: Vec<_> = input["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            if let Some(slot) = a["dig"].as_str() {
                play.step(0., 0., 0., false, false, false);
                let event = play.request_edit(0., -0.48, false, slot).unwrap();
                let result = play.commit_edit(&event);
                assert_eq!(play.commit_edit(&event), "stale");
                result
            } else if let Some(item) = a["place"].as_str() {
                let event = play.request_edit(0., -0.48, true, item).unwrap();
                let outcome = play.commit_edit(&event);
                assert_eq!(play.commit_edit(&event), "stale");
                outcome
            } else if let Some(ticks) = a["ticks"].as_u64() {
                for _ in 0..ticks.min(600) {
                    play.step(0., 0., 0., false, false, false);
                }
                "ok".into()
            } else {
                play.command(epoch, &a.to_string())
            }
        })
        .collect();
    let regions: Vec<_> = play
        .take_regions()
        .iter()
        .map(|k| play.region(k).unwrap())
        .collect();
    let result = json!({"regions":regions,"items":play.items(),"player":play.player(),"lock":play.package_lock(),"outcomes":outcomes});
    play.close();
    assert_eq!(play.command(epoch, "null"), "stale");
    println!("{result}");
}
