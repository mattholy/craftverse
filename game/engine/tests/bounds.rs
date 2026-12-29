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

#[test]
fn position_datagrams_survive_loss_reordering_and_invalid_updates() {
    let bounds = WorldBounds::default();
    let mut channel = wire::PositionChannel::new(7, 42);
    let first = Block([1, -1024, -1]);
    let latest = Block([2, 3071, -2]);
    let old = wire::encode(bounds, first).unwrap();
    let new = wire::encode(bounds, latest).unwrap();
    assert!(channel.receive(bounds, 7, 42, 0, &old));
    // Sequence 1 is lost, 2 arrives late, and 3 is duplicated.
    assert!(channel.receive(bounds, 7, 42, 3, &new));
    assert!(!channel.receive(bounds, 7, 42, 2, &old));
    assert!(!channel.receive(bounds, 7, 42, 3, &old));
    assert!(!channel.receive(bounds, 6, 42, 4, &old));
    assert!(!channel.receive(bounds, 7, 41, 4, &old));
    for length in 0..old.len() {
        assert!(!channel.receive(bounds, 7, 42, 4, &old[..length]));
    }
    assert!(!channel.receive(bounds, 7, 42, 4, &[0; 25]));
    let outside =
        wire::encode(WorldBounds::new(-2048, 4096).unwrap(), Block([0, 3072, 0])).unwrap();
    assert!(!channel.receive(bounds, 7, 42, 4, &outside));
    assert_eq!(channel.latest(), Some((3, latest)));
    assert!(channel.receive(bounds, 7, 42, 4, &old));
    assert_eq!(channel.latest(), Some((4, first)));
    let mut rejoined = wire::PositionChannel::new(8, 42);
    assert!(!rejoined.receive(bounds, 7, 42, 5, &new));
    assert!(rejoined.receive(bounds, 8, 42, 0, &old));
}

#[test]
fn loopback_datagrams_preserve_coordinate_message_boundaries() -> std::io::Result<()> {
    use std::{net::UdpSocket, time::Duration};
    let sender = UdpSocket::bind("127.0.0.1:0")?;
    let receiver = UdpSocket::bind("127.0.0.1:0")?;
    sender.connect(receiver.local_addr()?)?;
    receiver.connect(sender.local_addr()?)?;
    receiver.set_read_timeout(Some(Duration::from_secs(2)))?;
    let bounds = WorldBounds::default();
    // Extra space ensures that an oversized datagram cannot masquerade as a valid one.
    let mut buffer = [0; 25];
    for y in [-1024, -1, 0, 1, 3071] {
        let point = Block([1_000_000, y, -1_000_000]);
        let packet = wire::encode(bounds, point).unwrap();
        for payload in [&packet[..23], &[0; 25], &packet[..]] {
            sender.send(payload)?;
            let size = receiver.recv(&mut buffer)?;
            assert_eq!(size, payload.len());
            assert_eq!(
                wire::decode(bounds, &buffer[..size]),
                (size == packet.len()).then_some(point)
            );
        }
    }
    Ok(())
}
