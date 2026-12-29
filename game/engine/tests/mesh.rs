use craftverse_engine::{
    coords::{Block, Local, Section},
    mesh::{Face, MeshCache, Quad, Surface, merge_quads, section_mesh, section_quads},
    registry::{BlockState, Brightness, Facing, Registry, RuntimeId, StableId},
    world::{Cell, SectionData, Voxel},
};
use std::collections::BTreeMap;

fn solid() -> Voxel {
    let registry = Registry::default();
    let name = StableId::try_from(String::from("test:stone")).unwrap();
    let (_, ids) = registry.palette(&[name]).unwrap();
    Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    }
}

fn materials(count: usize) -> Vec<RuntimeId> {
    let names: Vec<_> = (0..count)
        .map(|i| StableId::try_from(format!("test:block_{i}")).unwrap())
        .collect();
    let registry = Registry::default();
    let (_, ids) = registry.palette(&names).unwrap();
    ids
}

fn voxel_with(id: RuntimeId, brightness: u8) -> Voxel {
    Voxel {
        id,
        state: Some(BlockState {
            facing: Facing::North,
            brightness: Brightness::try_from(brightness).unwrap(),
        }),
        opaque: true,
    }
}

fn put(section: &mut SectionData, xyz: [u8; 3], value: Cell) {
    section.set(Local::new(xyz).unwrap(), value);
}

fn fill_box(data: &mut SectionData, min: [u8; 3], max: [u8; 3], cell: impl Fn([u8; 3]) -> Voxel) {
    for y in min[1]..=max[1] {
        for z in min[2]..=max[2] {
            for x in min[0]..=max[0] {
                data.set(Local::new([x, y, z]).unwrap(), Some(cell([x, y, z])));
            }
        }
    }
}

fn world_lookup(cells: &BTreeMap<Block, Cell>) -> impl Fn(Block) -> Cell + '_ {
    move |block| cells.get(&block).copied().flatten()
}

fn sorted(quads: &[Quad]) -> Vec<Quad> {
    let mut copy = quads.to_vec();
    copy.sort();
    copy
}

fn area(quads: &[Quad]) -> u64 {
    quads
        .iter()
        .map(|q| u64::from(q.span[0]) * u64::from(q.span[1]))
        .sum()
}

#[test]
fn isolated_cube_emits_six_faces() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [1, 2, 3], Some(stone));
    let cells = BTreeMap::from([(Block([1, 2, 3]), Some(stone))]);
    let quads = section_quads(Section([0, 0, 0]), &data, world_lookup(&cells));
    assert_eq!(quads.len(), 6);
    assert_eq!(area(&quads), 6);
    for face in Face::ALL {
        assert_eq!(
            quads.iter().filter(|q| q.face == face).count(),
            1,
            "missing {face:?}"
        );
        assert_eq!(
            quads.iter().find(|q| q.face == face).unwrap().block,
            Block([1, 2, 3])
        );
    }
}

#[test]
fn adjacent_solids_share_ten_faces() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [4, 5, 6], Some(stone));
    put(&mut data, [5, 5, 6], Some(stone));
    let cells = BTreeMap::from([
        (Block([4, 5, 6]), Some(stone)),
        (Block([5, 5, 6]), Some(stone)),
    ]);
    let quads = section_quads(Section([0, 0, 0]), &data, world_lookup(&cells));
    assert_eq!(quads.len(), 10);
    assert_eq!(area(&quads), 10);
    assert!(
        !quads
            .iter()
            .any(|q| q.block == Block([4, 5, 6]) && q.face == Face::PosX)
    );
    assert!(
        !quads
            .iter()
            .any(|q| q.block == Block([5, 5, 6]) && q.face == Face::NegX)
    );
}

#[test]
fn shared_face_across_section_border_is_culled() {
    let stone = solid();
    let mut west = SectionData::default();
    let mut east = SectionData::default();
    put(&mut west, [15, 0, 0], Some(stone));
    put(&mut east, [0, 0, 0], Some(stone));
    // World blocks of the two border cells: section -1 local 15, section 0 local 0.
    let cells = BTreeMap::from([
        (Block([-1, 0, 0]), Some(stone)),
        (Block([0, 0, 0]), Some(stone)),
    ]);
    let lookup = world_lookup(&cells);
    let left = section_quads(Section([-1, 0, 0]), &west, &lookup);
    let right = section_quads(Section([0, 0, 0]), &east, &lookup);
    assert_eq!(left.len(), 5);
    assert_eq!(right.len(), 5);
    assert!(!left.iter().any(|q| q.face == Face::PosX));
    assert!(!right.iter().any(|q| q.face == Face::NegX));

    let mut union = left.clone();
    union.extend(right);
    assert_eq!(union.len(), 10);
    assert_eq!(sorted(&union), union);
}

#[test]
fn border_without_neighbour_keeps_temporary_face() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [15, 0, 0], Some(stone));
    let alone = section_quads(Section([0, 0, 0]), &data, |_| None);
    assert_eq!(alone.len(), 6);
    assert!(alone.iter().any(|q| q.face == Face::PosX));

    let mut east = SectionData::default();
    put(&mut east, [0, 0, 0], Some(stone));
    let cells = BTreeMap::from([
        (Block([15, 0, 0]), Some(stone)),
        (Block([16, 0, 0]), Some(stone)),
    ]);
    let joined = section_quads(Section([0, 0, 0]), &data, world_lookup(&cells));
    assert_eq!(joined.len(), 5);
    assert!(!joined.iter().any(|q| q.face == Face::PosX));
    let neighbour = section_quads(Section([1, 0, 0]), &east, world_lookup(&cells));
    assert_eq!(neighbour.len(), 5);
}

#[test]
fn overflow_neighbor_does_not_occlude() {
    assert_eq!(Face::NegX.neighbor(Block([i64::MIN, 0, 0])), None);
    assert_eq!(Face::NegY.neighbor(Block([0, i64::MIN, 0])), None);
    assert_eq!(Face::NegZ.neighbor(Block([0, 0, i64::MIN])), None);
    assert_eq!(Face::PosX.neighbor(Block([i64::MAX, 0, 0])), None);

    let stone = solid();
    let block = Block([i64::MIN, i64::MIN, i64::MIN]);
    let (origin, local) = block.split();
    let mut data = SectionData::default();
    data.set(local, Some(stone));
    // Overflow sides have no neighbour block, so they stay visible even if
    // every in-range lookup claims an opaque voxel.
    let quads = section_quads(origin, &data, |_| Some(stone));
    assert!(quads.iter().any(|q| q.face == Face::NegX));
    assert!(quads.iter().any(|q| q.face == Face::NegY));
    assert!(quads.iter().any(|q| q.face == Face::NegZ));
}

#[test]
fn homogeneous_box_merges_to_six_quads() {
    let stone = solid();
    let mut data = SectionData::default();
    fill_box(&mut data, [1, 1, 1], [4, 3, 2], |_| stone);
    let merged = section_mesh(Section([0, 0, 0]), &data, |_| None);
    assert_eq!(merged.len(), 6);
    assert_eq!(area(&merged), 52);
    for quad in &merged {
        assert!(quad.span[0] >= 1 && quad.span[1] >= 1);
        assert_eq!(quad.surface, Surface::of(stone));
    }
    let mut spans = merged.iter().map(|q| (q.face, q.span)).collect::<Vec<_>>();
    spans.sort();
    assert_eq!(
        spans,
        vec![
            (Face::PosX, [3, 2]),
            (Face::NegX, [3, 2]),
            (Face::PosY, [4, 2]),
            (Face::NegY, [4, 2]),
            (Face::PosZ, [4, 3]),
            (Face::NegZ, [4, 3]),
        ]
    );
}

#[test]
fn brightness_break_blocks_merge() {
    let ids = materials(1);
    let bright = voxel_with(ids[0], 15);
    let dim = voxel_with(ids[0], 7);
    let mut data = SectionData::default();
    fill_box(&mut data, [0, 0, 0], [1, 0, 0], |[x, _, _]| {
        if x == 0 { bright } else { dim }
    });
    let merged = section_mesh(Section([0, 0, 0]), &data, |_| None);
    assert_eq!(area(&merged), 10);
    assert_eq!(
        merged.len(),
        10,
        "unit faces must not cross a brightness break"
    );
    assert!(merged.iter().all(|q| q.span == [1, 1]));
}

#[test]
fn material_break_blocks_merge() {
    let ids = materials(2);
    let left = voxel_with(ids[0], 15);
    let right = voxel_with(ids[1], 15);
    let mut data = SectionData::default();
    fill_box(&mut data, [0, 0, 0], [1, 0, 0], |[x, _, _]| {
        if x == 0 { left } else { right }
    });
    let merged = section_mesh(Section([0, 0, 0]), &data, |_| None);
    assert_eq!(area(&merged), 10);
    assert_eq!(
        merged.len(),
        10,
        "unit faces must not cross a material break"
    );
}

#[test]
fn merge_preserves_unit_area_and_is_deterministic() {
    let stone = solid();
    let mut data = SectionData::default();
    fill_box(&mut data, [0, 0, 0], [2, 2, 2], |_| stone);
    data.set(Local::new([1, 1, 3]).unwrap(), Some(stone));
    let unit = section_quads(Section([0, 0, 0]), &data, |_| None);
    let unit_len = unit.len();
    let merged = merge_quads(unit.clone());
    assert_eq!(area(&merged), area(&unit));
    let again = merge_quads(unit);
    assert_eq!(merged, again);
    assert!(merged.len() < unit_len);
}

#[test]
fn editing_one_cell_rebuilds_only_that_section() {
    let stone = solid();
    let mut west = SectionData::default();
    let mut east = SectionData::default();
    put(&mut west, [0, 0, 0], Some(stone));
    put(&mut east, [0, 0, 0], Some(stone));
    let cells = BTreeMap::from([
        (Block([0, 0, 0]), Some(stone)),
        (Block([16, 0, 0]), Some(stone)),
    ]);
    let lookup = world_lookup(&cells);
    let mut cache = MeshCache::new();
    let neighbors = [false; 6];
    assert!(cache.ensure(Section([0, 0, 0]), 1, &west, neighbors, &lookup));
    assert!(cache.ensure(Section([1, 0, 0]), 1, &east, neighbors, &lookup));

    // Interior edit of the west section only.
    put(&mut west, [1, 1, 1], Some(stone));
    assert!(cache.ensure(Section([0, 0, 0]), 2, &west, neighbors, &lookup));
    assert!(!cache.ensure(Section([1, 0, 0]), 1, &east, neighbors, &lookup));
    assert_eq!(cache.get(Section([0, 0, 0])).unwrap().revision, 2);
    assert_eq!(cache.get(Section([1, 0, 0])).unwrap().revision, 1);
}

#[test]
fn neighbour_arrival_removes_temporary_border_faces() {
    let stone = solid();
    let mut west = SectionData::default();
    put(&mut west, [15, 0, 0], Some(stone));
    let mut cache = MeshCache::new();
    let mut flags = [false; 6];
    assert!(cache.ensure(Section([0, 0, 0]), 1, &west, flags, |_| None));
    let before = cache.quads(Section([0, 0, 0])).unwrap();
    assert!(before.iter().any(|q| q.face == Face::PosX));
    assert_eq!(area(before), 6);

    // East neighbour loads with a solid that occludes the border face.
    flags[0] = true; // Face::ALL[0] == PosX
    let cells = BTreeMap::from([(Block([16, 0, 0]), Some(stone))]);
    assert!(cache.ensure(Section([0, 0, 0]), 1, &west, flags, world_lookup(&cells)));
    let after = cache.quads(Section([0, 0, 0])).unwrap();
    assert!(!after.iter().any(|q| q.face == Face::PosX));
    assert_eq!(area(after), 5);
}

#[test]
fn unchanged_fingerprint_skips_rebuild() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [2, 2, 2], Some(stone));
    let mut cache = MeshCache::new();
    let flags = [true, false, true, false, true, false];
    assert!(cache.ensure(Section([0, 0, 0]), 7, &data, flags, |_| None));
    assert!(!cache.ensure(Section([0, 0, 0]), 7, &data, flags, |_| None));
    assert!(cache.ensure(Section([0, 0, 0]), 8, &data, flags, |_| None));
    assert!(!cache.ensure(Section([0, 0, 0]), 8, &data, flags, |_| None));
    let mut flipped = flags;
    flipped[1] = true;
    assert!(cache.ensure(Section([0, 0, 0]), 8, &data, flipped, |_| None));
    assert_eq!(cache.len(), 1);
}

#[test]
fn border_edit_marks_both_sides_for_rebuild() {
    let stone = solid();
    let mut west = SectionData::default();
    let mut east = SectionData::default();
    put(&mut west, [15, 0, 0], Some(stone));
    put(&mut east, [0, 0, 0], Some(stone));
    let mut cache = MeshCache::new();
    let flags = [false; 6];
    assert!(cache.ensure(Section([-1, 0, 0]), 1, &west, flags, |_| None));
    assert!(cache.ensure(Section([0, 0, 0]), 1, &east, flags, |_| None));

    // Shared border edit: both affected sections carry a new revision.
    put(&mut west, [15, 0, 1], Some(stone));
    put(&mut east, [0, 0, 1], Some(stone));
    assert!(cache.ensure(Section([-1, 0, 0]), 2, &west, flags, |_| None));
    assert!(cache.ensure(Section([0, 0, 0]), 2, &east, flags, |_| None));
}
