use craftverse_engine::{WorldBounds, coords::Block, wire};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
};

#[test]
fn height_policy_follows_world_metadata_on_both_ends() {
    let bounds = WorldBounds::default();
    let wider = WorldBounds::new(-2048, 4096).unwrap();
    for y in [-1025, 3072] {
        let block = Block([-1, y, 1]);
        assert!(wire::encode(bounds, block).is_none());
        let bytes = wire::encode(wider, block).unwrap();
        assert_eq!(&bytes[8..16], &y.to_be_bytes());
        assert_eq!(wire::decode(wider, &bytes), Some(block));
        assert!(wire::decode(bounds, &bytes).is_none());
        assert!(wire::decode(wider, &bytes[..23]).is_none());
        assert!(wire::decode(wider, &[0; 25]).is_none());
        assert!(!wider.collides(block, 1.try_into().unwrap(), |_| false));
    }
}

#[test]
fn every_height_survives_section_and_packet_round_trips() {
    let bounds = WorldBounds::default();
    assert_eq!(bounds.heights(), -1024..3072);
    for y in bounds.heights() {
        let block = Block([i64::MIN, y, i64::MAX]);
        let (section, local) = block.split();
        let restored = section.block(local).unwrap();
        let bytes = wire::encode(bounds, restored).unwrap();
        assert_eq!(wire::decode(bounds, &bytes), Some(block));
    }
}

#[test]
fn signed_heights_round_trip_over_tcp() -> std::io::Result<()> {
    let bounds = WorldBounds::default();
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let mut client = TcpStream::connect(listener.local_addr()?)?;
    let (mut server, _) = listener.accept()?;
    let mut bytes = [0; 24];
    for y in [-1024, -1023, -1, 0, 1, 3070, 3071] {
        let block = Block([-1_000_000, y, 1_000_000]);
        client.write_all(&wire::encode(bounds, block).unwrap())?;
        server.read_exact(&mut bytes)?;
        let received = wire::decode(bounds, &bytes).unwrap();
        assert_eq!(received, block);
        let blocked = |b| bounds.collides(b, 2.try_into().unwrap(), |cell| cell.0[1] == 0);
        assert_eq!(blocked(received), matches!(y, -1 | 0 | 3071));
        server.write_all(&wire::encode(bounds, received).unwrap())?;
        client.read_exact(&mut bytes)?;
        assert_eq!(wire::decode(bounds, &bytes), Some(block));
    }
    Ok(())
}
