//! One independent scratch buffer per WebAssembly instance. The host copies
//! the result before issuing another call. No shared memory or JS-owned pointers.
use craftverse_engine::{
    coords::Section,
    terrain::{
        Generator,
        dimensions::{Catalog, Realm},
    },
    world::VOLUME,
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
            _ => None,
        })
    })
    .unwrap_or(0)
}
