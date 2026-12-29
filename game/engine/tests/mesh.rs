use craftverse_engine::{
    coords::{Block, Local, Section},
    mesh::{Face, Quad, section_quads},
    registry::{Registry, StableId},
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

fn put(section: &mut SectionData, xyz: [u8; 3], value: Cell) {
    section.set(Local::new(xyz).unwrap(), value);
}

fn world_lookup(cells: &BTreeMap<Block, Cell>) -> impl Fn(Block) -> Cell + '_ {
    move |block| cells.get(&block).copied().flatten()
}

fn sorted(quads: &[Quad]) -> Vec<Quad> {
    let mut copy = quads.to_vec();
    copy.sort();
    copy
}

#[test]
fn isolated_cube_emits_six_faces() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [1, 2, 3], Some(stone));
    let cells = BTreeMap::from([(Block([1, 2, 3]), Some(stone))]);
    let quads = section_quads(Section([0, 0, 0]), &data, world_lookup(&cells));
    assert_eq!(quads.len(), 6);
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
    let stone = solid();
    let block = Block([i64::MIN, i64::MIN, i64::MIN]);
    let (origin, local) = block.split();
    let mut data = SectionData::default();
    data.set(local, Some(stone));
    // In-range neighbours are opaque; only overflow sides must still emit.
    let quads = section_quads(origin, &data, |_| Some(stone));
    assert_eq!(quads.len(), 3);
    assert!(quads.iter().any(|q| q.face == Face::NegX));
    assert!(quads.iter().any(|q| q.face == Face::NegY));
    assert!(quads.iter().any(|q| q.face == Face::NegZ));
    assert!(!quads.iter().any(|q| q.face == Face::PosX));
}
