//! Browser interoperability fixture. Only public bytes cross this boundary.
use craftverse_engine::network::{Authority, Frame, Key, Message, Scope};
use std::io::{Read, Write};

fn main() {
    let mut input = Vec::new();
    std::io::stdin().read_to_end(&mut input).unwrap();
    let key: [u8; 32] = input[..32].try_into().unwrap();
    assert_eq!(Key::ed25519(key).unwrap().fingerprint(), input[32..40]);
    let mut host = Authority::new(10, 2, [4; 32], [2; 32], [3; 32]);
    let hello = Frame::new(
        0,
        Scope::default(),
        Message::Hello {
            key,
            packs: [2; 32],
            registry: [3; 32],
        },
    );
    let pending = host.begin(hello, [5; 32], 0).unwrap();
    if input.len() == 40 {
        std::io::stdout().write_all(&pending.transcript()).unwrap();
        return;
    }
    let proof = Frame::new(
        pending.challenge().session,
        Scope::default(),
        Message::Proof {
            signature: [
                input[40..72].try_into().unwrap(),
                input[72..].try_into().unwrap(),
            ],
        },
    );
    host.finish(pending, proof, 1, false).unwrap();
}
