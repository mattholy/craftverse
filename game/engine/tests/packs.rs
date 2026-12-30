use craftverse_engine::{packs::Manifest, registry::Source};
#[test]
fn sdk_manifest_contract() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../../mod_sdk/examples/manifests.json")).unwrap();
    for group in ["valid", "invalid"] {
        for sample in cases[group].as_array().unwrap() {
            let result = Manifest::parse(Source {
                path: "manifest.json",
                json: &sample.to_string(),
            });
            assert_eq!(result.is_ok(), group == "valid", "{sample}: {result:?}");
        }
    }
}
