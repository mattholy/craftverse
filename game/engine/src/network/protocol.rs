use serde::{Deserialize, Serialize};

pub const VERSION: u16 = 1;
pub const MAX_FRAME: usize = 16 * 1024;

#[derive(Debug, Copy, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lane {
    Control,
    Chunk,
    Realtime,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub dimension: u32,
    pub generation: u64,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub enum Action {
    Take(u16),
    Deposit(u16),
    Travel(u32),
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub enum Fault {
    Invalid,
    Version,
    Limit,
    Session,
    Denied,
    Conflict,
    Stale,
    Dependencies,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub enum Message {
    Ready {
        last_command: Option<u64>,
        tick: u64,
        inventory: u32,
        position: [i64; 2],
    },
    Challenge {
        host: [u8; 32],
        world: u64,
        nonce: [u8; 32],
        fingerprint: [u8; 8],
    },
    Proof {
        signature: [[u8; 32]; 2],
    },
    Hello {
        key: [u8; 32],
        packs: [u8; 32],
        registry: [u8; 32],
    },
    Command {
        id: u64,
        action: Action,
    },
    Input {
        seen_tick: u64,
        sequence: u64,
        movement: [i16; 2],
    },
    Snapshot {
        entity: u64,
        sequence: u64,
        tick: u64,
        processed: u64,
        position: [i64; 2],
    },
    Full {
        chunk: u64,
        revision: u64,
        value: u32,
    },
    Delta {
        chunk: u64,
        base: u64,
        revision: u64,
        value: u32,
    },
    Resync {
        chunk: u64,
    },
    Ack {
        id: u64,
        inventory: u32,
    },
    Error {
        id: u64,
        reason: Fault,
    },
}
impl Message {
    pub fn lane(&self) -> Lane {
        match self {
            Self::Full { .. } => Lane::Chunk,
            Self::Snapshot { .. } | Self::Input { .. } => Lane::Realtime,
            _ => Lane::Control,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    version: u16,
    pub session: u64,
    pub scope: Scope,
    pub message: Message,
}
impl Frame {
    pub fn new(session: u64, scope: Scope, message: Message) -> Self {
        Self {
            version: VERSION,
            session,
            scope,
            message,
        }
    }
    // Each stream frame has a big-endian payload length. Check it before allocating.
    pub fn length(header: [u8; 4]) -> Result<usize, Fault> {
        let size = u32::from_be_bytes(header) as usize;
        if !(1..=MAX_FRAME).contains(&size) {
            return Err(Fault::Limit);
        }
        Ok(size)
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = vec![0; 4];
        serde_json::to_writer(&mut bytes, self).expect("fixed protocol fields");
        let len = bytes.len() - 4;
        assert!(len <= MAX_FRAME);
        bytes[..4].copy_from_slice(&(len as u32).to_be_bytes());
        bytes
    }
    pub fn decode(lane: Lane, bytes: &[u8]) -> Result<Self, Fault> {
        let (header, data) = bytes.split_first_chunk().ok_or(Fault::Invalid)?;
        if Self::length(*header)? != data.len() {
            return Err(Fault::Invalid);
        }
        let frame: Self = serde_json::from_slice(data).map_err(|_| Fault::Invalid)?;
        if frame.version != VERSION {
            return Err(Fault::Version);
        }
        if frame.message.lane() != lane {
            return Err(Fault::Invalid);
        }
        Ok(frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_wrong_lane_version_and_truncation() {
        let mut f = Frame::new(1, Scope::default(), Message::Resync { chunk: 2 });
        let b = f.encode();
        for end in 0..b.len() {
            assert!(Frame::decode(Lane::Control, &b[..end]).is_err());
        }
        assert_eq!(Frame::decode(Lane::Chunk, &b), Err(Fault::Invalid));
        f.version += 1;
        assert_eq!(
            Frame::decode(Lane::Control, &f.encode()),
            Err(Fault::Version)
        );
    }
}
