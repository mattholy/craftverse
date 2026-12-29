use craftverse_engine::terrain::{Generator, WaterBody};
use std::fmt::Write;

const SIDE: usize = 640;
const STEP: i64 = 128;

fn largest_component(mut cells: Vec<bool>) -> usize {
    let mut largest = 0;
    let mut stack = Vec::new();
    for i in 0..cells.len() {
        if !std::mem::take(&mut cells[i]) {
            continue;
        }
        stack.push(i);
        let mut count = 0;
        while let Some(n) = stack.pop() {
            count += 1;
            let mut visit = |index| {
                if std::mem::take(&mut cells[index]) {
                    stack.push(index);
                }
            };
            if n % SIDE > 0 {
                visit(n - 1);
            }
            if n % SIDE < SIDE - 1 {
                visit(n + 1);
            }
            if n >= SIDE {
                visit(n - SIDE);
            }
            if n + SIDE < SIDE * SIDE {
                visit(n + SIDE);
            }
        }
        largest = largest.max(count);
    }
    largest
}

pub fn survey(output: &mut String) {
    for seed in 42..52 {
        let g = Generator::new(seed);
        let mut cells = Vec::with_capacity(SIDE * SIDE);
        let mut sea = 0;
        let mut inland = 0;
        let coord = |i| (i as i64 - SIDE as i64 / 2) * STEP;
        for j in 0..SIDE {
            for i in 0..SIDE {
                let body = g.column(coord(i), coord(j)).body;
                let ocean = body == Some(WaterBody::Ocean);
                cells.push(ocean);
                sea += usize::from(ocean);
                inland += usize::from(body.is_some() && !ocean);
            }
        }
        let largest = largest_component(cells);
        assert!(sea > 0 && sea + inland < SIDE * SIDE && inland > 0 && largest * 100 > sea * 95);
        writeln!(
            output,
            "ocean {seed} {sea} {} {largest} {inland}",
            SIDE * SIDE - sea - inland
        )
        .unwrap();
        // Both banks, transitions, and the air/water boundary on both sides of chunk seams.
        let mouth = (24000..30000)
            .find(|&x| g.column(x, -10240).body == Some(WaterBody::Ocean))
            .unwrap()
            - 1;
        for z in [-10540, -9940, -10240] {
            for x in mouth - 24..=mouth + 24 {
                let c = g.column(x, z);
                let block = craftverse_engine::coords::Block([x, 0, z]);
                writeln!(
                    output,
                    "profile {seed} {x} {z} {c:?} {:?}",
                    g.material(block)
                )
                .unwrap();
            }
        }
    }
}
