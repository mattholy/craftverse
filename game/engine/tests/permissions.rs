use craftverse_engine::{
    network::Key,
    packs::{Active, LoadError, Manifest, Package},
    registry::{Source, StableId},
};
use std::collections::BTreeMap;

const A: &str = r#"{"format":1,"type":"mod","id":"a-1","name":"A","version":"1.0.0","permission":["open","2nd_key-1"]}"#;
const B: &str =
    r#"{"format":1,"type":"mod","id":"b","name":"B","version":"1.0.0","permission":["open"]}"#;

fn package(manifest: &str) -> Package<'_> {
    Package {
        source: "local",
        digest: "v1",
        manifest,
        files: &[],
    }
}

fn player(seed: u8) -> Key {
    let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
    Key::ed25519(key.verifying_key().to_bytes()).unwrap()
}

fn roots(ids: &[&str]) -> BTreeMap<String, String> {
    ids.iter().map(|&id| (id.into(), "*".into())).collect()
}

#[test]
fn only_mods_can_declare_unique_local_names() {
    let parse = |json: &str| {
        Manifest::parse(Source {
            path: "manifest.json",
            json,
        })
    };
    assert!(parse(&B.replace("open", &"a".repeat(64))).is_ok());
    assert!(parse(&B.replace(r#"["open"]"#, "[]")).is_ok());
    for invalid in [
        "",
        "Open",
        "a:permission:open",
        "two.words",
        &"a".repeat(65),
    ] {
        assert!(parse(&B.replace("open", invalid)).is_err());
    }
    for invalid in ["null", "true", r#""open""#, r#"["open","open"]"#] {
        assert!(parse(&B.replace(r#"["open"]"#, invalid)).is_err());
    }
    for kind in [
        r#""resource""#,
        r#""shader","graph":"effects.json""#,
        r#""modpack","dependencies":{"b":"*"}"#,
    ] {
        assert!(parse(&A.replace(r#""mod""#, kind)).is_err());
    }
    assert!(parse(&B.replace("mod", "resource").replace(r#"["open"]"#, "[]")).is_err());
}

#[test]
fn grants_are_scoped_to_a_world_exact_package_and_full_player_key() {
    let packages = [A, B].map(package);
    let roots = roots(&["a-1", "b"]);
    let mut world = Active::default();
    world.activate(&packages, &roots).unwrap();
    assert_eq!(
        world
            .permission_ids()
            .map(StableId::as_str)
            .collect::<Vec<_>>(),
        [
            "a-1:permission:2nd_key-1",
            "a-1:permission:open",
            "b:permission:open"
        ]
    );
    let lock = world.lock().clone();
    let (a, b) = (&lock.packages[0], &lock.packages[1]);
    let user = player(1);
    assert!(!world.has_permission(Some(user), a, "open"));
    assert!(world.grant_permission(user, a, "open"));
    assert!(!world.grant_permission(user, a, "open"));
    assert!(world.has_permission(Some(user), a, "open"));
    assert!(!world.has_permission(Some(player(2)), a, "open"));
    assert!(!world.has_permission(None, a, "open"));
    assert!(!world.has_permission(Some(user), b, "open"));
    assert!(!world.has_permission(Some(user), a, "2nd_key-1"));
    for invalid in ["unknown", "a-1:permission:open", ""] {
        assert!(!world.grant_permission(user, b, invalid));
        assert!(!world.has_permission(Some(user), b, invalid));
        assert!(!world.revoke_permission(user, b, invalid));
    }
    let mut another = Active::default();
    another.restore(&packages, &lock).unwrap();
    assert!(!another.has_permission(Some(user), a, "open"));
    assert!(world.revoke_permission(user, a, "open"));
    assert!(!world.revoke_permission(user, a, "open"));
    assert!(!world.has_permission(Some(user), a, "open"));
}

#[test]
fn failed_activation_rolls_back_and_success_only_retains_identical_owners() {
    let mut world = Active::default();
    let first = [A, B].map(package);
    let both = roots(&["a-1", "b"]);
    world.activate(&first, &both).unwrap();
    let original = world.lock().clone();
    let (a, b) = (&original.packages[0], &original.packages[1]);
    let user = player(7);
    assert!(world.grant_permission(user, a, "open"));
    assert!(world.grant_permission(user, b, "open"));

    let update = A.replace("1.0.0", "2.0.0");
    let invalid = Package {
        files: &[Source {
            path: "data/blocks/test.json",
            json: "{}",
        }],
        ..package(&update)
    };
    assert!(matches!(
        world.activate(&[invalid, package(B)], &both),
        Err(LoadError::Register(_))
    ));
    assert_eq!(world.lock(), &original);
    assert!(world.has_permission(Some(user), a, "open"));

    let new = package(&update);
    world.activate(&[new, package(B)], &both).unwrap();
    let current = world.lock().packages[0].clone();
    assert!(!world.has_permission(Some(user), &current, "open"));
    assert!(!world.grant_permission(user, a, "open"));
    assert!(world.grant_permission(user, &current, "open"));
    assert!(!world.revoke_permission(user, a, "open"));
    let changed = Package {
        digest: "changed",
        ..new
    };
    world.activate(&[changed, package(B)], &both).unwrap();
    assert!(!world.has_permission(Some(user), &world.lock().packages[0], "open"));
    assert!(world.has_permission(Some(user), b, "open"));

    world.activate(&first, &roots(&["a-1"])).unwrap();
    assert!(!world.permission_ids().any(|id| id.package() == "b"));
    assert!(!world.grant_permission(user, b, "open"));
    world.restore(&first, &original).unwrap();
    assert!(!world.has_permission(Some(user), b, "open"));
    assert!(!world.has_permission(Some(user), a, "open"));
}
