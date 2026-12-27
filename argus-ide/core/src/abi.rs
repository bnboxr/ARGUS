//! Pointers and lengths follow the contract in include/argus_core.h.
use super::{
    document::Doc,
    geometry::{self, Lane, R},
    schedule::{self, State},
};
use argus_particles::{Field, View, Voice, SEED};
use std::panic::{catch_unwind, AssertUnwindSafe};

fn guarded(f: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(-2)
}
unsafe fn string<'a>(input: *const u8, len: usize) -> Option<&'a str> {
    if len == 0 {
        return Some("");
    }
    if input.is_null() || len > 5_000_000 {
        return None;
    }
    std::str::from_utf8(std::slice::from_raw_parts(input, len))
        .ok()
        .filter(|s| !s.contains('\0'))
}
#[no_mangle]
pub extern "C" fn argus_abi_version() -> u32 {
    1
}
#[no_mangle]
pub unsafe extern "C" fn argus_doc_new(input: *const u8, len: usize) -> *mut Doc {
    catch_unwind(|| {
        let text = string(input, len)?;
        Some(Box::into_raw(Box::new(Doc::from(
            String::new(),
            Some(text.to_string()),
        ))))
    })
    .ok()
    .flatten()
    .unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub unsafe extern "C" fn argus_doc_free(d: *mut Doc) {
    if !d.is_null() {
        drop(Box::from_raw(d))
    }
}
#[no_mangle]
pub unsafe extern "C" fn argus_doc_edit(
    d: *mut Doc,
    start: usize,
    end: usize,
    insert: *const u8,
    len: usize,
) -> i32 {
    guarded(|| {
        let (Some(d), Some(text)) = (d.as_mut(), string(insert, len)) else {
            return -1;
        };
        if d.text.get(start..end).is_none() || d.text.len().saturating_add(len) > 5_000_000 {
            return -1;
        }
        d.go(start, false);
        d.go(end, true);
        d.edit(text, 0);
        0
    })
}
#[no_mangle]
pub unsafe extern "C" fn argus_doc_history(d: *mut Doc, redo: i32) -> i32 {
    guarded(|| {
        if let Some(d) = d.as_mut() {
            d.undo(redo != 0);
            0
        } else {
            -1
        }
    })
}
#[no_mangle]
pub unsafe extern "C" fn argus_doc_read(d: *const Doc, buf: *mut u8, len: usize) -> i32 {
    guarded(|| {
        let Some(d) = d.as_ref() else { return -1 };
        let n = d.text.len();
        if !buf.is_null() && len >= n {
            std::ptr::copy_nonoverlapping(d.text.as_ptr(), buf, n)
        }
        n as i32
    })
}
#[no_mangle]
pub unsafe extern "C" fn argus_ready(states: *const State, len: usize) -> i32 {
    if states.is_null() || len == 0 || len > schedule::MAX_AGENTS {
        return -1;
    }
    guarded(|| {
        schedule::ready(std::slice::from_raw_parts(states, len)).map_or(-1, |mask| mask as i32)
    })
}
#[no_mangle]
pub unsafe extern "C" fn argus_lane(area: R, n: usize, k: usize, out: *mut Lane) -> i32 {
    if out.is_null()
        || k >= n
        || n > schedule::MAX_AGENTS
        || area.2 < 700.
        || area.3 < 350.
        || [area.0, area.1, area.2, area.3]
            .iter()
            .any(|a| !a.is_finite() || a.abs() > 65536.)
    {
        return -1;
    }
    guarded(|| {
        out.write(geometry::layout(area, n, k));
        0
    })
}
#[no_mangle]
pub extern "C" fn argus_mark_new() -> *mut Field {
    catch_unwind(|| Box::into_raw(Box::new(Field::new(SEED)))).unwrap_or(std::ptr::null_mut())
}
#[no_mangle]
pub unsafe extern "C" fn argus_mark_free(f: *mut Field) {
    if !f.is_null() {
        drop(Box::from_raw(f))
    }
}
#[no_mangle]
pub unsafe extern "C" fn argus_mark_draw(
    f: *const Field,
    buf: *mut u8,
    len: usize,
    w: u32,
    h: u32,
    seconds: f32,
    energy: f32,
    reply: i32,
) -> i32 {
    if buf.is_null()
        || f.is_null()
        || !(16..=4096).contains(&w)
        || !(16..=4096).contains(&h)
        || w as usize * h as usize * 4 > len
        || !seconds.is_finite()
        || !energy.is_finite()
    {
        return -1;
    }
    guarded(|| {
        let data = (*f).responding(
            w as usize,
            h as usize,
            seconds,
            View::Mark,
            Voice {
                energy: energy.clamp(0., 1.),
                reply: reply != 0,
                ..Default::default()
            },
        );
        if data.len() > len {
            return -1;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), buf, data.len());
        0
    })
}
