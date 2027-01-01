//! Cross-process fixture for the browser storage test. Only binary archive
//! bytes cross stdout/stdin. The reader reconstructs all three official realms.
use craftverse_engine::{
    coords::{Block, Section},
    physics::Aabb,
    registry::{Registry, StableId},
    save::{Archive, Destination, MemoryStore, Reference, Session, Store, Travel},
    terrain::Generator,
    world::{ChunkPos, Voxel},
};
use std::io::{Read, Write};

const INSTANCES: [&str; 3] = [
    "craftverse:world:overworld",
    "craftverse:world:nether",
    "craftverse:world:end",
];
const POS: ChunkPos = ChunkPos(-1, 2);
const AT: Block = Block([-2, 7, 36]);

fn id(name: &str) -> StableId {
    name.to_owned().try_into().unwrap()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap();
    let key = id(&format!(
        "local:save:w{}",
        args.next().unwrap().replace('-', "")
    ));
    let slot: usize = args.next().unwrap().parse().unwrap();
    let catalog = craftverse_content::catalog();
    let registry = Registry::default();
    // The archive must carry the same terrain settings as the live start dimension.
    let template = catalog.template("craftverse:template:standard").unwrap();
    let start = template
        .instances
        .iter()
        .find(|i| i.id == template.start)
        .unwrap();
    let surface = catalog.dimension(start.dimension.as_str()).unwrap();
    let seed = Generator::new(42 ^ start.salt)
        .with_wild(surface.wild)
        .with_foothills(surface.foothills)
        .and_then(|g| g.with_highlands(surface.highlands))
        .unwrap();
    let code = |i: usize| (slot * INSTANCES.len() + i + 1) as i32;
    let marker = |i| id(&format!("fixture:block:tile{}", code(i)));
    let body = |i| Aabb::new(Block([-2, 8, 36]), [code(i), 0, 0], [128; 3]).unwrap();
    let names = [id("fixture:block:rock"), marker(0), marker(1), marker(2)];

    let references = |instance: &str| {
        let dest = Destination {
            world: key.clone(),
            instance: id(instance),
            block: AT.0,
        };
        vec![
            Reference::Portal {
                instance: id(INSTANCES[0]),
                block: AT.0,
                to: dest.clone(),
            },
            Reference::Map {
                id: id("fixture:item:map"),
                center: dest,
            },
        ]
    };
    if mode == "write" {
        let mut session = Session::new(
            key.clone(),
            &catalog,
            id("craftverse:template:standard"),
            seed,
            vec![],
            |_| registry.palette(&names).unwrap().0,
        )
        .unwrap();
        for (i, name) in INSTANCES.iter().enumerate() {
            let (dim, state) = session.get_mut(name).unwrap();
            let block = |n: usize| Voxel {
                id: state.palette().id(names[n].as_str()).unwrap(),
                opaque: true,
                state: None,
            };
            let section = dim.section(Section([-1, 0, 2]), |_| block(0)).unwrap();
            let world = dim.storage();
            let ticket = world.request(POS).unwrap();
            world.begin_generation(&ticket).unwrap();
            world.load_sections(&ticket, 0, [(0, section)]).unwrap();
            world.set(AT, Some(block(i + 1))).unwrap();
            state.tick = code(i) as u64;
            let entity = state.entities.spawn(body(i)).unwrap();
            state
                .entities
                .set_motion(entity, body(i), [0, 0, code(i)])
                .unwrap();
            if i == slot {
                session.travel.push(Travel {
                    instance: id(name),
                    entity,
                    return_instance: id(INSTANCES[2]),
                    return_block: AT.0,
                    epoch: code(i) as u64,
                });
            }
        }
        let mut store = MemoryStore::default();
        session.references = references("fixture:world:missing");
        assert!(session.commit(&mut store, |_, _, _| Ok(None)).is_err());
        assert_eq!(session.revision(), 0);
        session.references = references(INSTANCES[1]);
        session.commit(&mut store, |_, _, _| Ok(None)).unwrap();
        std::io::stdout()
            .write_all(&store.read(&key, 1).unwrap().unwrap())
            .unwrap();
        return;
    }
    assert_eq!(mode, "read");
    let mut bytes = vec![];
    std::io::stdin().read_to_end(&mut bytes).unwrap();
    let archive = Archive::read(&bytes, &catalog, &[]).unwrap();
    assert_eq!(archive.manifest().world, key);
    assert_eq!(archive.manifest().generator(), Ok(seed));
    let loaded = archive
        .restore(&catalog, &registry, |_, _, _| unreachable!())
        .unwrap();
    assert_eq!(loaded.references, references(INSTANCES[1]));
    assert_eq!(loaded.travel.len(), 1);
    for (i, name) in INSTANCES.iter().enumerate() {
        let (dim, state) = loaded.get(name).unwrap();
        assert_eq!(state.tick, code(i) as u64);
        assert_eq!(
            Some(dim.world().get(AT).unwrap().unwrap().id),
            state.palette().id(marker(i).as_str())
        );
        let mut rows = state.entities.iter();
        let (entity, components) = rows.next().unwrap();
        assert!(rows.next().is_none());
        assert_eq!(components.body, body(i));
        assert_eq!(components.velocity, [0, 0, code(i)]);
        if i == slot {
            assert_eq!(
                loaded.travel[0],
                Travel {
                    instance: id(name),
                    entity,
                    return_instance: id(INSTANCES[2]),
                    return_block: AT.0,
                    epoch: code(i) as u64
                }
            );
        }
    }
}
