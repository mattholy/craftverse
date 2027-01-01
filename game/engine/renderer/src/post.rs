//! A data-only extension point. The host owns all resources, code and limits.
use crate::graph::{FRAME, Pass, Stage, schedule};

const BLOOM: &str = r#"{"passes":[{"op":"bloom","input":"color","output":"glow"}]}"#;

/// Local presentation preferences can only select the built-in pass. They
/// never extend the package's effect graph or supply shader source.
pub fn configure(json: &str, width: u32, height: u32) -> Result<(Vec<Pass>, f64), &'static str> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Preference {
        bloom: f64,
    }
    if json.len() > 4096 {
        return Err("cv:budget");
    }
    if let Ok(Preference { bloom }) = serde_json::from_str(json) {
        if !(0.0..=1.0).contains(&bloom) {
            return Err("cv:graph");
        }
        return Ok((compile(BLOOM, width, height)?, bloom));
    }
    Ok((compile(json, width, height)?, 1.0))
}

/// At most one full-resolution four-channel attachment and one fixed 7x7 filter.
pub fn compile(json: &str, width: u32, height: u32) -> Result<Vec<Pass>, &'static str> {
    if width == 0
        || height == 0
        || width.max(height) > 4096
        || u64::from(width) * u64::from(height) > 1920 * 1080
    {
        return Err("cv:budget");
    }
    craftverse_engine::packs::validate_effect(json)?;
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
    const SAMPLE: &str = BLOOM;
    #[test]
    fn local_bloom_only_changes_the_bounded_strength() {
        let (plan, intensity) = configure(SAMPLE, 1280, 720).unwrap();
        assert_eq!(intensity, 1.);
        let (selected, strength) = configure(r#"{"bloom":0.3}"#, 1280, 720).unwrap();
        assert_eq!(plan.len(), selected.len());
        assert_eq!(strength, 0.3);
        assert!(configure(r#"{"bloom":0.5}"#, 3000, 2000).is_err());
        for settings in [
            r#"{"bloom":-1}"#,
            r#"{"bloom":1.01}"#,
            r#"{"bloom":1,"passes":[]}"#,
            r#"{"bloom":1,"code":"x"}"#,
        ] {
            assert!(configure(settings, 1280, 720).is_err());
        }
        assert!(compile(r#"{"bloom":0.3}"#, 1280, 720).is_err());
    }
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
