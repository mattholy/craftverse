//! Deterministic gameplay streams. No global mutable RNG state.
#[derive(Clone, Copy)]
pub struct WorldSeed(pub u64);

pub struct Stream(u64);

// SplitMix64 finalizer with explicit wraparound on all targets.
fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

impl WorldSeed {
    pub fn terrain(self, generator: u32, [x, z]: [i64; 2]) -> Stream {
        let domain = mix(self.0 ^ u64::from_be_bytes(*b"terrain!"));
        let version = mix(domain ^ u64::from(generator));
        Stream(mix(mix(version ^ x as u64) ^ z as u64))
    }

    pub fn entity(self, stable_id: u64) -> Stream {
        let domain = mix(self.0 ^ u64::from_be_bytes(*b"entities"));
        Stream(mix(domain ^ stable_id))
    }
}

impl Stream {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        mix(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heights(seed: WorldSeed, chunk: [i64; 2]) -> [i16; 256] {
        let mut rng = seed.terrain(1, chunk);
        core::array::from_fn(|_| (rng.next_u64() % 33) as i16 - 16)
    }

    #[test]
    fn terrain_reloads_in_any_order() {
        let seed = WorldSeed(42);
        let chunks = [[-1, 0], [0, -1], [0, 0], [1_000_000, -10]];
        let original = chunks.map(|c| heights(seed, c));
        for i in [3, 1, 2, 0, 1] {
            assert_eq!(heights(seed, chunks[i]), original[i]);
        }
        assert_ne!(original[0], original[1]);
        assert_ne!(original[0], heights(WorldSeed(43), chunks[0]));
        assert_ne!(
            seed.terrain(1, chunks[0]).next_u64(),
            seed.terrain(2, chunks[0]).next_u64()
        );
    }

    #[test]
    fn unrelated_draws_do_not_advance_an_entity() {
        let seed = WorldSeed(42);
        let mut a = seed.entity(1);
        let mut b = seed.entity(2);
        let mut reference = seed.entity(1);
        let mut terrain = seed.terrain(1, [0, 0]);
        for _ in 0..64 {
            let expected = reference.next_u64();
            assert_ne!(b.next_u64(), expected);
            assert_ne!(terrain.next_u64(), expected);
            assert_eq!(a.next_u64(), expected);
        }
        assert_eq!(Stream(0).next_u64(), 0xe220_a839_7b1d_cdaf);
    }
}
