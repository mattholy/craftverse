//! A data-only extension point. The host owns all resources, code and limits.
use crate::graph::{FRAME, Pass, Stage, schedule};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Graph {
    passes: Vec<Node>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Node {
    op: String,
    input: String,
    output: String,
}

/// At most one full-resolution four-channel attachment and one fixed 7x7 filter.
pub fn compile(json: &str, width: u32, height: u32) -> Result<Vec<Pass>, &'static str> {
    if json.len() > 4096
        || width == 0
        || height == 0
        || width.max(height) > 4096
        || u64::from(width) * u64::from(height) > 1920 * 1080
    {
        return Err("cv:budget");
    }
    let graph: Graph = serde_json::from_str(json).map_err(|_| "cv:graph")?;
    if graph.passes.len() > 1 {
        return Err("cv:budget");
    }
    let Some(node) = graph.passes.first() else {
        return Err("cv:graph");
    };
    if node.op != "bloom" || node.input != "color" || node.output != "glow" {
        return Err("cv:graph");
    }
    schedule(
        &[
            FRAME[0],
            FRAME[1],
            Pass {
                stage: Stage::Bloom,
                reads: &["color"],
                writes: &["glow"],
            },
            Pass {
                stage: Stage::Present,
                reads: &["glow"],
                writes: &["display"],
            },
        ],
        &["surface", "blocks", "camera"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLE: &str = r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#;
    #[test]
    fn bloom_is_the_only_extension_before_presentation() {
        let plan = compile(SAMPLE, 1920, 1080).unwrap();
        assert_eq!(
            plan.iter().map(|p| p.stage).collect::<Vec<_>>(),
            [Stage::Sky, Stage::Opaque, Stage::Bloom, Stage::Present]
        );
        for graph in [
            SAMPLE.replace("color", "hud"),
            SAMPLE.replace("color", "glow"),
            SAMPLE.replace("bloom", "wgsl"),
            SAMPLE.replace("glow", "display"),
            SAMPLE.replace("\"op\"", "\"script\":true,\"op\""),
            "{}".into(),
            "bad".into(),
        ] {
            assert!(compile(&graph, 800, 600).is_err());
        }
    }
    #[test]
    fn budgets_apply_before_gpu_allocation() {
        for (w, h) in [(1921, 1080), (4097, 1), (0, 1), (u32::MAX, u32::MAX)] {
            assert!(compile(SAMPLE, w, h).is_err());
        }
        assert!(compile(&" ".repeat(4097), 1, 1).is_err());
        assert!(
            compile(
                &SAMPLE.replace("}]", r#"},{"op":"bloom","input":"glow","output":"glow2"}]"#),
                1,
                1
            )
            .is_err()
        );
    }
}
