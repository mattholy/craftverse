use super::*;
use flow::tests::put;

const KEY: &str = "player/viewer";
const MASK: i64 = 0x777777;

fn fixture() -> (Play, usize) {
    let mut p = Play::new(42, true);
    assert!(p.bind_world("local:save:testing"));
    while p.stream() {}
    assert!(p.admit("test", KEY, "1", "", true));
    let vein = serde_json::to_value(&p.sampler().unwrap().definition().veins[0]).unwrap();
    let id: StableId = serde_json::from_value(vein["block"].clone()).unwrap();
    let ore = p.materials.initial[&id];
    assert_ne!(i64::from(p.materials.entries[ore].rgb), MASK);
    (p, ore)
}

fn mask(p: &mut Play, ore: usize) {
    let id = p.materials.entries[ore].state.id.clone();
    assert!(p.mask_materials(id.as_str()));
}

fn patch(p: &mut Play) -> Value {
    serde_json::from_str(&p.patch_for(KEY, "1").unwrap()).unwrap()
}

fn summary(p: &mut Play) -> Vec<[i64; 4]> {
    for _ in 0..4 {
        let mut data = patch(p);
        if !data["far"].is_null() {
            assert_ne!(data["base"], 0);
            return serde_json::from_value(data["far"].take()).unwrap();
        }
    }
    panic!("missing surface update");
}

#[test]
fn near_baseline_precedes_surface_changes_and_removals() {
    let (mut p, ore) = fixture();
    let first = patch(&mut p);
    assert_eq!(first["base"], 0);
    assert!(!first["edits"].as_array().unwrap().is_empty());
    assert!(first["far"].is_null());
    let before = summary(&mut p);
    let [x, y, z, _] = *before
        .iter()
        .find(|&&[x, y, z, _]| {
            matches!(p.world.get(Block([x, y, z])), Ok(Some(_)))
                && matches!(p.world.get(Block([x, y + 12, z])), Ok(None))
        })
        .unwrap();
    let top = [x, y + 12, z];
    put(&mut p, top, Some(ore));
    let rgb = i64::from(p.materials.entries[ore].rgb);
    assert!(summary(&mut p).contains(&[x, y + 12, z, rgb]));
    mask(&mut p, ore);
    assert!(summary(&mut p).contains(&[x, y + 12, z, MASK]));
    put(&mut p, top, None);
    assert_eq!(summary(&mut p), before);
    put(&mut p, [x, y, z], None);
    assert!(!summary(&mut p).iter().any(|&[u, _, v, _]| u == x && v == z));
}

#[test]
fn buried_edit_in_a_higher_neighbor_is_not_a_surface() {
    let (mut p, ore) = fixture();
    let before = p.skyline();
    let sampler = p.sampler();
    for &[x, y, z, _] in &before {
        for u in x - 2..x + 2 {
            for v in z - 2..z + 2 {
                let at = [u, y, v];
                if i64::from(p.column_data(sampler.as_ref(), u, v)[1]) > y
                    && matches!(p.world.get(Block([u, y + 1, v])), Ok(Some(_)))
                    && matches!(p.world.get(Block(at)), Ok(Some(voxel)) if voxel != p.voxel(ore))
                {
                    put(&mut p, at, Some(ore));
                    assert_eq!(p.skyline(), before);
                    return;
                }
            }
        }
    }
    panic!("need a sloping surface");
}

fn encased() -> (Play, [i64; 3], usize) {
    let (mut p, ore) = fixture();
    let eye = p.eye();
    let [x, y, z] = std::array::from_fn(|i| eye[i].floor() as i64);
    let at = [x + 3, y, z];
    let shell = p.materials.initial[&p.game.layers.base];
    put(&mut p, at, Some(ore));
    for adjacent in flow::around(at) {
        put(&mut p, adjacent, Some(shell));
    }
    put(&mut p, [x + 1, y, z], None);
    p.party.get_mut(KEY).unwrap().pitch = 0.;
    (p, at, ore)
}

fn turn(p: &mut Play, looking: bool) {
    p.party.get_mut(KEY).unwrap().yaw = if looking { 0. } else { std::f32::consts::PI };
}

fn color(packet: &Value, at: [i64; 3]) -> Option<i64> {
    packet["edits"].as_array().unwrap().iter().find_map(|edit| {
        let [x, y, z, c]: [i64; 4] = serde_json::from_value(edit.clone()).unwrap();
        ([x, y, z] == at).then_some(c)
    })
}

#[test]
fn ore_is_absent_until_opened_and_masked_until_targeted() {
    let (mut p, [x, y, z], ore) = encased();
    let at = [x, y, z];
    let rgb = i64::from(p.materials.entries[ore].rgb);
    mask(&mut p, ore);
    assert!(!p.mask_materials("absent:block:unknown"));
    let first = patch(&mut p);
    assert_eq!(color(&first, at), None);
    let target = p.target(0., 0.);
    assert_eq!(target[..3], [(x - 1) as f32, y as f32, z as f32]);
    let dig = json!({"n":1,"tick":p.clock,"scope":p.instance(),"action":{"edit":{
        "target":target, "place":false, "item":""
    }}});
    assert_eq!(p.order(KEY, "1", &dig.to_string()), "ok");
    turn(&mut p, false);
    let open = patch(&mut p);
    assert_eq!(color(&open, [x - 1, y, z]), Some(-1));
    assert_eq!(color(&open, at), Some(MASK));
    turn(&mut p, true);
    assert_eq!(color(&patch(&mut p), at), Some(rgb));
    turn(&mut p, false);
    assert_eq!(color(&patch(&mut p), at), Some(MASK));
}

// Run manually in release mode with --ignored --nocapture --test-threads=1.
// Measure the whole host patch, including visibility, summaries and JSON.
#[test]
#[ignore = "native timing probe, no latency threshold"]
fn mask_cost() {
    use std::{hint::black_box, time::Instant};
    const BATCH: usize = 32;
    const RUNS: usize = 11;
    let (mut p, [x, y, z], ore) = encased();
    turn(&mut p, false);
    for opened in [false, true] {
        if opened {
            put(&mut p, [x - 1, y, z], None);
        }
        let mut samples = [[0; RUNS]; 2];
        let mut bytes = [0; 2];
        // Warm both configurations. Alternate order and reset the baseline so each
        // measurement includes the same four full baselines and eight summaries.
        for round in 0..=RUNS {
            for i in [round % 2, 1 - round % 2] {
                p.mask.clear();
                if i == 1 {
                    mask(&mut p, ore);
                }
                p.party.get_mut(KEY).unwrap().baseline = Baseline::default();
                let start = Instant::now();
                bytes[i] = (0..BATCH)
                    .map(|_| black_box(p.patch_for(KEY, "1").unwrap()).len())
                    .sum::<usize>();
                if round != 0 {
                    samples[i][round - 1] = start.elapsed().as_nanos() / BATCH as u128;
                }
            }
        }
        for i in 0..2 {
            samples[i].sort_unstable();
            println!(
                "{}",
                json!({
                    "opened": opened, "masked": i == 1, "batches": RUNS,
                    "patches": BATCH, "median_ns_per_patch": samples[i][RUNS/2],
                    "bytes_per_batch": bytes[i],
                })
            );
        }
    }
}
