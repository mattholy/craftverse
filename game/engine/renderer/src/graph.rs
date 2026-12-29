//! Resources are logical versions. Sky and color may share the same physical
//! attachment because the opaque pass loads the sky before writing color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Sky,
    Opaque,
    Cutout,
    Translucent,
    Bloom,
    Present,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pass {
    pub stage: Stage,
    pub reads: &'static [&'static str],
    pub writes: &'static [&'static str],
}

pub const FRAME: [Pass; 3] = [
    Pass {
        stage: Stage::Opaque,
        reads: &["sky", "camera", "blocks"],
        writes: &["color", "depth"],
    },
    Pass {
        stage: Stage::Sky,
        reads: &["surface"],
        writes: &["sky"],
    },
    Pass {
        stage: Stage::Present,
        reads: &["color"],
        writes: &["display"],
    },
];

/// Textured lab: opaque, cutout and translucent queues plus the surface.
pub const MATERIAL_FRAME: [Pass; 4] = [
    Pass {
        stage: Stage::Opaque,
        reads: &["camera", "tiles", "quads"],
        writes: &["color", "depth"],
    },
    Pass {
        stage: Stage::Cutout,
        reads: &["camera", "tiles", "cutout", "color", "depth"],
        writes: &["color", "depth"],
    },
    Pass {
        stage: Stage::Translucent,
        reads: &["camera", "tiles", "translucent", "color", "depth"],
        writes: &["color"],
    },
    Pass {
        stage: Stage::Present,
        reads: &["color"],
        writes: &["display"],
    },
];

/// Order passes so every read sees the latest earlier write. A pass may write
/// an existing resource only when it also reads it (in-place update).
pub fn schedule(passes: &[Pass], inputs: &[&str]) -> Result<Vec<Pass>, &'static str> {
    let mut resources = inputs.to_vec();
    for pass in passes {
        for output in pass.writes {
            if resources.contains(output) {
                if !pass.reads.contains(output) {
                    return Err("duplicate render resource");
                }
            } else {
                resources.push(output);
            }
        }
    }
    let mut deps: Vec<Vec<usize>> = vec![Vec::new(); passes.len()];
    for (i, pass) in passes.iter().enumerate() {
        for read in pass.reads {
            let writers: Vec<usize> = passes
                .iter()
                .enumerate()
                .filter(|(_, p)| p.writes.contains(read))
                .map(|(index, _)| index)
                .collect();
            if writers.is_empty() {
                if !resources.contains(read) {
                    return Err("missing render input");
                }
                continue;
            }
            let bound = writers
                .iter()
                .rev()
                .find(|&&writer| writer < i)
                .copied()
                .unwrap_or(writers[0]);
            deps[i].push(bound);
        }
    }
    let mut pending: Vec<usize> = (0..passes.len()).collect();
    let mut done = Vec::new();
    let mut order = Vec::new();
    while !pending.is_empty() {
        let position = pending
            .iter()
            .position(|&i| deps[i].iter().all(|j| done.contains(j)))
            .ok_or("render dependency cycle")?;
        let pass = pending.remove(position);
        done.push(pass);
        order.push(passes[pass]);
    }
    Ok(order)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frame_orders_producers_before_consumers() {
        let plan = schedule(&FRAME, &["blocks", "surface", "camera"]).unwrap();
        assert_eq!(plan, [FRAME[1], FRAME[0], FRAME[2]]);
    }
    #[test]
    fn rejects_cycles_even_after_valid_passes() {
        let mut cycle = FRAME;
        cycle[0].reads = &["sky", "display"];
        assert_eq!(
            schedule(&cycle, &["surface"]),
            Err("render dependency cycle")
        );
        cycle[0].reads = &["color"];
        assert_eq!(
            schedule(&cycle, &["surface"]),
            Err("render dependency cycle")
        );
    }
    #[test]
    fn rejects_missing_or_ambiguous_inputs() {
        assert_eq!(schedule(&FRAME, &[]), Err("missing render input"));
        assert_eq!(schedule(&FRAME, &["sky"]), Err("duplicate render resource"));
    }
    #[test]
    fn queue_updates_chain_after_the_opaque_pass() {
        let plan = schedule(
            &MATERIAL_FRAME,
            &["camera", "tiles", "quads", "cutout", "translucent"],
        )
        .unwrap();
        assert_eq!(
            plan.iter().map(|p| p.stage).collect::<Vec<_>>(),
            [
                Stage::Opaque,
                Stage::Cutout,
                Stage::Translucent,
                Stage::Present
            ]
        );
    }
    #[test]
    fn rejects_an_update_that_does_not_read_the_resource() {
        let mut frames = MATERIAL_FRAME;
        frames[1].reads = &["camera", "tiles", "cutout"];
        assert_eq!(
            schedule(
                &frames,
                &["camera", "tiles", "quads", "cutout", "translucent"]
            ),
            Err("duplicate render resource")
        );
    }
}
