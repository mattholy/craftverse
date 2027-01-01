use craftverse_engine::{
    coords::{Block, Local, Section},
    mesh::{
        Face, FarCache, Frustum, Level, MeshCache, Pose, Quad, Surface, TileKey, ViewPlanner, cull,
        merge_quads, screen_px, section_aabb, section_mesh, section_quads, select_level,
        select_stable,
    },
    registry::{BlockState, Brightness, Facing, Registry, RuntimeId, StableId},
    world::{Cell, SectionData, Voxel},
};
use std::collections::BTreeMap;

fn solid() -> Voxel {
    let registry = Registry::default();
    let name = StableId::try_from(String::from("test:block:stone")).unwrap();
    let (_, ids) = registry.palette(&[name]).unwrap();
    Voxel {
        id: ids[0],
        state: None,
        opaque: true,
    }
}

fn materials(count: usize) -> Vec<RuntimeId> {
    let names: Vec<_> = (0..count)
        .map(|i| StableId::try_from(format!("test:block:block_{i}")).unwrap())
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

fn pose_at(origin: [f32; 3], yaw: f32) -> Pose {
    Pose {
        origin,
        yaw,
        pitch: 0.0,
        fov_y: std::f32::consts::FRAC_PI_2,
        aspect: 1.0,
        near: 0.1,
        far: 256.0,
    }
}

fn candidates(keys: impl IntoIterator<Item = (i64, i64, i64)>) -> Vec<(Section, usize)> {
    keys.into_iter()
        .map(|(x, y, z)| (Section([x, y, z]), 64))
        .collect()
}

#[test]
fn frustum_culls_behind_and_keeps_ahead() {
    let pose = pose_at([0.0, 8.0, 8.0], 0.0); // look +X
    let items = candidates([(0, 0, 0), (1, 0, 0), (2, 0, 0), (-1, 0, 0)]);
    let visible = cull(pose, items.iter().copied());
    let keys: Vec<_> = visible.iter().map(|(s, _)| s.0).collect();
    assert!(keys.contains(&[1, 0, 0]) || keys.contains(&[2, 0, 0]));
    // The section entirely behind the camera must be rejected.
    let frustum = Frustum::from_pose(pose);
    let (min, max) = section_aabb(Section([-2, 0, 0]));
    assert!(!frustum.intersects_aabb(min, max));
    let (min, max) = section_aabb(Section([2, 0, 0]));
    assert!(frustum.intersects_aabb(min, max));
}

#[test]
fn upload_budget_is_never_exceeded() {
    let items = candidates((0..8).map(|i| (i, 0, 0)));
    let mut planner = ViewPlanner::new(128); // two sections per frame
    let pose = pose_at([0.0, 8.0, 8.0], 0.0);
    let visible = cull(pose, items.iter().copied());
    let mut plans = Vec::new();
    for _ in 0..8 {
        let plan = planner.frame(&visible);
        assert!(plan.upload_bytes <= 128);
        plans.push(plan);
    }
    let total_upload: usize = plans.iter().map(|p| p.upload_bytes).sum();
    assert_eq!(total_upload, visible.len() * 64);
    assert!(plans.iter().all(|p| p.missing == 0 || p.upload_bytes > 0));
}

#[test]
fn fixed_path_metrics_repeat_exactly() {
    let items = candidates((0..4).flat_map(|x| (0..4).map(move |z| (x, 0, z))));
    let run = || {
        let mut planner = ViewPlanner::new(192);
        let mut log = Vec::new();
        for step in 0..12 {
            let yaw = (step as f32) * 0.4;
            let visible = cull(pose_at([8.0, 8.0, 8.0], yaw), items.iter().copied());
            let plan = planner.frame(&visible);
            log.push((
                plan.visible,
                plan.draw.len(),
                plan.upload.len(),
                plan.upload_bytes,
                plan.missing,
            ));
        }
        log
    };
    let first = run();
    let second = run();
    assert_eq!(first, second);
    assert!(first.iter().all(|(_, _, _, bytes, _)| *bytes <= 192));
    // Path visits more than one orientation, so uploads are spread across frames.
    assert!(first.iter().any(|(_, _, up, _, _)| *up > 0));
}

#[test]
fn turning_around_refills_without_long_holes() {
    // Eight sections east, then a 180° turn to eight sections west.
    let east = candidates((1..=8).map(|x| (x, 0, 0)));
    let west = candidates((-8..0).map(|x| (x, 0, 0)));
    let mut planner = ViewPlanner::new(64); // one section per frame
    let look_east = pose_at([0.0, 8.0, 8.0], 0.0);
    let look_west = pose_at([0.0, 8.0, 8.0], std::f32::consts::PI);
    let mut hole_frames: Vec<usize> = Vec::new();

    for _ in 0..8 {
        let visible = cull(look_east, east.iter().copied());
        let plan = planner.frame(&visible);
        hole_frames.push(plan.missing);
    }
    // One upload per frame: holes shrink 7..=0 and the last frame is complete.
    assert_eq!(*hole_frames.last().unwrap(), 0);
    assert_eq!(hole_frames.first(), Some(&7));

    hole_frames.clear();
    for frame in 0..8 {
        let visible = cull(look_west, west.iter().copied());
        let plan = planner.frame(&visible);
        hole_frames.push(plan.missing);
        // After the first upload frame the hole count must shrink every frame.
        if frame > 0 {
            assert!(hole_frames[frame] < hole_frames[frame - 1] || hole_frames[frame] == 0);
        }
    }
    assert_eq!(*hole_frames.last().unwrap(), 0);
    // No section stayed missing longer than the 8-frame refill window.
    assert!(hole_frames.iter().all(|m| *m < 8));
}

#[test]
fn section_aabb_matches_block_extent() {
    let (min, max) = section_aabb(Section([-1, 2, 3]));
    assert_eq!(min, [-16.0, 32.0, 48.0]);
    assert_eq!(max, [0.0, 48.0, 64.0]);
}

const VIEW_H: f32 = 720.0;
const FOV_Y: f32 = std::f32::consts::FRAC_PI_2;
const MAX_ERR: f32 = 16.0;
const MIN_FEATURE_PX: f32 = 4.0;

#[test]
fn lod_refines_near_and_coarsens_far() {
    let near = select_level(20.0, 16.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let mid = select_level(2000.0, 16.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let far = select_level(8000.0, 16.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    assert_eq!(near, Level::Voxel);
    assert!(mid > near, "mid={mid:?} should be coarser than near");
    assert!(far >= mid, "far={far:?} should not be finer than mid");
}

#[test]
fn large_buildings_stay_finer_than_ground() {
    // Ground can coarsen; a 32-block building must keep a finer level.
    let distance = 2000.0;
    let ground = select_level(distance, 256.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let building = select_level(distance, 32.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let canopy = select_level(distance, 12.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    assert!(building < ground, "building={building:?} ground={ground:?}");
    assert!(canopy <= building);
}

#[test]
fn floating_bridge_stays_visible_at_its_level() {
    // A bridge span is only a few blocks thick — treat it as a 4-block feature.
    let level = select_level(300.0, 4.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    assert!(
        level <= Level::Tile,
        "bridge span must not vanish into Overview/Horizon, got {level:?}"
    );
    let px = screen_px(4.0, 300.0, VIEW_H, FOV_Y);
    assert!(px >= MIN_FEATURE_PX);
}

#[test]
fn cave_mouth_keeps_a_fine_enough_level() {
    // Cave openings are silhouette-critical holes a few blocks across.
    let level = select_level(250.0, 6.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    assert!(
        level <= Level::Tile,
        "cave mouth must remain representable, got {level:?}"
    );
    // A coarser level would drop the hole.
    let coarse = screen_px(Level::Overview.step(), 250.0, VIEW_H, FOV_Y);
    assert!(
        coarse > MAX_ERR,
        "Overview step is too coarse at this range"
    );
}

#[test]
fn terrain_cohort_from_4km_still_splits_by_feature() {
    // The 4 km ridge lab range: ground, canopy and a large keep.
    let distance = 3500.0;
    let ridge = select_level(distance, 512.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let keep = select_level(distance, 48.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    assert!(ridge >= Level::Overview);
    assert!(
        keep <= Level::Overview,
        "keep silhouette must survive at 4 km, got {keep:?}"
    );
}

#[test]
fn parent_children_swap_has_no_holes() {
    use std::collections::BTreeSet;
    for (level, finer, width) in [
        (Level::Horizon, Level::Overview, 2),
        (Level::Overview, Level::Tile, 2),
        (Level::Tile, Level::Voxel, 32),
    ] {
        for (x, z) in [(-1, -1), (0, 0), (3, -2), (-4, 7)] {
            let parent = TileKey { level, x, z };
            let expected: BTreeSet<_> = (0..width)
                .flat_map(|dz| {
                    (0..width).map(move |dx| TileKey {
                        level: finer,
                        x: x * width + dx,
                        z: z * width + dz,
                    })
                })
                .collect();
            let children = parent.children().unwrap();
            assert_eq!(children.len(), expected.len());
            assert!(children.clone().all(|child| child.parent() == parent));
            assert_eq!(children.collect::<BTreeSet<_>>(), expected);
            for missing in [expected.first().unwrap(), expected.last().unwrap()] {
                assert!(parent.replacement(|k| k != *missing).is_none());
            }
            let swap = parent.replacement(|k| expected.contains(&k)).unwrap();
            assert_eq!(swap.collect::<BTreeSet<_>>(), expected);
        }
    }
    let leaf = TileKey {
        level: Level::Voxel,
        x: i64::MIN,
        z: i64::MAX,
    };
    assert!(leaf.children().is_none());
    assert!(leaf.parent().children().unwrap().any(|k| k == leaf));
    assert!(
        TileKey {
            level: Level::Tile,
            ..leaf
        }
        .children()
        .is_none()
    );
}

#[test]
fn stationary_camera_does_not_thrash_at_boundary() {
    let level = select_level(360.0, 16.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX);
    let mut current = Some(level);
    let mut switches = 0;
    for frame in 0..30 {
        // Distance jitters ±0.5% around the threshold.
        let distance = 360.0 * (1.0 + 0.005 * ((frame % 5) as f32 - 2.0));
        let next = select_stable(
            current,
            distance,
            16.0,
            VIEW_H,
            FOV_Y,
            MAX_ERR,
            MIN_FEATURE_PX,
        );
        if next != current.unwrap() {
            switches += 1;
            current = Some(next);
        }
    }
    assert_eq!(switches, 0, "hysteresis must hold a stationary camera");
}

#[test]
fn camera_move_across_levels_still_settles() {
    let mut current = Some(select_level(
        50.0,
        16.0,
        VIEW_H,
        FOV_Y,
        MAX_ERR,
        MIN_FEATURE_PX,
    ));
    for distance in [50.0, 400.0, 1500.0, 4000.0, 8000.0] {
        for _ in 0..3 {
            current = Some(select_stable(
                current,
                distance,
                16.0,
                VIEW_H,
                FOV_Y,
                MAX_ERR,
                MIN_FEATURE_PX,
            ));
        }
    }
    let settled = current.unwrap();
    assert_eq!(
        settled,
        select_level(8000.0, 16.0, VIEW_H, FOV_Y, MAX_ERR, MIN_FEATURE_PX)
    );
}

#[test]
fn far_edits_refresh_the_silhouette() {
    let key = TileKey {
        level: Level::Overview,
        x: 0,
        z: 0,
    };
    let mut far = FarCache::new();
    let ground = vec![10i32, 10, 10, 10];
    assert!(far.publish(key, 1, ground.clone()));

    // Build a tower at column 2.
    let tower = FarCache::edit_height(far.get(key).unwrap().1, 2, 12);
    assert!(far.publish(key, 2, tower));
    let (_, samples) = far.get(key).unwrap();
    assert_eq!(samples[2], 22);

    // Dig a mountain down at column 0.
    let dug = FarCache::edit_height(samples, 0, -6);
    assert!(far.publish(key, 3, dug));
    assert_eq!(far.get(key).unwrap().1[0], 4);

    // Remove the tower.
    let removed = FarCache::edit_height(far.get(key).unwrap().1, 2, -12);
    assert!(far.publish(key, 4, removed));
    assert_eq!(far.get(key).unwrap().1[2], 10);
}

#[test]
fn stale_far_results_cannot_overwrite_new_silhouettes() {
    let key = TileKey {
        level: Level::Horizon,
        x: 0,
        z: 0,
    };
    let mut far = FarCache::new();
    assert!(far.publish(key, 5, vec![100, 100, 100]));
    // An in-flight generator finishes late with an older version.
    assert!(!far.publish(key, 4, vec![1, 1, 1]));
    assert_eq!(far.get(key).unwrap().0, 5);
    assert_eq!(far.get(key).unwrap().1, vec![100, 100, 100]);
    // Same version may replace (re-publish after a no-op rebuild).
    assert!(far.publish(key, 5, vec![100, 100, 99]));
    assert_eq!(far.get(key).unwrap().1[2], 99);
}

#[test]
fn edit_invalidates_overlapping_tiles_at_every_level() {
    let mut far = FarCache::new();
    let voxel = TileKey {
        level: Level::Voxel,
        x: 0,
        z: 0,
    };
    let tile = TileKey {
        level: Level::Tile,
        x: 0,
        z: 0,
    };
    let far_tile = TileKey {
        level: Level::Tile,
        x: 1,
        z: 0,
    };
    far.publish(voxel, 1, vec![0]);
    far.publish(tile, 1, vec![0]);
    far.publish(far_tile, 1, vec![0]);

    let dropped = far.note_edit(4, 4); // inside voxel and tile, not far_tile
    assert!(dropped.contains(&voxel));
    assert!(dropped.contains(&tile));
    assert!(!dropped.contains(&far_tile));
    assert!(far.get(voxel).is_none());
    assert!(far.get(far_tile).is_some());
}

#[test]
fn edits_fence_visible_and_in_flight_versions_at_negative_seams() {
    let mut far = FarCache::new();
    let tile = TileKey {
        level: Level::Tile,
        x: -1,
        z: 0,
    };
    let adjacent = TileKey { x: -2, ..tile };
    assert!(far.publish(tile, 5, vec![5]));
    let same = far.begin(tile, 5).unwrap();
    let neighbor = far.begin(adjacent, 0).unwrap();
    assert_eq!(far.note_edit(-512, 0), vec![tile]);
    assert!(!far.finish(same, vec![5]));
    assert!(!far.publish(tile, 4, vec![4]));
    assert!(!far.publish(tile, 5, vec![5]));
    assert!(far.get(tile).is_none());
    assert!(far.finish(neighbor, vec![0]));
    let newer = far.begin(tile, 6).unwrap();
    assert_eq!(far.note_edit(-1, 511), vec![tile]);
    assert!(far.publish(tile, 7, vec![7]));
    assert!(!far.finish(newer, vec![6]));
    assert_eq!(far.get(tile), Some((7, [7].as_slice())));
}

#[test]
fn initial_generation_and_reentry_require_the_current_far_job() {
    let mut far = FarCache::new();
    let key = TileKey {
        level: Level::Voxel,
        x: 0,
        z: 0,
    };
    let first = far.begin(key, 0).unwrap();
    assert_eq!(far.note_edit(0, 0), vec![key]);
    assert!(!far.finish(first, vec![0]));
    assert!(far.begin(key, 0).is_none());
    let old = far.begin(key, 1).unwrap();
    far.retain(|_| false);
    let replaced = far.begin(key, 1).unwrap();
    let fresh = far.begin(key, 1).unwrap();
    assert!(!far.finish(old, vec![1]));
    assert!(!far.finish(replaced, vec![2]));
    assert!(far.finish(fresh, vec![3]));
    assert!(far.publish(key, u64::MAX, vec![4]));
    far.note_edit(0, 0);
    assert!(!far.publish(key, u64::MAX, vec![5]));
}

#[test]
fn changing_a_loaded_neighbour_refreshes_the_border_and_residency() {
    let stone = solid();
    let mut data = SectionData::default();
    put(&mut data, [15, 4, 4], Some(stone));
    let home = Section([-1, 0, 0]);
    let flags = [true, false, false, false, false, false];
    let mut cache = MeshCache::new();
    let mut planner = ViewPlanner::new(64);
    let visible = [(home, 64)];
    assert!(cache.ensure(home, 1, &data, flags, |_| None));
    assert_eq!(area(cache.quads(home).unwrap()), 6);
    assert_eq!(planner.frame_cached(&visible, &cache).upload, vec![home]);
    let lookup = |b| (b == Block([0, 4, 4])).then_some(stone);
    assert!(cache.ensure(home, 1, &data, flags, lookup));
    assert_eq!(area(cache.quads(home).unwrap()), 5);
    assert!(!planner.is_resident(home));
    assert_eq!(planner.frame_cached(&visible, &cache).upload, vec![home]);
    assert!(!cache.ensure(home, 1, &data, flags, lookup));
    assert_eq!(planner.frame_cached(&visible, &cache).upload_bytes, 0);
    assert!(cache.ensure(home, 1, &data, flags, |_| None));
    assert_eq!(area(cache.quads(home).unwrap()), 6);
}

#[test]
fn edited_and_evicted_meshes_cannot_draw_an_old_equal_size_upload() {
    use craftverse_engine::world::{ChunkPos, World};
    let mut world = World::default();
    let pos = ChunkPos(0, 0);
    let generation = world.request(pos).unwrap();
    world.begin_generation(&generation).unwrap();
    world.finish_generation(&generation).unwrap();
    let commit = world.edit([(Block([0, 5, 6]), Some(solid()))]).unwrap();
    let mut cache = MeshCache::new();
    let mut planner = ViewPlanner::new(192);
    let a = Section([-1, 0, 0]);
    let b = Section([0, 0, 0]);
    let c = Section([1, 0, 0]);
    let visible = [(a, 64), (b, 64), (c, 64)];
    let mut data = SectionData::default();
    put(&mut data, [2, 2, 2], Some(solid()));
    let ensure = |cache: &mut MeshCache, k| cache.ensure(k, 0, &data, [false; 6], |_| None);
    for k in [a, b, c] {
        assert!(ensure(&mut cache, k))
    }
    assert_eq!(planner.frame_cached(&visible, &cache).upload_bytes, 192);
    cache.edited(&commit);
    assert_eq!(planner.resident_bytes(), 64);
    assert_eq!(planner.frame_cached(&visible, &cache).draw, vec![c]);
    for k in [a, b] {
        assert!(ensure(&mut cache, k))
    }
    assert_eq!(planner.frame_cached(&visible, &cache).upload, vec![a, b]);
    cache.retain(|k| k != a);
    assert!(ensure(&mut cache, a));
    assert_eq!(planner.frame_cached(&visible, &cache).upload, vec![a]);
    assert_eq!(planner.missing(&[(b, 256)]), vec![b]);
    assert!(planner.frame_cached(&[(b, 256)], &cache).draw.is_empty());
    assert!(!planner.is_resident(b));
}

#[test]
fn changed_payload_size_requires_a_new_upload() {
    let s = Section([0; 3]);
    let mut planner = ViewPlanner::new(128);
    assert_eq!(planner.frame(&[(s, 32)]).upload_bytes, 32);
    assert_eq!(planner.frame(&[(s, 128)]).upload_bytes, 128);
    assert_eq!(planner.resident_bytes(), 128);
}

#[test]
fn uniform_mesh_tracks_transparent_borders_and_mixed_neighbour_edits() {
    use craftverse_engine::world::{ChunkPos, World};
    let mut world = World::default();
    let mut cache = MeshCache::new();
    let origin = Section([0, -1, 0]);
    let water = Voxel {
        opaque: false,
        ..solid()
    };
    for x in 0..2 {
        let ticket = world.request(ChunkPos(x, 0)).unwrap();
        world.begin_generation(&ticket).unwrap();
        world
            .load_sections(&ticket, 0, [(-1, SectionData::filled(water))])
            .unwrap();
    }
    let mut check = |world: &World, uniform| {
        let chunk = world.chunk(ChunkPos(0, 0)).unwrap();
        let data = chunk.section(-1).unwrap();
        let neighbors = [true, false, true, true, false, false];
        assert!(cache.ensure_world(origin, 0, data, neighbors, world));
        assert!(!cache.ensure_world(origin, 0, data, neighbors, world));
        let quads = cache.quads(origin).unwrap();
        assert_eq!(
            quads,
            section_mesh(origin, data, |b| world.get(b).ok().flatten())
        );
        assert_eq!(quads.len() == 5, uniform);
        assert_eq!(
            world
                .chunk(ChunkPos(1, 0))
                .unwrap()
                .section(-1)
                .unwrap()
                .uniform()
                .is_some(),
            uniform
        );
    };
    check(&world, true);
    for (z, cell, uniform) in [
        (6, None, false),
        (7, None, false),
        (6, Some(water), false),
        (7, Some(water), true),
    ] {
        world.set(Block([16, -8, z]), cell).unwrap();
        check(&world, uniform);
    }
}
