//! Resources are logical versions. Sky and color may share the same physical
//! attachment because the opaque pass loads the sky before writing color.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Sky,
    Opaque,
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

/// Textured lab: one opaque queue plus the surface.
pub const MATERIAL_FRAME: [Pass; 2] = [
    Pass {
        stage: Stage::Opaque,
        reads: &["camera", "tiles", "quads"],
        writes: &["color", "depth"],
    },
    Pass {
        stage: Stage::Present,
        reads: &["color"],
        writes: &["display"],
    },
];

pub fn schedule(passes: &[Pass], inputs: &[&str]) -> Result<Vec<Pass>, &'static str> {
    let mut resources = inputs.to_vec();
    for pass in passes {
        for output in pass.writes {
            if resources.contains(output) {
                return Err("duplicate render resource");
            }
            resources.push(output);
        }
    }
    if passes
        .iter()
        .any(|p| p.reads.iter().any(|r| !resources.contains(r)))
    {
        return Err("missing render input");
    }
    let mut pending = passes.to_vec();
    let mut ready = inputs.to_vec();
    let mut order = Vec::new();
    while !pending.is_empty() {
        let i = pending
            .iter()
            .position(|p| p.reads.iter().all(|r| ready.contains(r)))
            .ok_or("render dependency cycle")?;
        let pass = pending.remove(i);
        ready.extend_from_slice(pass.writes);
        order.push(pass);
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
}
