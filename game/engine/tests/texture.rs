use craftverse_engine::{
    registry::{Registry, Slot, Source, StableId},
    texture::{IndexError, Texture, TextureError, TextureIndex, TextureSlot, mip_chain},
};

const PACK: Source = Source {
    path: "wind-brick/manifest.json",
    json: include_str!("../../../tests/fixtures/packs/wind-brick/manifest.json"),
};
const BRICK: Source = Source {
    path: "wind-brick/data/blocks/wind_brick.json",
    json: include_str!("../../../tests/fixtures/packs/wind-brick/data/blocks/wind_brick.json"),
};

fn name(value: &str) -> StableId {
    value.to_owned().try_into().unwrap()
}

fn solid(r: u8, g: u8, b: u8) -> Texture {
    Texture::new(8, 8, vec![[r, g, b, 255]; 64].concat()).unwrap()
}

#[test]
fn missing_names_resolve_to_the_placeholder_default() {
    let mut index = TextureIndex::default();
    assert_eq!(index.slot("lab:block:absent"), TextureSlot::DEFAULT);
    assert!(index.is_missing("lab:block:absent"));
    assert_eq!(
        index.texture(TextureSlot::DEFAULT),
        &Texture::placeholder(),
        "slot 0 is the placeholder"
    );
    let stone = name("lab:block:stone");
    let slot = index.insert(stone.clone(), solid(120, 120, 120)).unwrap();
    assert_eq!(index.slot("lab:block:stone"), slot);
    assert!(!index.is_missing("lab:block:stone"));
    assert_eq!(
        index.unresolved([&stone, &name("lab:block:absent")]),
        vec![&name("lab:block:absent")]
    );
}

#[test]
fn placeholder_is_a_diagnosable_checker() {
    let placeholder = Texture::placeholder();
    assert_eq!((placeholder.width, placeholder.height), (8, 8));
    let colors: std::collections::BTreeSet<&[u8]> = placeholder.rgba.chunks(4).collect();
    assert_eq!(
        colors,
        [&[255, 0, 255, 255][..], &[0, 0, 0, 255][..]]
            .into_iter()
            .collect()
    );
    let magenta = placeholder.rgba.chunks(4).filter(|p| p[0] == 255).count();
    assert_eq!(magenta, 32, "the two checks split the tile evenly");
}

#[test]
fn replacing_one_texture_keeps_names_and_slots() {
    let mut registry = Registry::default();
    registry.register(PACK, &[BRICK]).unwrap();
    let (palette, _) = registry.palette(&[]).unwrap();
    let id = palette.id("workshop:block:wind_brick").unwrap();

    let mut index = TextureIndex::default();
    let brick = name("workshop:block:wind_brick");
    let slot = index.insert(brick.clone(), solid(1, 2, 3)).unwrap();

    let old = index
        .replace("workshop:block:wind_brick", solid(9, 8, 7))
        .unwrap();
    assert_eq!(old, solid(1, 2, 3));

    assert_eq!(index.names(), std::slice::from_ref(&brick));
    assert_eq!(index.slot("workshop:block:wind_brick"), slot);
    assert_eq!(index.texture(slot), &solid(9, 8, 7));
    assert!(index.unresolved([&brick]).is_empty());

    match palette.slot(id) {
        Some(Slot::Present(block)) => assert_eq!(block.name, "风鸣砖"),
        other => panic!("block identity is independent of texture pixels: {other:?}"),
    }
    assert_eq!(palette.id("workshop:block:wind_brick"), Some(id));
    assert_eq!(palette.names(), std::slice::from_ref(&brick));
}

#[test]
fn failed_replacements_leave_the_index_untouched() {
    let mut index = TextureIndex::default();
    let stone = name("lab:block:stone");
    let slot = index.insert(stone.clone(), solid(120, 120, 120)).unwrap();
    assert_eq!(
        index.insert(stone.clone(), solid(1, 1, 1)),
        Err(IndexError::Duplicate("lab:block:stone".to_owned()))
    );
    assert_eq!(
        index.replace("lab:block:absent", solid(1, 1, 1)),
        Err(IndexError::Unknown("lab:block:absent".to_owned()))
    );
    assert_eq!(index.names(), std::slice::from_ref(&stone));
    assert_eq!(index.slot("lab:block:stone"), slot);
    assert_eq!(index.texture(slot), &solid(120, 120, 120));
}

#[test]
fn texture_payloads_are_validated() {
    assert_eq!(Texture::new(0, 8, vec![]), Err(TextureError::Empty));
    assert_eq!(Texture::new(8, 0, vec![]), Err(TextureError::Empty));
    assert_eq!(
        Texture::new(8, 8, vec![0; 3]),
        Err(TextureError::Length {
            expected: 256,
            actual: 3
        })
    );
    assert!(Texture::new(1, 1, vec![255, 255, 255, 255]).is_ok());
}

#[test]
fn mip_levels_halve_the_tile_down_to_one_pixel() {
    let levels = mip_chain(&solid(10, 20, 30));
    assert_eq!(
        levels
            .iter()
            .map(|t| (t.width, t.height))
            .collect::<Vec<_>>(),
        [(8, 8), (4, 4), (2, 2), (1, 1)]
    );
    for level in &levels {
        assert!(
            level.rgba.chunks(4).all(|p| p == [10, 20, 30, 255]),
            "a flat tile stays flat at every level"
        );
    }
    let odd = mip_chain(&Texture::new(3, 3, vec![9; 3 * 3 * 4]).unwrap());
    assert_eq!(
        odd.iter().map(|t| (t.width, t.height)).collect::<Vec<_>>(),
        [(3, 3), (1, 1)]
    );
    assert_eq!(odd[1], Texture::new(1, 1, vec![9; 4]).unwrap());
}

#[test]
fn mip_averages_stay_inside_one_tile() {
    // Two-tone checker; every level must be a blend of the two tile colours.
    let checker = Texture::new(
        2,
        2,
        [
            [200u8, 0, 0, 255],
            [40, 0, 0, 255],
            [40, 0, 0, 255],
            [200, 0, 0, 255],
        ]
        .concat(),
    )
    .unwrap();
    let levels = mip_chain(&checker);
    assert_eq!(levels[1], Texture::new(1, 1, vec![120, 0, 0, 255]).unwrap());
    for level in &levels {
        for pixel in level.rgba.chunks(4) {
            assert!(
                (pixel[0] == 200 || pixel[0] == 40 || pixel[0] == 120)
                    && pixel[1] == 0
                    && pixel[2] == 0,
                "mips must not borrow texels from any other tile: {pixel:?}"
            );
        }
    }
}

#[test]
fn transparent_borders_preserve_leaf_hue_in_distant_tiles() {
    let leaf = Texture::new(
        2,
        2,
        [
            [124u8, 210, 54, 255],
            [0, 0, 0, 0],
            [255, 0, 255, 0],
            [0, 0, 0, 0],
        ]
        .concat(),
    )
    .unwrap();
    assert_eq!(mip_chain(&leaf)[1].rgba, [124, 210, 54, 63]);
}
