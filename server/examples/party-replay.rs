//! Native counterpart of scripts/party-trace.mjs. Replay the same requests, not
//! the browser's simulation. Even rejected orders and private checkpoint data
//! must produce byte-identical responses.
use craftverse_session::Play;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn main() {
    let trace: Value = serde_json::from_reader(std::io::stdin().lock()).unwrap();
    let selection = trace["selection"].to_string();
    let steps = trace["steps"].as_array().unwrap();
    let mut authority = None;
    for (i, step) in steps.iter().enumerate() {
        let name = step[0].as_str().unwrap();
        if name == "open" {
            authority = Some(Play::open_host(42, true, &selection).unwrap().0);
            continue;
        }
        let p = authority.as_mut().unwrap();
        let a = &step[1];
        let arg = |n: usize| a[n].as_str().unwrap();
        let result = match name {
            "bind_world" => json!(p.bind_world(arg(0))),
            "package_lock" => json!(p.package_lock()),
            "admit" => json!(p.admit(arg(0), arg(1), arg(2), arg(3), a[4].as_bool().unwrap())),
            "depart" => {
                p.depart(arg(0), arg(1));
                Value::Null
            }
            "order" => json!(p.order(arg(0), arg(1), arg(2))),
            "drive" => json!(p.drive(arg(0), arg(1), arg(2))),
            "pose_for" => json!(p.pose_for(arg(0), arg(1), f32::NAN)),
            "patch_for" => json!(p.patch_for(arg(0), arg(1))),
            "party_tick" => json!(p.party_tick(a[0].as_bool().unwrap())),
            "party_records" => json!(p.party_records()),
            "take_regions" => json!(p.take_regions()),
            "region" => json!(p.region(arg(0))),
            "restore_region" => json!(p.restore_region(arg(0), arg(1))),
            _ => panic!("unexpected operation {name}"),
        };
        let digest = Sha256::digest(result.to_string());
        assert_eq!(
            format!("{digest:x}"),
            step[2].as_str().unwrap(),
            "step {i}: {name}"
        );
    }
    println!(
        "{}",
        json!({"root":trace["selection"]["root"], "matchedSteps":steps.len()})
    );
}
