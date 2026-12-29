use craftverse_engine::{
    registry::{Registry, Slot, Source, StableId},
    texture::{IndexError, Texture, TextureError, TextureIndex, TextureSlot},
};

const PACK: Source = Source {
    path: "wind-brick/manifest.json",
    json: include_str!("../../../mod_sdk/examples/wind-brick/manifest.json"),
};
const BRICK: Source = Source {
    path: "wind-brick/data/blocks/wind_brick.json",
    json: include_str!("../../../mod_sdk/examples/wind-brick/data/blocks/wind_brick.json"),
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
    assert_eq!(index.slot("lab:absent"), TextureSlot::DEFAULT);
    assert!(index.is_missing("lab:absent"));
    assert_eq!(
        index.texture(TextureSlot::DEFAULT),
        &Texture::placeholder(),
        "slot 0 is the placeholder"
    );
    let stone = name("lab:stone");
    let slot = index.insert(stone.clone(), solid(120, 120, 120)).unwrap();
    assert_eq!(index.slot("lab:stone"), slot);
    assert!(!index.is_missing("lab:stone"));
    assert_eq!(
        index.unresolved([&stone, &name("lab:absent")]),
        vec![&name("lab:absent")]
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
    let id = palette.id("workshop:wind_brick").unwrap();

    let mut index = TextureIndex::default();
    let brick = name("workshop:wind_brick");
    let slot = index.insert(brick.clone(), solid(1, 2, 3)).unwrap();

    let old = index
        .replace("workshop:wind_brick", solid(9, 8, 7))
        .unwrap();
    assert_eq!(old, solid(1, 2, 3));

    assert_eq!(index.names(), std::slice::from_ref(&brick));
    assert_eq!(index.slot("workshop:wind_brick"), slot);
    assert_eq!(index.texture(slot), &solid(9, 8, 7));
    assert!(index.unresolved([&brick]).is_empty());

    match palette.slot(id) {
        Some(Slot::Present(block)) => assert_eq!(block.name, "风鸣砖"),
        other => panic!("block identity is independent of texture pixels: {other:?}"),
    }
    assert_eq!(palette.id("workshop:wind_brick"), Some(id));
    assert_eq!(palette.names(), std::slice::from_ref(&brick));
}

#[test]
fn failed_replacements_leave_the_index_untouched() {
    let mut index = TextureIndex::default();
    let stone = name("lab:stone");
    let slot = index.insert(stone.clone(), solid(120, 120, 120)).unwrap();
    assert_eq!(
        index.insert(stone.clone(), solid(1, 1, 1)),
        Err(IndexError::Duplicate("lab:stone".to_owned()))
    );
    assert_eq!(
        index.replace("lab:absent", solid(1, 1, 1)),
        Err(IndexError::Unknown("lab:absent".to_owned()))
    );
    assert_eq!(index.names(), std::slice::from_ref(&stone));
    assert_eq!(index.slot("lab:stone"), slot);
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
