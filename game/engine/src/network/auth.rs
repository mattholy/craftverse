use super::*;
/// Owned by the accepting connection. Dropping or consuming it revokes the challenge.
/// The host must supply a fresh random instance id on startup and a CSPRNG nonce per join.
pub struct Pending {
    session: Session,
    nonce: [u8; 32],
    expires: u64,
}
impl Pending {
    pub fn challenge(&self) -> Frame {
        Frame::new(
            self.session.number,
            Scope::default(),
            Message::Challenge {
                host: self.session.host,
                world: self.session.world,
                nonce: self.nonce,
                fingerprint: self.session.key.fingerprint(),
            },
        )
    }
    pub fn transcript(&self) -> Vec<u8> {
        transcript(self.session.key, self.challenge()).expect("challenge")
    }
}
pub fn transcript(key: Key, challenge: Frame) -> Result<Vec<u8>, Fault> {
    let Message::Challenge {
        host,
        world,
        nonce,
        fingerprint,
    } = challenge.message
    else {
        return Err(Fault::Invalid);
    };
    if fingerprint != key.fingerprint() {
        return Err(Fault::Denied);
    }
    let mut bytes = b"Craftverse/join/ed25519".to_vec();
    bytes.extend(VERSION.to_be_bytes());
    bytes.extend(host);
    bytes.extend(world.to_be_bytes());
    bytes.extend(challenge.session.to_be_bytes());
    bytes.extend(key.encode());
    bytes.extend(nonce);
    Ok(bytes)
}

impl Authority {
    pub fn begin(&mut self, hello: Frame, nonce: [u8; 32], now: u64) -> Result<Pending, Fault> {
        let Message::Hello {
            key,
            packs,
            registry,
        } = hello.message
        else {
            return Err(Fault::Invalid);
        };
        if hello.session != 0 || hello.scope != Scope::default() {
            return Err(Fault::Invalid);
        }
        if packs != self.packs || registry != self.registry {
            return Err(Fault::Dependencies);
        }
        let session = self.reserve(Key::ed25519(key)?)?;
        Ok(Pending {
            session,
            nonce,
            expires: now.saturating_add(200),
        })
    }
    pub fn finish(
        &mut self,
        pending: Pending,
        proof: Frame,
        now: u64,
        takeover: bool,
    ) -> Result<Session, Fault> {
        let session = pending.session;
        if session.host != self.host
            || session.world != self.world
            || proof.session != session.number
            || proof.scope != Scope::default()
            || now >= pending.expires
        {
            return Err(Fault::Session);
        }
        let Message::Proof { signature: [a, b] } = proof.message else {
            return Err(Fault::Invalid);
        };
        let mut sig = [0; 64];
        sig[..32].copy_from_slice(&a);
        sig[32..].copy_from_slice(&b);
        session.key.verify(&pending.transcript(), sig)?;
        let role = self.roles.entry(session.key).or_default();
        if role.last_admitted >= session.number || (!takeover && role.active != 0) {
            return Err(Fault::Conflict);
        }
        role.destination = None;
        role.active = session.number;
        role.last_admitted = session.number;
        Ok(session)
    }
}

#[cfg(test)]
mod proof_tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    #[test]
    fn challenge_is_one_use_bound_and_expires() {
        let signer = SigningKey::from_bytes(&[7; 32]);
        let hello = Frame::new(
            0,
            Scope::default(),
            Message::Hello {
                key: signer.verifying_key().to_bytes(),
                packs: [2; 32],
                registry: [3; 32],
            },
        );
        let mut h = Authority::new(1, 2, [4; 32], [2; 32], [3; 32]);
        let mut other = Authority::new(1, 2, [5; 32], [2; 32], [3; 32]);
        for (packs, registry) in [([1; 32], [3; 32]), ([2; 32], [4; 32])] {
            let invalid = Frame::new(
                0,
                Scope::default(),
                Message::Hello {
                    key: signer.verifying_key().to_bytes(),
                    packs,
                    registry,
                },
            );
            assert!(matches!(
                h.begin(invalid, [1; 32], 0),
                Err(Fault::Dependencies)
            ));
        }
        let p = h.begin(hello, [1; 32], 0).unwrap();
        let sign = |p: &Pending, k: &SigningKey| {
            let bytes = k.sign(&p.transcript()).to_bytes();
            Frame::new(
                p.session.number,
                Scope::default(),
                Message::Proof {
                    signature: [
                        bytes[..32].try_into().unwrap(),
                        bytes[32..].try_into().unwrap(),
                    ],
                },
            )
        };
        let proof = sign(&p, &signer);
        let foreign = other.begin(hello, [1; 32], 0).unwrap();
        assert_eq!(other.finish(foreign, proof, 1, false), Err(Fault::Denied));
        let s = h.finish(p, proof, 1, false).unwrap();
        let next = h.begin(hello, [2; 32], 1).unwrap();
        assert_eq!(
            h.finish(next, Frame::new(2, proof.scope, proof.message), 2, true),
            Err(Fault::Denied)
        );
        let third = h.begin(hello, [3; 32], 2).unwrap();
        let fake = sign(&third, &SigningKey::from_bytes(&[8; 32]));
        assert_eq!(h.finish(third, fake, 2, true), Err(Fault::Denied));
        let late = h.begin(hello, [4; 32], 3).unwrap();
        let valid = sign(&late, &signer);
        assert_eq!(h.finish(late, valid, 203, true), Err(Fault::Session));
        assert_eq!(h.inventory(s), Ok(0));
    }
}
