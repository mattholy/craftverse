//! Generate a portable SVG from the same columns used by voxel generation.
use craftverse_engine::terrain::{Biome, Generator};
use std::fmt::Write;

fn main() {
    let g = Generator::new(42);
    let mut svg = String::from(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1080 460" font-family="sans-serif" fill="#203630">
<rect width="1080" height="460" fill="#f7f6ef"/>
<text x="24" y="34" font-size="21" font-weight="bold">Craftverse · Climate</text>
<text x="1056" y="33" font-size="14" text-anchor="end">Seed 42 · 8.192 km × 8.192 km · North ↑</text>"##,
    );
    let mut layers = [String::new(), String::new(), String::new()];
    for j in 0..128 {
        for i in 0..128 {
            let c = g.column(i * 64 + 1280, j * 64 + 960).climate;
            let biome = match c.biome {
                Biome::Alpine => "#85879a",
                Biome::Snowfield => "#e5f6ff",
                Biome::Steppe => "#d5a45e",
                Biome::Meadow => "#a4c66c",
                Biome::Forest => "#22624e",
                Biome::Transition => "#e6dba5",
            };
            let t = ((c.temperature + 100) * 255 / 400).clamp(0, 255);
            let m = c.moisture * 210 / 1000;
            let colors = [
                format!("#{:02x}78{:02x}", t, 255 - t),
                format!("#{:02x}{:02x}ba", 245 - m, 230 - m / 2),
                biome.to_string(),
            ];
            for (layer, color) in layers.iter_mut().zip(colors) {
                write!(
                    layer,
                    r#"<rect x="{i}" y="{j}" width="1" height="1" fill="{color}"/>"#
                )
                .unwrap();
            }
        }
    }
    for (k, (title, legend)) in [
        ("Temperature", "Blue −10 °C  →  Red 30 °C"),
        ("Moisture index", "Pale 0  →  Blue 1000"),
        ("Land cover", ""),
    ]
    .iter()
    .enumerate()
    {
        let x = 24 + k * 356;
        write!(svg,r#"<text x="{x}" y="68" font-size="17">{title}</text><g transform="translate({x} 80) scale(2.5)" shape-rendering="crispEdges">{}</g><text x="{x}" y="428" font-size="13">{legend}</text>"#,layers[k]).unwrap();
    }
    for (i, (label, color)) in [
        ("Steppe", "#d5a45e"),
        ("Meadow", "#a4c66c"),
        ("Forest", "#22624e"),
        ("Transition", "#e6dba5"),
        ("Alpine", "#85879a"),
        ("Snow", "#e5f6ff"),
    ]
    .iter()
    .enumerate()
    {
        let x = 736 + (i % 3) * 110;
        let y = 412 + (i / 3) * 21;
        write!(svg,r#"<g transform="translate({x} {y})"><rect width="12" height="12" fill="{color}"/><text x="17" y="11" font-size="12">{label}</text></g>"#).unwrap();
    }
    println!("{svg}</svg>");
}
