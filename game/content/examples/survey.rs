#[path = "survey/routes.rs"]
mod routes;
#[path = "survey/site.rs"]
mod site;
use craftverse_engine::terrain::Generator;
use serde_json::json;

fn generator(seed: u64) -> Generator {
    let catalog = craftverse_content::catalog();
    let world = catalog.dimension("craftverse:dimension:surface").unwrap();
    Generator::new(seed)
        .with_wild(world.wild)
        .with_foothills(world.foothills)
        .and_then(|g| g.with_highlands(world.highlands))
        .unwrap()
}
fn test_site(g: Generator, center: [i64; 2]) -> site::Site {
    site::survey(center, |x, z| {
        let c = g.column(x, z);
        c.water.is_none().then_some(c.height)
    })
}
fn spawn(seed: u64) -> serde_json::Value {
    let g = generator(seed);
    let (x, z) = g.land_start();
    let site = test_site(g, [x, z]);
    let cores = routes::walk(g, [x, z]);
    let here = routes::major(g.column(x, z)).map(|b| format!("{b:?}"));
    // A transition start has no major biome. Establish the first core as
    // the reference and count the next distinct one as the change.
    let mut times = cores
        .iter()
        .filter(|(zone, _)| Some(*zone) != here.as_ref())
        .map(|(_, r)| r.0)
        .collect::<Vec<_>>();
    times.sort_unstable();
    let first = times.get(usize::from(here.is_none()));
    json!({"seed":seed,"origin":[x,z],"site":site.report(),"start":here,"cores":cores,"first":first,"ok":cores.len()>=3})
}
fn wild(seed: u64) -> Vec<serde_json::Value> {
    let g = generator(seed);
    let (x, z) = g.land_start();
    (0..10).map(|sample|{
    // Each stratum has its own independent stream. Accept the first ordinary
    // inland start without inspecting the availability of any destination.
    for attempt in 0..256 {
        let bits=g.draw(1802,sample,attempt);
        let a=(bits%48001) as i64-24000;
        let b=((bits>>32)%48001) as i64-24000;
        if (a-x).abs().max((b-z).abs())<8192{continue}
        let c=g.column(a,b);
        if c.height>=400 {continue}
        let Some(here)=routes::major(c) else {continue};
        let start=format!("{here:?}");
        let cores=routes::walk(g,[a,b]);
        let first=cores.iter().filter(|(zone,_)|**zone!=start).map(|(_,r)|r.0).min();
        return json!({"seed":seed,"sample":sample,"attempt":attempt,"origin":[a,b],"start":start,"cores":cores,"first":first,"ok":first.is_some_and(|n|n<=28800)})
    }
    json!({"seed":seed,"sample":sample,"origin":null,"first":null,"ok":false})
 }).collect()
}
fn main() {
    let mode = std::env::args().nth(1);
    let wilderness = mode.as_deref() == Some("wild");
    if !wilderness && mode.as_deref() != Some("spawn") {
        println!("{}", test_site(generator(42), [-2040, -1016]).report());
        return;
    }
    for batch in 0..10 {
        std::thread::scope(|s| {
            let jobs = (batch * 10..batch * 10 + 10)
                .map(|seed| {
                    s.spawn(move || {
                        if wilderness {
                            wild(seed)
                        } else {
                            vec![spawn(seed)]
                        }
                    })
                })
                .collect::<Vec<_>>();
            for job in jobs {
                for row in job.join().unwrap() {
                    println!("{}", row)
                }
            }
        })
    }
}
