//! Cross-runtime fixture. Treat all 64-bit values as opaque bytes in JS.
use craftverse_engine::network::*;
fn run_host(adapter: impl Transport) -> Vec<u8> {
    let mut host = Authority::new(10, 2, [4; 32]);
    let raw = ed25519_dalek::SigningKey::from_bytes(&[7; 32])
        .verifying_key()
        .to_bytes();
    let key = Key::ed25519(raw).unwrap();
    assert_eq!(Key::decode(key.encode()), Ok(key));
    use ed25519_dalek::Signer;
    let hello = Frame::new(
        0,
        Scope::default(),
        Message::Hello {
            key: raw,
            packs: [2; 32],
            registry: [3; 32],
        },
    );
    let pending = host.begin(hello, [5; 32], 0).unwrap();
    let challenge = pending.challenge();
    let bytes = ed25519_dalek::SigningKey::from_bytes(&[7; 32])
        .sign(&transcript(key, challenge).unwrap())
        .to_bytes();
    let proof = Frame::new(
        challenge.session,
        Scope::default(),
        Message::Proof {
            signature: [
                bytes[..32].try_into().unwrap(),
                bytes[32..].try_into().unwrap(),
            ],
        },
    );
    let user = host.finish(pending, proof, 1, false).unwrap();
    let mut trace = hello.encode();
    trace.extend(challenge.encode());
    trace.extend(proof.encode());
    for (id, action) in [
        (1, Action::Take(2)),
        (1, Action::Take(2)),
        (2, Action::Deposit(1)),
    ] {
        let command = Frame::new(
            user.number(),
            Scope::default(),
            Message::Command { id, action },
        );
        let (route, bytes) = dispatch(
            &mut host,
            user,
            &adapter,
            adapter.route(Lane::Control),
            &command.encode(),
        )
        .unwrap();
        assert_eq!(route, adapter.route(Lane::Control));
        trace.extend(bytes);
    }
    assert_eq!((host.stock(), host.inventory(user)), (1, Ok(1)));
    trace
}
fn replay() -> Vec<u8> {
    use Message::*;
    let mut trace = run_host(WebRtc);
    assert_eq!(trace, run_host(WebTransport));
    for message in [
        Hello {
            key: [1; 32],
            packs: [2; 32],
            registry: [3; 32],
        },
        Command {
            id: u64::MAX,
            action: Action::Take(1),
        },
        Input {
            sequence: 1,
            movement: [-1, 1],
        },
        Snapshot {
            entity: 8,
            sequence: 33,
            tick: 50,
            processed: 1,
            position: [i64::MIN, i64::MAX],
        },
        Full {
            chunk: 42,
            revision: 5,
            value: 0,
        },
        Delta {
            chunk: 42,
            base: 5,
            revision: 6,
            value: 1,
        },
        Resync { chunk: 42 },
        Ack {
            id: u64::MAX,
            inventory: 1,
        },
        Error {
            id: 7,
            reason: Fault::Denied,
        },
    ] {
        let frame = Frame::new(10, Scope::default(), message);
        let bytes = frame.encode();
        assert_eq!(Frame::decode(message.lane(), &bytes), Ok(frame));
        trace.extend(bytes);
    }
    trace
}
#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use std::io::{Read, Write};
    let data = replay();
    if std::env::args().nth(1).as_deref() == Some("verify") {
        let mut bytes = Vec::new();
        std::io::stdin()
            .take(data.len() as u64 + 1)
            .read_to_end(&mut bytes)
            .unwrap();
        verify(&bytes);
    } else {
        std::io::stdout().write_all(&data).unwrap();
    }
}
fn verify(mut data: &[u8]) {
    let expected = replay();
    assert_eq!(data, expected);
    while !data.is_empty() {
        let size = Frame::length(data[..4].try_into().unwrap()).unwrap() + 4;
        assert!(
            [Lane::Control, Lane::Chunk, Lane::Realtime]
                .into_iter()
                .any(|l| Frame::decode(l, &data[..size]).is_ok())
        );
        data = &data[size..];
    }
}
#[cfg(target_arch = "wasm32")]
fn main() {}
#[cfg(target_arch = "wasm32")]
mod wasm {
    thread_local! {static BUFFER:std::cell::RefCell<Vec<u8>>=std::cell::RefCell::new(super::replay());}
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_ptr() -> *mut u8 {
        BUFFER.with_borrow_mut(|b| b.as_mut_ptr())
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn trace_len() -> usize {
        BUFFER.with_borrow(Vec::len)
    }
    #[unsafe(no_mangle)]
    pub extern "C" fn check() {
        BUFFER.with_borrow(|b| super::verify(b))
    }
}
