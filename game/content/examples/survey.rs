#[path = "survey/site.rs"]
mod site;
use craftverse_engine::terrain::Generator;
fn main() {
    let g = Generator::new(42);
    let s = site::survey([-2040, -1016], |x, z| {
        let c = g.column(x, z);
        c.water.is_none().then_some(c.height)
    });
    println!("{}", s.report());
}
