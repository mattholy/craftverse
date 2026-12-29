//! Fixed-width coordinate payload, independent of transport and world height.
use crate::{WorldBounds, coords::Block};

pub type BlockPacket = [u8; 24];

pub fn encode(bounds: WorldBounds, block: Block) -> Option<BlockPacket> {
    if !bounds.contains(block) {
        return None;
    }
    let mut bytes = [0; 24];
    for (dst, axis) in bytes.as_chunks_mut::<8>().0.iter_mut().zip(block.0) {
        dst.copy_from_slice(&axis.to_be_bytes());
    }
    Some(bytes)
}

pub fn decode(bounds: WorldBounds, bytes: &[u8]) -> Option<Block> {
    let packet: &BlockPacket = bytes.try_into().ok()?;
    let mut xyz = [0; 3];
    for (axis, src) in xyz.iter_mut().zip(packet.as_chunks::<8>().0) {
        *axis = i64::from_be_bytes(*src);
    }
    let block = Block(xyz);
    bounds.contains(block).then_some(block)
}

/// One replaceable position channel per admitted session and entity.
/// The transport supplies the routing metadata separately from the coordinate payload.
#[derive(Debug)]
pub struct PositionChannel {
    session: u64,
    entity: u64,
    latest: Option<(u64, Block)>,
}

impl PositionChannel {
    pub fn new(session: u64, entity: u64) -> Self {
        Self {
            session,
            entity,
            latest: None,
        }
    }

    pub fn latest(&self) -> Option<(u64, Block)> {
        self.latest
    }

    /// Missing sequence numbers need no retransmission. Validate before advancing.
    pub fn receive(
        &mut self,
        bounds: WorldBounds,
        session: u64,
        entity: u64,
        sequence: u64,
        bytes: &[u8],
    ) -> bool {
        if (session, entity) != (self.session, self.entity)
            || self.latest.is_some_and(|(last, _)| sequence <= last)
        {
            return false;
        }
        let Some(block) = decode(bounds, bytes) else {
            return false;
        };
        self.latest = Some((sequence, block));
        true
    }
}
