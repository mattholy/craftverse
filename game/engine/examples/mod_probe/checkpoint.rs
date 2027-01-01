use super::*;
use craftverse_engine::{
    mod_host::Fault,
    registry::StableId,
    save::{self, Archive, MemoryStore, Session, Store},
    terrain::{Generator, dimensions::Catalog},
};

fn host() -> (Active, Catalog, StableId) {
    let manifest = include_str!("../../../../tests/fixtures/packs/bell/manifest.json")
        .replace(r#""schedule""#, r#""state","schedule""#);
    let lib = [Package {
        source: "fixture",
        digest: "counter",
        manifest: &manifest,
        files: &[],
    }];
    let roots = BTreeMap::from([("bell".into(), "*".into())]);
    let lock = resolve(&lib, &roots).unwrap();
    let grant = Approval {
        package: &lock.packages[0],
        capabilities: &["events", "schedule", "state"],
        wasm: &wat::parse_str(include_str!("../../tests/fixtures/state.wat")).unwrap(),
    };
    let mut active = Active::default();
    active
        .restore_authorized(&lib, &lock, &Profile::default(), &[grant])
        .unwrap();
    let catalog = Catalog::freeze([(
        "test",
        r#"{
        "version":1,
        "dimensions":[{"id":"test:dimension:empty","algorithm":"Empty","bounds":[-64,128]}],
        "templates":[{"id":"test:template:standard","start":"test:world:home","instances":[
            {"id":"test:world:home","dimension":"test:dimension:empty","salt":0}
        ]}]
    }"#,
    )])
    .unwrap();
    (
        active,
        catalog,
        "test:save:world".to_owned().try_into().unwrap(),
    )
}

pub fn save(value: u8) -> Vec<u8> {
    let (active, catalog, world) = host();
    let mut live = Session::new(
        world.clone(),
        &catalog,
        "test:template:standard".to_owned().try_into().unwrap(),
        Generator::new(42),
        active.lock().extensions(),
        |_| active.registry().palette(&[]).unwrap().0,
    )
    .unwrap();
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    let mut store = MemoryStore::default();
    let signal = |value| Signal {
        target: active.lock().packages[0].clone(),
        value,
    };
    active
        .dispatch(&signal(value), &mut queue.sender(), &mut live.mods)
        .unwrap();
    assert_eq!(
        active.dispatch(&signal(250), &mut queue.sender(), &mut live.mods),
        Err(Fault::Trap)
    );
    assert_eq!(queue.step(|_, _| panic!()).unwrap().pending, 0);
    assert_eq!(live.commit(&mut store, |_, _, _| panic!()), Ok(1));
    active
        .dispatch(&signal(99), &mut queue.sender(), &mut live.mods)
        .unwrap();
    store.fail_next(save::Fault::BeforePublish);
    assert_eq!(
        live.commit(&mut store, |_, _, _| panic!()),
        Err(save::Error::Store(save::StoreError::WriteFailed))
    );
    assert_eq!(store.head(&world), Ok(1));
    store.read(&world, 1).unwrap().unwrap()
}

pub fn restore(bytes: &[u8]) -> u8 {
    let (active, catalog, world) = host();
    let archive = Archive::read(bytes, &catalog, &active.lock().extensions()).unwrap();
    assert_eq!(archive.manifest().world, world);
    let mut live = archive
        .restore(&catalog, active.registry(), |_, _, _| panic!())
        .unwrap();
    let mut queue = Scheduler::new(1.try_into().unwrap(), 1);
    let target = &active.lock().packages[0];
    active
        .dispatch(
            &Signal {
                target: target.clone(),
                value: 0,
            },
            &mut queue.sender(),
            &mut live.mods,
        )
        .unwrap();
    queue.step(|_, _| panic!()).unwrap();
    let mut result = None;
    queue
        .step(|event, _| {
            let Event::Message(signal) = event else {
                panic!()
            };
            assert_eq!(signal.target, *target);
            result = Some(signal.value);
        })
        .unwrap();
    result.unwrap()
}
