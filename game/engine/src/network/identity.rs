use super::Fault;
use ed25519_dalek::VerifyingKey;
use sha2::{Digest, Sha256};

/// The tagged encoding is stable. Only the complete key participates in lookups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Key([u8; 32]);
impl Key {
    pub fn ed25519(bytes: [u8; 32]) -> Result<Self, Fault> {
        let public = VerifyingKey::from_bytes(&bytes).map_err(|_| Fault::Invalid)?;
        let point = public.to_edwards();
        if public.is_weak() || !point.is_torsion_free() || point.compress().to_bytes() != bytes {
            return Err(Fault::Invalid);
        }
        Ok(Self(bytes))
    }
    pub fn encode(self) -> [u8; 33] {
        let mut tagged = [1; 33];
        tagged[1..].copy_from_slice(&self.0);
        tagged
    }
    pub fn decode(tagged: [u8; 33]) -> Result<Self, Fault> {
        if tagged[0] != 1 {
            return Err(Fault::Version);
        }
        Self::ed25519(tagged[1..].try_into().unwrap())
    }
    pub fn fingerprint(self) -> [u8; 8] {
        Sha256::digest(self.encode())[..8].try_into().unwrap()
    }
}
impl Key {
    pub(super) fn verify(self, message: &[u8], sig: [u8; 64]) -> Result<(), Fault> {
        VerifyingKey::from_bytes(&self.0)
            .map_err(|_| Fault::Invalid)?
            .verify_strict(message, &ed25519_dalek::Signature::from_bytes(&sig))
            .map_err(|_| Fault::Denied)
    }
}
#[cfg(test)]
pub(super) fn fixture(seed: u8) -> Key {
    Key::ed25519(
        ed25519_dalek::SigningKey::from_bytes(&[seed; 32])
            .verifying_key()
            .to_bytes(),
    )
    .unwrap()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_keys() {
        assert_eq!(Key::ed25519([0; 32]), Err(Fault::Invalid));
        let key = fixture(1);
        let mut bytes = key.encode();
        assert_eq!(Key::decode(bytes), Ok(key));
        assert_ne!(key.fingerprint(), fixture(2).fingerprint());
        bytes[0] = 0;
        assert_eq!(Key::decode(bytes), Err(Fault::Version));
    }
}
