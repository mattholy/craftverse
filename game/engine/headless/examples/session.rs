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
    let outcomes: Vec<_> = input["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| play.command(epoch, &a.to_string()))
        .collect();
    let result = json!({"items":play.items(),"player":play.player(),"lock":play.package_lock(),"outcomes":outcomes});
    play.close();
    assert_eq!(play.command(epoch, "null"), "stale");
    println!("{result}");
}
