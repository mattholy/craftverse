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

use craftverse_engine::packs::{Lock, Package, ResolveError, resolve};
use std::collections::BTreeMap;

fn package(json: &str) -> Package<'_> {
    Package {
        source: "local",
        digest: "test-digest",
        manifest: json,
    }
}
fn roots(ids: &[&str]) -> BTreeMap<String, String> {
    ids.iter().map(|&id| (id.into(), "*".into())).collect()
}
const A: &str = r#"{"format":1,"type":"mod","id":"a","name":"A","version":"1.0.0","dependencies":{"b":"^1.0.0"}}"#;
const B: &str = r#"{"format":1,"type":"mod","id":"b","name":"B","version":"1.2.0"}"#;
const C: &str = r#"{"format":1,"type":"resource","id":"c","name":"C","version":"1.0.0","dependencies":{"b":"~1.2.0"}}"#;

#[test]
fn deterministic_lock_backtracks_and_pins_exact_versions() {
    let high = B.replace("1.2.0", "1.10.0");
    let patch = B.replace("1.2.0", "1.2.3");
    let incompatible = B
        .replace("1.2.0", "1.11.0")
        .replace('}', r#","engine":"^9.0.0"}"#);
    let mut lib = [A, B, C, &high, &patch, &incompatible].map(package);
    let lock = resolve(&lib, &roots(&["a", "c"])).unwrap();
    assert_eq!(
        lock.packages
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["b", "a", "c"]
    );
    assert_eq!(lock.packages[0].version, "1.2.3");
    assert_eq!(lock.extensions().len(), 2);
    assert_eq!(lock.extensions()[0].digest, "test-digest");
    lib.reverse();
    let bytes = serde_json::to_vec(&lock).unwrap();
    assert_eq!(serde_json::from_slice::<Lock>(&bytes).unwrap(), lock);
    assert_eq!(
        bytes,
        serde_json::to_vec(&resolve(&lib, &roots(&["c", "a"])).unwrap()).unwrap()
    );
    assert_eq!(
        resolve(&lib, &roots(&["a"])).unwrap().packages[0].version,
        "1.10.0"
    );
    assert_eq!(
        resolve(&lib, &BTreeMap::from([("b".into(), "1.2.0".into())]))
            .unwrap()
            .packages[0]
            .version,
        "1.2.0"
    );
}

#[test]
fn errors_are_distinct_and_bad_candidates_can_be_skipped() {
    let cycle = B.replace('}', r#","dependencies":{"a":"*"}}"#);
    let conflict = B.replace('}', r#","conflicts":{"a":"=1.0.0"}}"#);
    let bad = B.replace("1.2.0", "2.0.0");
    let solve = |items: &[Package<'_>]| resolve(items, &roots(&["a"]));
    assert_eq!(solve(&[package(A)]), Err(ResolveError::Missing("b".into())));
    assert_eq!(
        solve(&[A, &bad].map(package)),
        Err(ResolveError::Version("b".into()))
    );
    assert_eq!(
        solve(&[A, &cycle].map(package)),
        Err(ResolveError::Cycle("a".into()))
    );
    assert_eq!(
        solve(&[&conflict, A].map(package)),
        Err(ResolveError::Conflict("b".into(), "a".into()))
    );
    assert_eq!(
        solve(&[A, B, B].map(package)),
        Err(ResolveError::Duplicate("b".into()))
    );
    for unusable in [cycle, conflict] {
        let high = unusable.replace("1.2.0", "1.3.0");
        assert_eq!(
            solve(&[A, &high, B].map(package)).unwrap().packages[0].version,
            "1.2.0"
        );
    }
}
