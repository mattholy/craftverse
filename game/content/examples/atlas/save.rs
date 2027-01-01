//! Round-trip the same edited section through all three official recipes.
use craftverse_engine::{
    coords::{Block, Section},
    registry::{Palette, Registry, StableId},
    save::{Archive, MemoryStore, Sections, Session, Store},
    terrain::{
        Generator,
        dimensions::{Catalog, Dimension},
    },
    world::{ChunkPos, Voxel},
};
use std::fmt::Write;

fn id(name: &str) -> StableId {
    name.to_owned().try_into().unwrap()
}

fn base(dim: &Dimension<'_>, palette: &Palette<'_>, pos: ChunkPos) -> Sections {
    let rock = Voxel {
        id: palette.id("sample:block:rock").unwrap(),
        opaque: true,
        state: None,
    };
    let layer = dim.section(Section([pos.0, 0, pos.1]), |_| rock).unwrap();
    Sections::from([(0, layer)])
}

pub fn replay(catalog: &Catalog, output: &mut String) {
    let registry = Registry::default();
    let key = id("sample:save:checkpoint");
    let mut session = Session::new(
        key.clone(),
        catalog,
        id("craftverse:template:standard"),
        Generator::new(42),
        vec![],
        |_| {
            registry
                .palette(&[id("sample:block:rock"), id("sample:block:marker")])
                .unwrap()
                .0
        },
    )
    .unwrap();
    let pos = ChunkPos(-1, 2);
    let at = Block([-2, 7, 36]);
    let clocks = [
        ("craftverse:world:overworld", 42),
        ("craftverse:world:nether", 12),
        ("craftverse:world:end", 99),
    ];
    for (name, tick) in clocks {
        let (dim, state) = session.get_mut(name).unwrap();
        let terrain = base(dim, state.palette(), pos);
        let marker = Voxel {
            id: state.palette().id("sample:block:marker").unwrap(),
            opaque: false,
            state: None,
        };
        let world = dim.storage();
        let generation = world.request(pos).unwrap();
        world.begin_generation(&generation).unwrap();
        world.load_sections(&generation, 0, terrain).unwrap();
        world.set(at, Some(marker)).unwrap();
        state.tick = tick;
    }
    let mut store = MemoryStore::default();
    session
        .commit(&mut store, |d, p, pos| Ok(Some(base(d, p, pos))))
        .unwrap();
    let bytes = store.read(&key, 1).unwrap().unwrap();
    let restored = Archive::latest(&store, &key, catalog, &[])
        .unwrap()
        .unwrap()
        .restore(catalog, &registry, |d, p, pos| Ok(base(d, p, pos)))
        .unwrap();
    for (name, tick) in clocks {
        let (dim, state) = restored.get(name).unwrap();
        assert_eq!(state.tick, tick);
        assert_eq!(
            dim.world().get(at).unwrap().unwrap().id,
            state.palette().id("sample:block:marker").unwrap()
        );
        writeln!(
            output,
            "save {name} {tick} {} {:?}",
            bytes.len(),
            dim.world().heights(-2, 36).unwrap()
        )
        .unwrap();
    }
    // Compare the entire archive, including the generator recipe and all deltas.
    output.push_str("archive ");
    for b in bytes {
        write!(output, "{b:02x}").unwrap();
    }
    output.push('\n');
}
