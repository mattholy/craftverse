//! Annotated transect using only the real generator, with one sample per metre.
use craftverse_engine::terrain::{Generator, Seabed, VERSION};
use std::fmt::Write;

fn main() {
    use Seabed::*;
    let g = Generator::new(42);
    let profile: Vec<_> = (24000..58000).map(|x| g.column(x, 0)).collect();
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1180" height="558" viewBox="0 0 1180 558" font-family="system-ui,sans-serif" fill="#163849">
<defs><linearGradient id="sea" x2="0" y2="1"><stop stop-color="#baefe3"/><stop offset="1" stop-color="#126493"/></linearGradient></defs>
<rect width="1180" height="558" fill="#faf8f1"/>
<text x="76" y="44" font-size="24" font-weight="700">Craftverse  ·  海床剖面</text>
<text x="1096" y="44" font-size="15" text-anchor="end">种子 42  /  生成器 v{VERSION}  /  Z = 0 m</text>
<rect x="76" y="152" width="1020" height="308" fill="url(#sea)"/>
<text x="76" y="87" font-size="13">水深 (m)</text>"##
    );
    let px = |i: usize| 76.0 + i as f64 * 0.03;
    let py = |h: i64| 152.0 - h as f64 * 0.30;
    for d in (0..=1000).step_by(200) {
        let y = py(-d);
        write!(svg,r##"<path d="M76 {y}h1020" stroke="#fff" opacity=".65"/><text x="64" y="{}" text-anchor="end" font-size="13">{d}</text>"##,y+4.0).unwrap();
    }
    svg.push_str(r#"<path d="M76 460"#);
    for (i, c) in profile.iter().enumerate().step_by(4) {
        write!(svg, " L{:.2} {:.1}", px(i), py(c.height)).unwrap();
    }
    svg.push_str(r##" L1096 460Z" fill="#213b4a"/>"##);
    let legend = [
        (Shelf, "大陆架", "#dc9a42", 50),
        (Slope, "大陆坡", "#b96046", 310),
        (Ridge, "海底山脉", "#56c8a9", 200),
        (Basin, "深海盆地", "#6ba6e0", 625),
        (Trench, "海沟", "#ba91f3", 1000),
    ];
    for (n, (kind, name, color, ideal)) in legend.into_iter().enumerate() {
        let (i, c) = profile
            .iter()
            .enumerate()
            .filter(|(_, c)| c.seabed == Some(kind))
            .min_by_key(|(_, c)| c.height.abs_diff(-ideal))
            .unwrap();
        let x = px(i);
        let y = py(c.height);
        let k = 76 + n * 207;
        write!(svg,r##"<circle cx="{x}" cy="{y}" r="5" fill="{color}" stroke="white" stroke-width="2"/><circle cx="{k}" cy="526" r="6" fill="{color}"/><text x="{}" y="531" font-size="15">{name} · {} m</text>"##,k+13,-c.height).unwrap();
    }
    for km in (24..=56).step_by(4) {
        let x = px((km - 24) * 1000);
        write!(
            svg,
            r#"<text x="{x}" y="483" font-size="13" text-anchor="middle">{km}</text>"#
        )
        .unwrap();
    }
    println!(
        "{svg}<text x=\"1096\" y=\"483\" font-size=\"13\" text-anchor=\"end\">X (km)</text></svg>"
    );
}
