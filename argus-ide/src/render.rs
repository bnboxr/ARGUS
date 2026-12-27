//! Native draw operations. Window, input and clipboard live in the platform adapter.
use std::ffi::{c_char, CString};
unsafe extern "C" {
    fn arg_route(x: f64, y: f64, u: f64, v: f64, strong: i32, pulse: f64);
    fn arg_effects(style: i32);
    fn arg_panel(x: f64, y: f64, w: f64, h: f64, r: f64, kind: i32, wave: i32);
    fn arg_rect(x: f64, y: f64, w: f64, h: f64, r: f64, col: u32, alpha: f64, stroke: f64);
    fn arg_line(x: f64, y: f64, x2: f64, y2: f64, col: u32, a: f64, sw: f64);
    fn arg_text(
        x: f64,
        y: f64,
        s: *const c_char,
        size: f64,
        style: i32,
        col: u32,
        limit: f64,
    ) -> f64;
    fn arg_clip(x: f64, y: f64, w: f64, h: f64);
    fn arg_pop();
    fn arg_rgba(x: f64, y: f64, w: f64, h: f64, src: *const u8, iw: i32, ih: i32);
}
pub fn effects(style: u8) {
    unsafe { arg_effects(style.min(2) as i32) }
}
fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "�")).unwrap()
}
#[derive(Copy, Clone, Debug, Default)]
pub struct R(pub f64, pub f64, pub f64, pub f64);
impl R {
    pub fn has(self, x: f64, y: f64) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    pub fn panel(self, r: f64, kind: i32) {
        unsafe { arg_panel(self.0, self.1, self.2, self.3, r, kind, 0) }
    }
    pub fn glass(self, r: f64, kind: i32, wave: i32) {
        unsafe { arg_panel(self.0, self.1, self.2, self.3, r, kind, wave) }
    }
    pub fn fill(self, r: f64, c: u32, a: f64) {
        unsafe { arg_rect(self.0, self.1, self.2, self.3, r, c, a, 0.) }
    }
    pub fn edge(self, r: f64, c: u32, a: f64) {
        unsafe { arg_rect(self.0, self.1, self.2, self.3, r, c, a, 1.) }
    }
    pub fn clip(self) {
        unsafe { arg_clip(self.0, self.1, self.2, self.3) }
    }
    pub fn rgba(self, v: &[u8], w: usize, h: usize) {
        if v.len() == w * h * 4 {
            unsafe {
                arg_rgba(
                    self.0,
                    self.1,
                    self.2,
                    self.3,
                    v.as_ptr(),
                    w as i32,
                    h as i32,
                )
            }
        }
    }
}
pub fn pop() {
    unsafe { arg_pop() }
}
pub fn line(x: f64, y: f64, xx: f64, yy: f64, c: u32, a: f64, sw: f64) {
    unsafe { arg_line(x, y, xx, yy, c, a, sw) }
}
pub fn label(x: f64, y: f64, s: &str, size: f64, style: i32, c: u32, limit: f64) {
    if limit > 0. {
        unsafe {
            arg_text(x, y, cs(s).as_ptr(), size, style, c, limit);
        }
    }
}
pub fn width(s: &str, size: f64, style: i32) -> f64 {
    unsafe { arg_text(0., 0., cs(s).as_ptr(), size, style, 0, -1.) }
}

pub fn route(from: (f64, f64), to: (f64, f64), strong: bool, travel: Option<f64>) {
    unsafe {
        arg_route(
            from.0,
            from.1,
            to.0,
            to.1,
            strong as i32,
            travel.unwrap_or(-1.),
        )
    }
}

/// A desk borrows its strings from the owning Rust frame. The native
/// component returns screen rectangles using the very same projection.
#[repr(C)]
pub struct Station {
    path: *const c_char,
    status: *const c_char,
    code: *const c_char,
    pub number: i32,
    pub flags: i32,
    pub depends: i32,
    pub peers: u32,
    pub pulse: f64,
    pub desk: [f64; 4],
    pub file: [f64; 4],
}
pub struct StationView {
    pub path: String,
    pub status: String,
    pub code: String,
    pub number: usize,
    pub flags: i32,
    pub depends: usize,
    pub peers: u32,
    pub pulse: f64,
}
unsafe extern "C" {
    fn arg_studio_release();
    fn arg_round_table(
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        desks: *mut Station,
        n: usize,
        seconds: f64,
        options: i32,
        angle: f64,
    ) -> i32;
}
pub fn studio(
    r: R,
    views: &[StationView],
    t: f64,
    eco: bool,
    still: bool,
    closeup: bool,
    angle: f64,
) -> Vec<(R, R)> {
    let strings = views
        .iter()
        .map(|a| (cs(&a.path), cs(&a.status), cs(&a.code)))
        .collect::<Vec<_>>();
    let mut list = views
        .iter()
        .zip(&strings)
        .map(|(v, s)| Station {
            path: s.0.as_ptr(),
            status: s.1.as_ptr(),
            code: s.2.as_ptr(),
            number: v.number as i32,
            flags: v.flags,
            depends: v.depends as i32,
            peers: v.peers,
            pulse: v.pulse,
            desk: [0.; 4],
            file: [0.; 4],
        })
        .collect::<Vec<_>>();
    let convert = |v: [f64; 4]| R(v[0], v[1], v[2], v[3]);
    // No retained pointers. Strings and geometry live until this call returns.
    if unsafe {
        arg_round_table(
            r.0,
            r.1,
            r.2,
            r.3,
            list.as_mut_ptr(),
            list.len(),
            t.max(0.),
            8 + eco as i32 + 2 * still as i32 + 4 * closeup as i32,
            angle,
        )
    } != 0
    {
        return Vec::new();
    }
    list.into_iter()
        .map(|s| (convert(s.desk), convert(s.file)))
        .collect()
}

pub(crate) fn release_studio() {
    unsafe { arg_studio_release() }
}
