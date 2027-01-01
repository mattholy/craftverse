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
        .map(|i| StableId::try_from(format!("test:block:block_{i}")).unwrap())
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
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.finish_generation(&generation).unwrap();
}

#[test]
fn dirty_chunks_survive_save_failure_and_unload_only_after_confirmation() {
    let mut world = World::default();
    let block = Block([-1, -17, 16]);
    let pos = ChunkPos(-1, 1);
    assert_eq!(world.phase(pos), Phase::Unloaded);
    assert!(world.get(block).is_err());
    let generation = world.request(pos).unwrap();
    assert_eq!(world.phase(pos), Phase::Requested);
    assert!(world.finish_generation(&generation).is_err());
    world.begin_generation(&generation).unwrap();
    assert_eq!(world.phase(pos), Phase::Generating);
    assert!(world.set(block, None).is_err());
    world.finish_generation(&generation).unwrap();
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

#[test]
fn cross_chunk_transaction_preserves_bases_and_rolls_back_on_error() {
    use craftverse_engine::{
        coords::Section,
        world::{Commit, Revision},
    };
    let mut world = World::default();
    let (p, q) = (ChunkPos(-1, 0), ChunkPos(0, 0));
    ready(&mut world, p);
    ready(&mut world, q);
    let a = Block([-1, 3, 5]);
    let b = Block([0, 3, 5]);
    let c = Block([1, 4, 5]);
    let cell = Some(materials(1)[0]);
    world.set(a, cell).unwrap();
    for bad in [Block([32, 1, 1]), Block([0, -1025, 1])] {
        assert!(world.edit([(a, None), (b, cell), (bad, cell)]).is_err());
        assert_eq!(world.get(a), Ok(cell));
        assert_eq!(world.get(b), Ok(None));
        assert_eq!((world.revision(p), world.revision(q)), (Some(1), Some(0)));
        assert_eq!(world.phase(q), Phase::Ready);
    }
    assert_eq!(
        world.edit([(a, None), (a, cell), (b, None)]).unwrap(),
        Commit::default()
    );
    let result = world.edit([(a, None), (b, cell), (c, cell)]).unwrap();
    assert_eq!(
        result.revisions[&p],
        Revision {
            base: 1,
            current: 2
        }
    );
    assert_eq!(
        result.revisions[&q],
        Revision {
            base: 0,
            current: 1
        }
    );
    assert_eq!(result.changes[&a].before, cell);
    assert_eq!(
        result.affected,
        [Section([-1, 0, 0]), Section([0, 0, 0])].into()
    );
    let result = world.edit([(b, None)]).unwrap();
    assert_eq!(result.affected.len(), 2);
    assert_eq!(result.revisions.len(), 1);
    assert_eq!(world.revision(p), Some(2));
    assert_eq!(world.revision(q), Some(2));
}

#[test]
fn corners_only_invalidate_face_neighbors_inside_the_world() {
    use craftverse_engine::coords::Section;
    let mut world = World::default();
    ready(&mut world, ChunkPos(0, 0));
    let cell = Some(materials(1)[0]);
    let commit = world.edit([(Block([0, -1024, 15]), cell)]).unwrap();
    assert_eq!(
        commit.affected,
        [
            Section([0, -64, 0]),
            Section([-1, -64, 0]),
            Section([0, -64, 1])
        ]
        .into()
    );
    let commit = world.edit([(Block([1, 15, 1]), cell)]).unwrap();
    assert_eq!(
        commit.affected,
        [Section([0, 0, 0]), Section([0, 1, 0])].into()
    );
}

#[test]
fn sparse_import_scales_with_resident_sections_and_restores_revisions() {
    use craftverse_engine::WorldBounds;
    let pos = ChunkPos(0, 0);
    let cell = Some(materials(1)[0]);
    let mut data = SectionData::default();
    data.set(local(0), cell);
    let mut results = Vec::new();
    for bounds in [
        WorldBounds::default(),
        WorldBounds::new(-10_000_000, 10_000_000).unwrap(),
    ] {
        let mut world = World::new(bounds);
        let generation = world.request(pos).unwrap();
        world.begin_generation(&generation).unwrap();
        world
            .load_sections(
                &generation,
                17,
                [
                    (150, data.clone()),
                    (-60, data.clone()),
                    (0, SectionData::default()),
                    (-2, data.clone()),
                ],
            )
            .unwrap();
        for (label, y) in [("high", 150), ("valley", -2), ("deep", -60)] {
            let stats = world.residency(y..=y);
            println!("{label} {stats:?}");
            assert_eq!(stats.sections, 1);
            assert_eq!(stats.occupied, 1);
            assert_eq!(world.get(Block([0, y * 16, 0])), Ok(cell));
        }
        assert_eq!(world.get(Block([0, 0, 0])), Ok(None));
        let stats = world.residency(i64::MIN..=i64::MAX);
        assert_eq!(stats.sections, 3);
        assert_eq!(stats.payload_bytes, 3 * data.payload_bytes());
        results.push(stats);
        let result = world.edit([(Block([0, -32, 0]), None)]).unwrap();
        assert_eq!(result.revisions[&pos].base, 17);
        assert_eq!(world.residency(-60..=150).sections, 2);
        let save = world.begin_save(pos).unwrap();
        let snapshot: Vec<_> = save
            .chunk()
            .sections()
            .map(|(y, s)| (y, s.clone()))
            .collect();
        let revision = save.chunk().revision();
        save.confirm();
        world.unload(pos).unwrap();
        assert_eq!(world.residency(-60..=150).sections, 0);
        let generation = world.request(pos).unwrap();
        world.begin_generation(&generation).unwrap();
        world
            .load_sections(&generation, revision, snapshot)
            .unwrap();
        assert_eq!(world.revision(pos), Some(18));
        assert_eq!(world.get(Block([0, -960, 0])), Ok(cell));
    }
    assert_eq!(results[0], results[1]);
}

#[test]
fn malformed_sections_do_not_publish_partial_chunks() {
    let mut world = World::default();
    let pos = ChunkPos(0, 0);
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    let mut data = SectionData::default();
    data.set(local(0), Some(materials(1)[0]));
    for y in [0, -65, 192, i64::MAX] {
        assert!(
            world
                .load_sections(&generation, 12, [(0, data.clone()), (y, data.clone())])
                .is_err()
        );
        assert_eq!(world.phase(pos), Phase::Generating);
        assert_eq!(world.residency(-64..=191).sections, 0);
    }
    world
        .load_sections(&generation, u64::MAX, [(0, data)])
        .unwrap();
    assert_eq!(
        world.set(Block([0, 0, 0]), None),
        Err(WorldError::RevisionExhausted(pos))
    );
    assert_eq!(world.phase(pos), Phase::Ready);
}

#[test]
fn incremental_heights_and_direct_sky_match_full_column_after_each_edit() {
    use craftverse_engine::world::Heights;
    let mut world = World::default();
    let pos = ChunkPos(-1, -1);
    ready(&mut world, pos);
    let stone = materials(1)[0];
    let glass = Voxel {
        opaque: false,
        ..stone
    };
    let block = |y| Block([-1, y, -1]);
    let compare = |w: &World| {
        let mut full = Heights::default();
        for y in (-1024..3072).rev() {
            let cell = w.get(block(y)).unwrap();
            if cell.is_some() && full.surface.is_none() {
                full.surface = Some(y);
            }
            if cell.is_some_and(|v| v.opaque) && full.occluder.is_none() {
                full.occluder = Some(y);
            }
            assert_eq!(w.sees_sky(block(y)), Ok(full.occluder.is_none()), "Y={y}");
        }
        assert_eq!(w.heights(-1, -1), Ok(full));
        assert_eq!(w.heights(-2, -1), Ok(Heights::default()));
    };
    compare(&world);
    for (y, value) in [
        (-1024, Some(stone)),
        (-1, Some(stone)),
        (0, Some(stone)),
        (15, Some(stone)),
        (16, Some(stone)),
        (3071, Some(glass)),
        (2400, Some(stone)),
        (2400, Some(glass)),
        (16, None),
        (15, None),
        (0, None),
        (-1, None),
        (-1024, None),
        (3071, None),
        (2400, None),
    ] {
        world.set(block(y), value).unwrap();
        compare(&world);
    }
    world
        .edit((-960..=2400).map(|y| (block(y), Some(stone))))
        .unwrap();
    compare(&world);
    world.edit((-900..=2400).map(|y| (block(y), None))).unwrap();
    compare(&world);
    assert!(
        world
            .edit([(block(99), Some(stone)), (block(3072), Some(stone))])
            .is_err()
    );
    compare(&world);
    let pending = world.begin_save(pos).unwrap();
    let sections: Vec<_> = pending
        .chunk()
        .sections()
        .map(|(y, s)| (y, s.clone()))
        .collect();
    let rev = pending.chunk().revision();
    pending.confirm();
    world.unload(pos).unwrap();
    assert!(world.heights(-1, -1).is_err());
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.load_sections(&generation, rev, sections).unwrap();
    compare(&world);
}

#[test]
fn sky_queries_skip_empty_height_ranges() {
    let mut world = World::new(craftverse_engine::WorldBounds::new(i64::MIN, i64::MAX).unwrap());
    ready(&mut world, ChunkPos(0, 0));
    let cell = Some(materials(1)[0]);
    world
        .edit([
            (Block([0, i64::MIN, 0]), cell),
            (Block([0, i64::MAX - 1, 0]), cell),
        ])
        .unwrap();
    for _ in 0..100 {
        assert!(!world.sees_sky(Block([0, 0, 0])).unwrap());
        assert!(world.sees_sky(Block([1, 0, 0])).unwrap());
    }
    world.set(Block([0, i64::MAX - 1, 0]), None).unwrap();
    assert_eq!(world.heights(0, 0).unwrap().occluder, Some(i64::MIN));
    assert!(world.sees_sky(Block([0, i64::MIN + 1, 0])).unwrap());
}

#[test]
fn cancelled_generation_cannot_touch_a_reused_position_or_another_world() {
    let mut world = World::default();
    let pos = ChunkPos(-1, 0);
    let queued = world.request(pos).unwrap();
    world.cancel_generation(&queued).unwrap();
    assert_eq!(world.phase(pos), Phase::Unloaded);
    let running = world.request(pos).unwrap();
    assert_eq!(
        world.begin_generation(&queued),
        Err(WorldError::StaleGeneration(pos))
    );
    world.begin_generation(&running).unwrap();
    world.cancel_generation(&running).unwrap();
    let current = world.request(pos).unwrap();
    world.begin_generation(&current).unwrap();
    let foreign = World::default().request(pos).unwrap();
    for old in [&running, &queued, &foreign] {
        assert!(world.cancel_generation(old).is_err());
        assert!(world.load_sections(old, 7, []).is_err());
        assert_eq!(world.phase(pos), Phase::Generating);
    }
    world.finish_generation(&current).unwrap();
    assert!(world.cancel_generation(&current).is_err());
    world.set(Block([-1, 0, 0]), Some(materials(1)[0])).unwrap();
    assert!(world.cancel_generation(&current).is_err());
    assert_eq!(world.phase(pos), Phase::Dirty);
}

#[test]
fn mixed_ore_sections_retain_height_masks_after_excavation() {
    use craftverse_engine::world::Heights;
    let ids = materials(3);
    let glass = Voxel {
        opaque: false,
        ..ids[2]
    };
    let mut rock = SectionData::filled(ids[0]);
    let mut cover = SectionData::filled(glass);
    let mut shelf = SectionData::default();
    let at = |y| Local::new([3, y, 12]).unwrap();
    rock.set(at(15), Some(ids[1]));
    cover.set(
        at(4),
        Some(Voxel {
            opaque: false,
            ..ids[0]
        }),
    );
    shelf.set(at(9), Some(glass));
    shelf.set(at(6), Some(ids[1]));
    let mut w = World::default();
    let gen_id = w.request(ChunkPos(-1, 0)).unwrap();
    w.begin_generation(&gen_id).unwrap();
    w.load_sections(&gen_id, 0, [(1, shelf), (-1, rock), (0, cover)])
        .unwrap();
    let block = |y| Block([-13, y, 12]);
    let check = |w: &World, surface, occluder| {
        assert_eq!(
            w.heights(-13, 12).unwrap(),
            Heights {
                surface: Some(surface),
                occluder: Some(occluder)
            }
        );
        assert_eq!(
            w.heights(-12, 12).unwrap(),
            Heights {
                surface: Some(15),
                occluder: Some(-1)
            }
        );
    };
    check(&w, 25, 22);
    w.set(block(22), None).unwrap();
    check(&w, 25, -1);
    assert_eq!(w.get(block(-1)), Ok(Some(ids[1])));
    w.set(block(-1), None).unwrap();
    check(&w, 25, -2);
    w.set(block(25), None).unwrap();
    check(&w, 15, -2);
}
