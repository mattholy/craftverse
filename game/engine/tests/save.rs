use craftverse_engine::{
    registry::StableId,
    save::{Error, LegacyHome, Manifest},
    terrain::Generator,
};

fn id(s: &str) -> StableId {
    s.to_owned().try_into().unwrap()
}
fn home() -> LegacyHome {
    LegacyHome {
        template: id("craftverse:template:standard"),
        instance: id("craftverse:world:overworld"),
    }
}
const LEGACY: &[u8] = include_bytes!("fixtures/save-v1.json");

#[test]
fn single_dimension_fixture_retains_recipe_slots_and_full_width_clock() {
    let m = Manifest::read(LEGACY, home()).unwrap();
    assert_eq!(m.world, id("test:save:old"));
    assert_eq!(m.generator(), Ok(Generator::new(42)));
    assert_eq!(m.revision, 7);
    assert_eq!(m.dimensions[0].tick, (1 << 53) + 1);
    assert_eq!(
        m.dimensions[0].palette,
        [id("test:block:rock"), id("test:block:glass")]
    );
    assert_eq!(m.extensions[0].version, "1.2.0");
    let new = Manifest::new(
        m.world,
        u64::MAX,
        m.template,
        Generator::new(u64::MAX),
        m.extensions,
        m.dimensions,
    )
    .unwrap();
    assert_eq!(Manifest::read(&new.encode().unwrap(), home()).unwrap(), new);
    assert_eq!(new.generator(), Ok(Generator::new(u64::MAX)));
}

#[test]
fn refuse_ambiguous_content_or_recipes() {
    let mut m = Manifest::read(LEGACY, home()).unwrap();
    m.dimensions[0].palette.push(id("test:block:glass"));
    assert_eq!(m.encode(), Err(Error::Invalid));
    m.dimensions[0].palette.pop();
    m.extensions.push(m.extensions[0].clone());
    assert_eq!(m.encode(), Err(Error::Invalid));
    let mut data: serde_json::Value = serde_json::from_slice(LEGACY).unwrap();
    data["generator"]["version"] = 11.into();
    assert!(matches!(
        Manifest::read(data.to_string().as_bytes(), home()),
        Err(Error::Generator(_))
    ));
}

use craftverse_engine::{
    coords::{Block, Local, Section},
    registry::{BlockState, Facing, Registry},
    save::{ChunkImage, Encoding, Sections},
    world::{ChunkPos, Phase, Voxel, World},
};

const POS: ChunkPos = ChunkPos(-1, 2);
fn generating() -> (World, craftverse_engine::world::Generation) {
    let mut w = World::default();
    let generation = w.request(POS).unwrap();
    w.begin_generation(&generation).unwrap();
    (w, generation)
}

#[test]
fn sparse_and_dense_round_trip_and_measure() {
    use std::time::Instant;
    let names = [id("test:block:rock"), id("test:block:glass")];
    let (_, slots) = Registry::default().palette(&names).unwrap();
    let rock = Voxel {
        id: slots[0],
        opaque: true,
        state: None,
    };
    let glass = Voxel {
        id: slots[1],
        opaque: false,
        state: Some(BlockState {
            facing: Facing::West,
            brightness: 7.try_into().unwrap(),
        }),
    };
    let mut base = Sections::new();
    let generator = Generator::new(42);
    for y in -2..=0 {
        let data = generator.section(Section([-1, y, 2]), |_| rock).unwrap();
        base.insert(y, data);
    }
    let (mut w, generation) = generating();
    w.load_sections(&generation, 10, base.clone()).unwrap();
    w.edit([
        (Block([-2, -4, 34]), None),
        (Block([-1, 16, 32]), Some(glass)),
    ])
    .unwrap();
    for dense in [false, true] {
        if dense {
            w.edit((-32..16).flat_map(|y| {
                (-16..0).flat_map(move |x| (32..48).map(move |z| (Block([x, y, z]), Some(glass))))
            }))
            .unwrap();
        }
        let mut sizes = vec![];
        for encoding in [Encoding::Delta, Encoding::Full] {
            let repeats = if cfg!(debug_assertions) { 1 } else { 32 };
            let mut save = 0;
            let mut restore = 0;
            let mut out = World::default();
            let mut size = 0;
            for _ in 0..repeats {
                let start = Instant::now();
                let image = ChunkImage::capture(&w, POS, encoding, &base).unwrap();
                let bytes = serde_json::to_vec(&image).unwrap();
                save += start.elapsed().as_nanos();
                size = bytes.len();
                let start = Instant::now();
                let image: ChunkImage = serde_json::from_slice(&bytes).unwrap();
                let generation;
                (out, generation) = generating();
                image.load(&mut out, &generation, &slots, &base).unwrap();
                restore += start.elapsed().as_nanos();
            }
            println!(
                "dense={dense} {encoding:?} bytes={size} n={repeats} mean_save_us={} mean_load_us={}",
                save / repeats / 1000,
                restore / repeats / 1000
            );
            sizes.push(size);
            assert_eq!(out.revision(POS), w.revision(POS));
            for x in -16..0 {
                for z in 32..48 {
                    assert_eq!(out.heights(x, z), w.heights(x, z));
                    for y in -32..32 {
                        let at = Block([x, y, z]);
                        assert_eq!(out.get(at), w.get(at));
                    }
                }
            }
        }
        assert_eq!(sizes[1] < sizes[0], dense);
    }
}

#[test]
fn remap_slots_and_reject_wrong_base_before_publish() {
    let names = [id("test:block:a"), id("test:block:b")];
    let (_, slots) = Registry::default().palette(&names).unwrap();
    let v = |i: usize| Voxel {
        id: slots[i],
        opaque: true,
        state: None,
    };
    let at = Local::new([0; 3]).unwrap();
    let mut base = Sections::new();
    base.entry(-1).or_default().set(at, Some(v(0)));
    let (mut w, generation) = generating();
    w.load_sections(&generation, 0, base.clone()).unwrap();
    w.set(Block([-16, 0, 32]), Some(v(1))).unwrap();
    for encoding in [Encoding::Full, Encoding::Delta] {
        let image = ChunkImage::capture(&w, POS, encoding, &base).unwrap();
        let (mut out, generation) = generating();
        let remap = [slots[1], slots[0]];
        if encoding == Encoding::Delta {
            assert_eq!(
                image.load(&mut out, &generation, &remap, &base),
                Err(Error::Invalid)
            );
            assert_eq!(out.phase(POS), Phase::Generating);
        }
        let mut regenerated = base.clone();
        regenerated.get_mut(&-1).unwrap().set(at, Some(v(1)));
        image
            .load(&mut out, &generation, &remap, &regenerated)
            .unwrap();
        assert_eq!(out.get(Block([-16, -16, 32])), Ok(Some(v(1))));
        assert_eq!(out.get(Block([-16, 0, 32])), Ok(Some(v(0))));
    }
}

use craftverse_engine::save::{Fault, MemoryStore, Store, StoreError};

#[test]
fn failed_writes_do_not_advance_the_head_or_clear_dirty_chunks() {
    let mut store = MemoryStore::default();
    let key = id("test:save:one");
    let other = id("test:save:two");
    store.fail_next(Fault::AfterBytes(0));
    assert_eq!(store.commit(&key, 0, b"data"), Err(StoreError::WriteFailed));
    assert!(store.revisions(&key).unwrap().is_empty());
    assert_eq!(store.commit(&key, 0, b"first"), Ok(1));
    assert_eq!(store.commit(&other, 0, b"independent"), Ok(1));
    let (mut w, generation) = generating();
    w.finish_generation(&generation).unwrap();
    let (_, slots) = Registry::default().palette(&[id("test:block:a")]).unwrap();
    w.set(
        Block([-1, 0, 32]),
        Some(Voxel {
            id: slots[0],
            state: None,
            opaque: true,
        }),
    )
    .unwrap();
    let bytes = serde_json::to_vec(
        &ChunkImage::capture(&w, POS, Encoding::Full, &Sections::new()).unwrap(),
    )
    .unwrap();
    for fault in [Fault::AfterBytes(3), Fault::BeforePublish] {
        store.fail_next(fault);
        let pending = w.begin_save(POS).unwrap();
        assert_eq!(store.commit(&key, 1, &bytes), Err(StoreError::WriteFailed));
        drop(pending);
        assert_eq!(w.phase(POS), Phase::Dirty);
        assert_eq!(store.head(&key), Ok(1));
        assert_eq!(store.revisions(&key), Ok(vec![1]));
        assert_eq!(store.read(&key, 2), Ok(None));
    }
    let pending = w.begin_save(POS).unwrap();
    assert_eq!(store.commit(&key, 1, &bytes), Ok(2));
    pending.confirm();
    assert_eq!(w.phase(POS), Phase::Ready);
    assert_eq!(store.commit(&key, 1, b"stale"), Err(StoreError::Conflict));
    assert_eq!(store.revisions(&key), Ok(vec![1, 2]));
    assert_eq!(store.read(&key, 1).unwrap().unwrap(), b"first");
    assert_eq!(store.read(&key, 2), Ok(Some(bytes)));
    assert_eq!(store.read(&other, 1).unwrap().unwrap(), b"independent");
}

use craftverse_engine::{
    save::{Archive, Extension},
    terrain::dimensions::Catalog,
};

fn catalog() -> Catalog {
    Catalog::freeze([(
        "test",
        r#"{
        "version":1,
        "dimensions":[{"id":"test:dimension:empty","algorithm":"Empty","bounds":[-64,128]}],
        "templates":[{"id":"test:template:standard","start":"test:world:home","instances":[
            {"id":"test:world:away","dimension":"test:dimension:empty","salt":2},
            {"id":"test:world:home","dimension":"test:dimension:empty","salt":0}
        ]}]
    }"#,
    )])
    .unwrap()
}

fn legacy_world() -> (Vec<u8>, Vec<Extension>) {
    let manifest: serde_json::Value = serde_json::from_slice(LEGACY).unwrap();
    let installed = Manifest::read(LEGACY, home()).unwrap().extensions;
    let bytes = serde_json::to_vec(&serde_json::json!({
        "manifest":manifest,
        "entities":{"last":3,"entities":[{"id":3,"block":[0,5,1],"offset":[1,0,0],"size":[8,16,8],"velocity":[0,0,2],"target":null}]},
        "chunks":[{"pos":[-1,2],"revision":4,"payload":{"Full":[[-1,[[0,3,[1,null,false]]]]]}}]
    })).unwrap();
    (bytes, installed)
}

#[test]
fn migrate_to_separate_generation_and_diagnose_damaged_inputs() {
    let catalog = catalog();
    let (original, mut installed) = legacy_world();
    let mut store = MemoryStore::default();
    let key = id("test:save:old");
    for n in 0..7 {
        store.commit(&key, n, &original).unwrap();
    }
    let copy = Archive::migrate(
        &original,
        &catalog,
        id("test:template:standard"),
        &installed,
    )
    .unwrap();
    let mut bytes = copy.encode().unwrap();
    assert_eq!(copy.manifest().revision, 8);
    assert_eq!(store.commit(&key, 7, &bytes), Ok(8));
    assert_eq!(store.read(&key, 7), Ok(Some(original)));
    let restored = Archive::read(&bytes, &catalog, &installed).unwrap();
    assert_eq!(restored.encode().unwrap(), bytes);
    for end in 0..bytes.len() {
        assert_eq!(
            Archive::read(&bytes[..end], &catalog, &installed).err(),
            Some(Error::Truncated)
        );
    }
    assert_eq!(
        Archive::read(&bytes, &catalog, &[]).err(),
        Some(Error::MissingDependency("test".into()))
    );
    installed[0].digest.push('!');
    assert_eq!(
        Archive::read(&bytes, &catalog, &installed).err(),
        Some(Error::DependencyMismatch("test".into()))
    );
    bytes[4] = 99;
    assert_eq!(
        Archive::read(&bytes, &catalog, &installed).err(),
        Some(Error::UnknownFormat(99))
    );
    bytes[4] = 2;
    *bytes.last_mut().unwrap() ^= 1;
    assert_eq!(
        Archive::read(&bytes, &catalog, &installed).err(),
        Some(Error::Corrupt)
    );
}

use craftverse_engine::{
    physics::Aabb,
    save::{Session, Travel},
};

#[test]
fn legacy_entities_and_edits_land_only_in_the_primary_instance() {
    let (old, installed) = legacy_world();
    let catalog = catalog();
    let registry = Registry::default();
    let archive =
        Archive::migrate(&old, &catalog, id("test:template:standard"), &installed).unwrap();
    let session = archive
        .restore(&catalog, &registry, |_, _, _| panic!("full image"))
        .unwrap();
    let (home, state) = session.get("test:world:home").unwrap();
    assert_eq!(state.tick, (1 << 53) + 1);
    let (actor, components) = state.entities.iter().next().unwrap();
    assert_eq!(actor.value(), 3);
    assert_eq!(components.velocity, [0, 0, 2]);
    let voxel = home.world().get(Block([-16, -16, 32])).unwrap().unwrap();
    assert_eq!(Some(voxel.id), state.palette().id("test:block:glass"));
    assert_eq!(home.world().revision(POS), Some(4));
    let (away, state) = session.get("test:world:away").unwrap();
    assert_eq!(state.tick, 0);
    assert_eq!(state.entities.iter().count(), 0);
    assert_eq!(away.world().phase(POS), Phase::Unloaded);
}

#[test]
fn transfers_and_edits_commit_together_or_not_at_all() {
    let catalog = catalog();
    let registry = Registry::default();
    let mut store = MemoryStore::default();
    let key = id("test:save:session");
    let mut live = Session::new(
        key.clone(),
        &catalog,
        id("test:template:standard"),
        Generator::new(42),
        vec![],
        |name| {
            let mut names = [id("test:block:a"), id("test:block:b")];
            if name.as_str() == "test:world:away" {
                names.reverse();
            }
            registry.palette(&names).unwrap().0
        },
    )
    .unwrap();
    let at = Block([-1, 4, 33]);
    for (name, tick) in [("test:world:home", 23), ("test:world:away", 46)] {
        let (dim, state) = live.get_mut(name).unwrap();
        state.tick = tick;
        let world = dim.storage();
        let generation = world.request(POS).unwrap();
        world.begin_generation(&generation).unwrap();
        world.finish_generation(&generation).unwrap();
        let first = state.palette().names()[0].as_str();
        world
            .set(
                at,
                Some(Voxel {
                    id: state.palette().id(first).unwrap(),
                    state: None,
                    opaque: true,
                }),
            )
            .unwrap();
    }
    let body = Aabb::new(at, [0; 3], [128; 3]).unwrap();
    let actor = live
        .get_mut("test:world:home")
        .unwrap()
        .1
        .entities
        .spawn(body)
        .unwrap();
    live.travel.push(Travel {
        instance: id("test:world:home"),
        entity: actor,
        return_instance: id("test:world:away"),
        return_block: [0, 1, 2],
        epoch: 9,
    });
    assert_eq!(
        live.commit(&mut store, |d, _, _| Ok((d.scope().instance.as_str()
            == "test:world:home")
            .then(Sections::new))),
        Ok(1)
    );
    let recover = |s: &MemoryStore| {
        Archive::latest(s, &key, &catalog, &[])
            .unwrap()
            .unwrap()
            .restore(&catalog, &registry, |_, _, _| Ok(Sections::new()))
            .unwrap()
    };
    let (home, state) = live.get_mut("test:world:home").unwrap();
    state.entities.despawn(actor).unwrap();
    home.storage().set(at, None).unwrap();
    state.tick += 1;
    let (away, state) = live.get_mut("test:world:away").unwrap();
    away.storage().set(at, None).unwrap();
    state.tick += 2;
    let other = state.entities.spawn(body).unwrap();
    assert_eq!(
        live.commit(&mut store, |_, _, _| Ok(None)),
        Err(Error::Invalid)
    );
    live.travel[0] = Travel {
        instance: id("test:world:away"),
        entity: other,
        return_instance: id("test:world:home"),
        return_block: at.0,
        epoch: 10,
    };
    store.fail_next(Fault::AfterBytes(500));
    assert_eq!(
        live.commit(&mut store, |_, _, _| Ok(None)),
        Err(Error::Store(StoreError::WriteFailed))
    );
    assert_eq!(live.revision(), 1);
    let previous = recover(&store);
    assert_eq!(previous.travel[0].epoch, 9);
    for (name, tick, tile, actors) in [
        ("test:world:home", 23, "test:block:a", 1),
        ("test:world:away", 46, "test:block:b", 0),
    ] {
        let (dim, state) = previous.get(name).unwrap();
        assert_eq!(state.tick, tick);
        assert_eq!(state.entities.iter().count(), actors);
        assert_eq!(
            Some(dim.world().get(at).unwrap().unwrap().id),
            state.palette().id(tile)
        );
        assert_eq!(live.get(name).unwrap().0.world().phase(POS), Phase::Dirty);
    }
    assert_eq!(live.commit(&mut store, |_, _, _| Ok(None)), Ok(2));
    for name in ["test:world:home", "test:world:away"] {
        live.get_mut(name).unwrap().0.storage().unload(POS).unwrap();
    }
    assert_eq!(live.commit(&mut store, |_, _, _| panic!("unloaded")), Ok(3));
    let current = recover(&store);
    assert_eq!(current.travel, live.travel);
    for (name, tick, actors) in [("test:world:home", 24, 0), ("test:world:away", 48, 1)] {
        let (dim, state) = current.get(name).unwrap();
        assert_eq!(state.tick, tick);
        assert_eq!(state.entities.iter().count(), actors);
        assert_eq!(dim.world().get(at), Ok(None));
        assert_eq!(dim.world().revision(POS), Some(2));
    }
}

#[test]
fn malformed_chunk_or_wrong_recipe_cannot_restore_a_partial_realm() {
    let catalog = catalog();
    let (old, installed) = legacy_world();
    let mut input: serde_json::Value = serde_json::from_slice(&old).unwrap();
    input["chunks"][0]["payload"]["Full"][0][1][0][1] = 4097.into();
    let archive = Archive::migrate(
        input.to_string().as_bytes(),
        &catalog,
        id("test:template:standard"),
        &installed,
    )
    .unwrap();
    let registry = Registry::default();
    assert!(matches!(
        archive.restore(&catalog, &registry, |_, _, _| unreachable!()),
        Err(Error::Invalid)
    ));
    let archive =
        Archive::migrate(&old, &catalog, id("test:template:standard"), &installed).unwrap();
    let changed = Catalog::freeze([(
        "test",
        r#"{
        "version":2,
        "dimensions":[{"id":"test:dimension:empty","algorithm":"Empty","bounds":[-64,128]}],
        "templates":[{"id":"test:template:standard","start":"test:world:home","instances":[
            {"id":"test:world:away","dimension":"test:dimension:empty","salt":3},
            {"id":"test:world:home","dimension":"test:dimension:empty","salt":0}
        ]}]
    }"#,
    )])
    .unwrap();
    assert!(matches!(
        archive.restore(&changed, &registry, |_, _, _| unreachable!()),
        Err(Error::DependencyMismatch(_))
    ));
}
