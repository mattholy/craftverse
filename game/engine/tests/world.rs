use craftverse_engine::{
    coords::Local,
    registry::{BlockState, Facing, Registry, StableId},
    world::{SectionData, VOLUME, Voxel},
};

fn local(index: usize) -> Local {
    Local::new([
        (index % 16) as u8,
        (index / 256) as u8,
        ((index / 16) % 16) as u8,
    ])
    .unwrap()
}

fn materials(count: usize) -> Vec<Voxel> {
    let names: Vec<_> = (0..count)
        .map(|i| StableId::try_from(format!("test:block_{i}")).unwrap())
        .collect();
    let registry = Registry::default();
    let (_, ids) = registry.palette(&names).unwrap();
    ids.into_iter()
        .map(|id| Voxel {
            id,
            state: None,
            opaque: true,
        })
        .collect()
}

#[test]
fn lazy_section_matches_dense_storage() {
    let mut section = SectionData::default();
    let mut dense = vec![None; VOLUME];
    let mut variants = materials(5);
    variants.push(Voxel {
        state: Some(BlockState {
            facing: Facing::South,
            brightness: 15.try_into().unwrap(),
        }),
        ..variants[0]
    });
    assert_eq!(section.set(local(0), None), None);
    assert_eq!(section.payload_bytes(), 0);
    for round in 0..4 {
        for n in 0..VOLUME {
            let i = (n * 313 + round * 17) % VOLUME;
            let value = (round != 3 && (n + round) % 7 != 0).then(|| variants[n % variants.len()]);
            assert_eq!(section.set(local(i), value), dense[i]);
            dense[i] = value;
        }
        for (i, &value) in dense.iter().enumerate() {
            assert_eq!(section.get(local(i)), value);
        }
        assert_eq!(section.occupied(), dense.iter().flatten().count());
    }
    assert_eq!(section.payload_bytes(), 0);
}

#[test]
fn packed_indices_span_words_and_shrink_back_to_uniform() {
    use craftverse_engine::world::Cell;
    let mut section = SectionData::default();
    let variants = materials(VOLUME);
    let dense = VOLUME * size_of::<Cell>();
    for i in 0..VOLUME {
        section.set(local(i), Some(variants[0]));
    }
    let uniform = section.payload_bytes();
    assert_eq!(section.bits_per_cell(), 0);
    for (i, &variant) in variants.iter().enumerate().skip(1) {
        section.set(local(i), Some(variant));
        if i.is_power_of_two() {
            assert_eq!(section.bits_per_cell(), i.ilog2() as usize + 1);
            if i == 1 {
                println!(
                    "dense={dense} uniform={uniform} two={} bytes",
                    section.payload_bytes()
                );
                assert!(section.payload_bytes() < dense);
            }
        }
    }
    for i in (1..VOLUME).rev() {
        assert_eq!(section.set(local(i), Some(variants[0])), Some(variants[i]));
        assert_eq!(
            section.bits_per_cell(),
            i.next_power_of_two().ilog2() as usize
        );
    }
    assert_eq!(section.payload_bytes(), uniform);
    for i in 0..VOLUME {
        assert_eq!(section.set(local(i), None), Some(variants[0]));
    }
    assert_eq!(section.payload_bytes(), 0);
}

use craftverse_engine::{
    coords::Block,
    world::{ChunkPos, Phase, World, WorldError},
};

fn ready(world: &mut World, pos: ChunkPos) {
    world.request(pos).unwrap();
    world.begin_generation(pos).unwrap();
    world.finish_generation(pos).unwrap();
}

#[test]
fn dirty_chunks_survive_save_failure_and_unload_only_after_confirmation() {
    let mut world = World::default();
    let block = Block([-1, -17, 16]);
    let pos = ChunkPos(-1, 1);
    assert_eq!(world.phase(pos), Phase::Unloaded);
    assert!(world.get(block).is_err());
    world.request(pos).unwrap();
    assert_eq!(world.phase(pos), Phase::Requested);
    assert!(world.finish_generation(pos).is_err());
    world.begin_generation(pos).unwrap();
    assert_eq!(world.phase(pos), Phase::Generating);
    assert!(world.set(block, None).is_err());
    world.finish_generation(pos).unwrap();
    world.set(block, None).unwrap();
    assert_eq!(world.phase(pos), Phase::Ready);
    let cell = Some(materials(1)[0]);
    world.set(block, cell).unwrap();
    assert_eq!(
        world.unload(pos),
        Err(WorldError::WrongPhase(pos, Phase::Dirty))
    );
    let pending = world.begin_save(pos).unwrap();
    assert_eq!(pending.chunk().phase(), Phase::Saving);
    assert_eq!(pending.chunk().sections().next().unwrap().0, -2);
    drop(pending); // storage failed before confirmation
    assert_eq!(world.get(block), Ok(cell));
    assert!(world.unload(pos).is_err());
    world.begin_save(pos).unwrap().confirm();
    world.unload(pos).unwrap();
    assert_eq!(world.phase(pos), Phase::Unloaded);
    ready(&mut world, pos);
    assert_eq!(world.get(block), Ok(None));
    assert!(world.set(Block([-1, 3072, 16]), cell).is_err());
}
