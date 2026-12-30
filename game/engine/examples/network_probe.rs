//! Cross-runtime fixture. Treat all 64-bit values as opaque bytes in JS.
use craftverse_engine::network::*;
fn replay() -> Vec<u8> {
    use Message::*;
    let mut trace = Vec::new();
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
