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
