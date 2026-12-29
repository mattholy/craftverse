use craftverse_engine::terrain::Generator;
fn main() {
    let g = Generator::new(42);
    let manifest: serde_json::Value = serde_json::from_str(&g.manifest().unwrap()).unwrap();
    let samples = [
        [-10240, 0],
        [36000, 0],
        [0, 0],
        [-1, -16],
        [3200, 1200],
        [4095, -2048],
        [5371, 5031],
        [8271, 5031],
        [8440, 5031],
    ]
    .map(|[x, z]| {
        let c = g.column(x, z);
        serde_json::json!([x, z, c.height, format!("{:?}", c.surface)])
    });
    println!(
        "{}",
        serde_json::json!({"manifest":manifest,"samples":samples})
    );
}
