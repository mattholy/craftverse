//! One independent scratch buffer per WebAssembly instance. The host copies
//! the result before issuing another call. No shared memory or JS-owned pointers.
use craftverse_engine::{
    coords::Section,
    streaming::{Budget, Key, Priority, Radii, Stream, Ticket, View, WindowLimits, horizon_tile},
    terrain::{
        Generator,
        dimensions::{Catalog, Realm},
    },
    world::{ChunkPos, VOLUME},
};
use std::{cell::RefCell, sync::LazyLock};

static CATALOG: LazyLock<Catalog> = LazyLock::new(super::catalog);
thread_local! {
    static NAME:RefCell<[u8;256]>=const{RefCell::new([0;256])};
    static OUTPUT:RefCell<[i32;VOLUME]>=const{RefCell::new([0;VOLUME])};
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_name() -> *mut u8 {
    NAME.with_borrow_mut(|v| v.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_output() -> *mut i32 {
    OUTPUT.with_borrow_mut(|v| v.as_mut_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_generate(len: usize, seed: u64, x: i64, y: i64, z: i64, kind: u32) -> usize {
    NAME.with_borrow(|buf| {
        let instance = std::str::from_utf8(buf.get(..len)?).ok()?;
        let realm = Realm::new(
            "lab:sample".to_owned().try_into().ok()?,
            &CATALOG,
            "craftverse:standard",
            Generator::new(seed),
        )
        .ok()?;
        let d = realm.get(instance)?;
        OUTPUT.with_borrow_mut(|out| match kind {
            0 => {
                out.fill(0);
                d.visit_section(Section([x, y, z]), |local, m| {
                    out[local.index()] = m as i32 + 1
                })?;
                Some(VOLUME)
            }
            1 => {
                let tile = horizon_tile(d, ChunkPos(x, z))?;
                out[..tile.len()].copy_from_slice(&tile);
                Some(tile.len())
            }
            _ => None,
        })
    })
    .unwrap_or(0)
}

// A single lab session per coordinator instance. Jobs use the same module in
// independent workers. Keep tickets on the coordinator; only IDs cross JS.
use std::collections::{BTreeMap, VecDeque};
struct Preview {
    stream: Stream,
    pending: VecDeque<(Key, Priority)>,
    running: BTreeMap<u64, Ticket>,
}

thread_local! {
    static PREVIEW:RefCell<Option<Preview>>=const{RefCell::new(None)};
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_begin(center_x: i32, center_z: i32) -> usize {
    PREVIEW.with_borrow_mut(|state| {
        if state.is_some() {
            return 0;
        }
        let realm = Realm::new(
            "lab:sample".to_owned().try_into().unwrap(),
            &CATALOG,
            "craftverse:standard",
            Generator::new(42),
        )
        .unwrap();
        let scope = realm.get("craftverse:home").unwrap().scope().clone();
        let view = View {
            center: ChunkPos(center_x.into(), center_z.into()),
            heading: [0, -1],
        };
        let radii = Radii {
            simulation: None,
            detail: None,
            ..Radii::default()
        };
        let window = view
            .window(scope, 0, radii, WindowLimits::default())
            .unwrap();
        let count = window.work().len();
        *state = Some(Preview {
            stream: Stream::new(Budget {
                queued: 24,
                workers: 8,
                entries: count,
                bytes: count * 1024,
            }),
            pending: window.ordered().into(),
            running: BTreeMap::new(),
        });
        count
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_next() -> u64 {
    PREVIEW
        .with_borrow_mut(|state| {
            let p = state.as_mut()?;
            while let Some((k, priority)) = p.pending.front() {
                if !p.stream.request(k.clone(), 0, *priority) {
                    break;
                }
                p.pending.pop_front();
            }
            let ticket = p.stream.dispatch()?;
            let id = ticket.id();
            let pos = ticket.key().pos;
            OUTPUT.with_borrow_mut(|buf| {
                buf[0] = pos.0 as i32;
                buf[1] = pos.1 as i32;
            });
            p.running.insert(id, ticket);
            Some(id)
        })
        .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn cv_finish(id: u64) -> bool {
    PREVIEW
        .with_borrow_mut(|state| {
            let p = state.as_mut()?;
            let ticket = p.running.remove(&id)?;
            let data = OUTPUT.with_borrow(|buf| Box::from(&buf[..256]));
            Some(p.stream.finish(ticket, data))
        })
        .unwrap_or(false)
}
