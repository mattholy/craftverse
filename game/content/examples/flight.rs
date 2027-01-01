//! Ten minutes at 20 ticks/s. Run with --realtime to pace by wall clock.
use craftverse_engine::{
    coords::Section,
    streaming::{Budget, Key, Layer, Stream, View},
    terrain::{Generator, dimensions::Realm},
    world::{ChunkPos, VOLUME},
};
use std::time::{Duration, Instant};

fn main() {
    const TICKS: u64 = 12000;
    let realtime = std::env::args().any(|s| s == "--realtime");
    let catalog = craftverse_content::catalog();
    let realm = Realm::new(
        "lab:save:flight".to_string().try_into().unwrap(),
        &catalog,
        "craftverse:template:standard",
        Generator::new(42),
    )
    .unwrap();
    let d = realm.get("craftverse:world:overworld").unwrap();
    let scope = d.scope().clone();
    let budget = Budget {
        queued: 12,
        workers: 2,
        entries: 49,
        bytes: 49 * VOLUME * 4,
    };
    let mut stream = Stream::new(budget);
    let (mut peak_q, mut peak_ready, mut peak_bytes, mut denied) = (0, 0, 0, 0);
    let start = Instant::now();
    for tick in 0..TICKS + 100 {
        let x = (tick.min(TICKS - 1) / 2) as i64;
        let view = View {
            center: ChunkPos(x, 0),
            heading: [1, 0],
        };
        stream.retain(|k| k.pos.0.abs_diff(x) <= 3);
        for dx in -3..=3 {
            for z in -3..=3 {
                let pos = ChunkPos(x + dx, z);
                if !stream.request(
                    Key {
                        scope: scope.clone(),
                        pos,
                        layer: Layer::Section(4),
                    },
                    0,
                    view.priority(pos),
                ) {
                    denied += 1;
                }
            }
        }
        let stats = stream.stats();
        peak_q = peak_q.max(stats.queued);
        peak_bytes = peak_bytes.max(stats.reserved_bytes);
        let batch: Vec<_> = (0..2).filter_map(|_| stream.dispatch()).collect();
        for t in batch {
            let ChunkPos(x, z) = t.key().pos;
            let mut cells = vec![0; VOLUME];
            d.visit_section(Section([x, 4, z]), |p, m| cells[p.index()] = m as i32 + 1)
                .unwrap();
            assert!(stream.finish(t, cells.into_boxed_slice()));
        }
        let stats = stream.stats();
        peak_ready = peak_ready.max(stats.ready);
        if realtime && tick < TICKS {
            std::thread::sleep(
                Duration::from_millis((tick + 1) * 50).saturating_sub(start.elapsed()),
            );
        }
        if (tick + 1).is_multiple_of(1200) {
            println!(
                "tick={} wall={:.2}s {stats:?}",
                tick + 1,
                start.elapsed().as_secs_f64()
            );
        }
        if tick >= TICKS && stats.ready == 49 {
            assert_eq!(stats.queued + stats.running, 0);
            assert!(
                peak_q <= budget.queued
                    && peak_ready <= budget.entries
                    && peak_bytes <= budget.bytes
                    && denied > 0
            );
            stream.retain(|_| false);
            let end = stream.stats();
            assert_eq!(end.reserved_bytes, 0);
            println!(
                "realtime={realtime} ticks={TICKS} speed=160m/s peak_queue={peak_q} peak_ready={peak_ready} peak_bytes={peak_bytes} denied={denied} drain_ticks={} end={end:?}",
                tick - TICKS + 1
            );
            return;
        }
    }
    panic!("failed to drain");
}
