//! Logical component geometry, independent of surface and pixel format.
use std::f64::consts::TAU;
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct R(pub f64, pub f64, pub f64, pub f64);
#[derive(Copy, Clone)]
#[repr(C)]
pub struct Lane {
    pub worker: R,
    pub file: R,
    pub sign: f64,
    pub angle: f64,
}
pub fn layout(area: R, n: usize, k: usize) -> Lane {
    let R(x, y, w, h) = area;
    let side = k % 2;
    let count = (n + 1 - side) / 2;
    let nrows = n.div_ceil(2).max(1);
    let pitch = ((h - 16.) / nrows as f64).min(216.);
    let height = (pitch - 13.).clamp(23., 107.);
    let spread = if count == 1 {
        0.
    } else {
        ((h - 18.) / count as f64).min(220.)
    };
    let d = (k as f64 / 2.).floor() - (count - 1) as f64 / 2.;
    let by = y + h * 0.5;
    let yy = by + spread * d;
    let sign = if side == 0 { -1. } else { 1. };
    let hinge = x + w * 0.5;
    let outer = w * 0.5 - 15.;
    let ww = (w * 0.151).min(173.);
    let fw = (w * 0.144).min(176.);
    let l = w * 0.153;
    let ax = hinge + sign * (l + ww * 0.5);
    let bx = hinge + sign * (outer - fw * 0.5);
    let margin =
        (h * 0.5 - (count - 1) as f64 * 0.5 * spread - height.min(85.) * 0.5 - 2.).clamp(0., 25.);
    let fy = yy
        + if count > 1 {
            (d * spread * 0.155).clamp(-margin, margin)
        } else {
            (height * 0.22).min(23.)
        };
    let fh = height.min(85.);
    Lane {
        worker: R(ax - ww * 0.5, yy - height * 0.5, ww, height),
        file: R(bx - fw * 0.5, fy - fh * 0.5, fw, fh),
        sign,
        angle: (yy - by) / h * 1.79,
    }
}
pub fn knot(id: usize) -> Vec<u8> {
    let n = 144;
    let mut px = vec![0u8; n * n * 4];
    let mut depth = vec![-10.; n * n];
    let (a, b) = match id % 6 {
        0 => (2., 3.),
        1 => (3., 4.),
        2 => (2., 5.),
        3 => (3., 5.),
        4 => (1., 3.),
        _ => (4., 5.),
    };
    let phase = id as f64 * 1.231;
    let (ca, sa) = (phase.cos(), phase.sin());
    for j in 0..960 {
        let u = j as f64 * TAU / 960.;
        let r = 0.68 + 0.256 * (b * u).cos();
        let (x, y, z) = (r * (a * u).cos(), r * (a * u).sin(), 0.328 * (b * u).sin());
        let v = y * 0.84 + z * 0.543;
        let z = z * 0.84 - y * 0.543;
        let (x, y) = ((ca * x - sa * v) * 64. + 72., (sa * x + ca * v) * 64. + 72.);
        let rad = if id % 3 == 0 { 9. } else { 7.5 };
        for yy in (y - rad).floor().max(0.) as usize..=((y + rad) as usize).min(n - 1) {
            for xx in (x - rad).floor().max(0.) as usize..=((x + rad) as usize).min(n - 1) {
                let dx = (xx as f64 + 0.5 - x) / rad;
                let dy = (yy as f64 + 0.5 - y) / rad;
                let v = 1. - dx * dx - dy * dy;
                if v <= 0. {
                    continue;
                }
                let nz = v.sqrt();
                let d = z + nz * rad / 64.;
                let k = xx + n * yy;
                if depth[k] > d {
                    continue;
                }
                depth[k] = d;
                let amount = (-0.34 * dx - 0.64 * dy + 0.69 * nz).max(0.);
                let spec = (-0.22 * dx - 0.4 * dy + 0.89 * nz).max(0.).powi(10);
                let shade = (53. + 121. * amount + 86. * spec + 42. * z + 58. * (1. - nz).powi(2))
                    .clamp(23., 255.) as u8;
                px[4 * k..4 * k + 4].copy_from_slice(&[shade, shade, shade, 255]);
            }
        }
    }
    px
}
