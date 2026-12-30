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

/// Shared with the renderer so unsupported graphs cannot enter an active pack set.
pub fn validate_effect(json: &str) -> Result<(), &'static str> {
    if json.len() > 4096 {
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
    Ok(())
}
