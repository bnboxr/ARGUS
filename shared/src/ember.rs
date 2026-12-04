//! The EMBER boot screen: the ARGUS OS V30 REV22 theme, drawn by code.
//!
//! The owner's package (`design/argus-os-v30-SLIM-REV22/`) ships that look as a
//! GRUB2 theme, whose whole surface is one `background.png` blitted behind the
//! menu. That is exactly what this product cannot do — the frame, its glow, the
//! `A` mark, the header, the rows and the footer here are computed and painted
//! by this module, pixel by pixel, and no image file is read.
//!
//! Geometry and colour come from two places and are not invented:
//!
//! * the menu block of `theme.txt` (`left 24% / top 33% / width 52%`,
//!   `item_height 42`, `item_spacing 9`, `icon 25x25`, `item_icon_space 15`,
//!   `item_color #e6d9cc`, `selected_item_color #fff1dc`, `desktop #050505`),
//!   which is applied literally below;
//! * `GRUB-PREVIEW.png` at 1920x1080, sampled for everything the theme file does
//!   not state: the two chamfered frames, the header band and its hatched
//!   divider, the footer rule and the glow. Every constant says which.
//!
//! Three decisions worth knowing:
//!
//! 1. **The glow is analytic, not baked.** The halo around the outer frame is a
//!    signed-distance falloff evaluated per pixel, weighted toward the two hot
//!    corners. There is no blur buffer, so nothing is allocated and nothing has
//!    to be computed twice.
//! 2. **The `A` is a polygon.** Two stacked chevrons plus a slit, in normalised
//!    coordinates, so the same six numbers draw the 67x52 mark in the header and
//!    the 25x19 icon in each row.
//! 3. **Text is the atlas** (`crate::paint`), in three monospace styles that
//!    match the theme's `Unifont Regular 16` shape class. The theme names a
//!    bitmap font this loader does not ship, so the atlas carries a monospace
//!    face at the measured cap heights instead.

use crate::bootinfo::FramebufferInfo;
use crate::paint::{approx_sqrt, ceil_i, floor_i, lerp, Atlas, Skip, Surface};

/// The file on the ESP whose *contents* select this screen: `ember`.
pub const THEME_WORD: &str = "ember";

/// The one canvas this screen is drawn for, as at 1920x1080 in the reference.
const CANVAS_W: u32 = 1920;
const CANVAS_H: u32 = 1080;

/// Pixels in that canvas.
const CANVAS_PIXELS: usize = CANVAS_W as usize * CANVAS_H as usize;

/// Where the screen is composed before it reaches the framebuffer.
///
/// The picture is ~2 M pixels and most of them are blended, so writing each one
/// to the framebuffer costs a device access per pixel; composing in RAM and
/// writing one run per row costs 1080. The bytes are the same either way — this
/// buffer holds the encoded pixel the framebuffer would have received.
static mut CANVAS: [u32; CANVAS_PIXELS] = [0; CANVAS_PIXELS];

// ---- colour tokens ---------------------------------------------------------
/// `desktop-color` from theme.txt.
const DESKTOP: u32 = 0x08_08_08;
/// The outer frame's own line, where no glow reaches it (sampled 1762,540).
const FRAME_LINE: u32 = 0x55_37_29;
/// The glow's colour: the brightest pixel on the frame (sampled 300,251).
const FRAME_HOT: u32 = 0xFF_7D_00;
/// The frame's line where the glow is at full strength.
const FRAME_HOT_LINE: u32 = 0xF0_DC_C0;
/// The glow's colour at full strength: the reference's halo saturates to a warm
/// white on the line itself and is pure orange further out (sampled 600,164
/// against 500,180).
const FRAME_HOT_CORE: u32 = 0xFF_E2_BE;
/// The inner panel's outline (sampled 206,500).
const PANEL_LINE: u32 = 0x7E_3C_0D;
/// The panel's outline where the header lights it (sampled 300,202).
const PANEL_LINE_HOT: u32 = 0xD9_6A_0F;
/// The header's divider and the footer's rule (sampled 400,811).
const DIVIDER: u32 = 0x5C_2D_0E;
/// The footer's rule is brighter than the header's divider (sampled 400,811).
const FOOTER_RULE: u32 = 0x7E_39_0C;
/// An unselected row's outline (sampled 461,412).
const ROW_EDGE: u32 = 0x4A_26_07;
/// The selected row's outline (sampled 700,356).
const ROW_EDGE_SELECTED: u32 = 0xC8_69_0F;
/// The selected row's fill (sampled 700,375).
const ROW_FILL_SELECTED: u32 = 0x18_0F_09;
/// The header band's fill, top and bottom (sampled 450,215 and 450,268).
const BAND_TOP: u32 = 0x20_13_09;
const BAND_BOTTOM: u32 = 0x08_06_06;
/// The `A` mark and the slashes (sampled 300,251).
const MARK: u32 = 0xFF_7D_00;
/// A row icon that is not the selected one (sampled 478,425).
const MARK_DIM: u32 = 0xB4_54_0A;
/// theme.txt `item_color`.
const TEXT_ROW: u32 = 0xE6_D9_CC;
/// theme.txt `selected_item_color`.
const TEXT_ROW_SELECTED: u32 = 0xFF_F1_DC;
/// The header wordmark (sampled 350,230).
const TEXT_HEAD: u32 = 0xE9_E4_DE;
/// The header's right-hand label (sampled 1420,234).
const TEXT_LABEL: u32 = 0xC9_BE_B2;
/// The footer's sentence (sampled 420,840).
const TEXT_DIM: u32 = 0x9C_92_89;

// ---- atlas styles ----------------------------------------------------------
const MONO_HEAD: usize = 7;
const MONO_LABEL: usize = 8;
const MONO_ROW: usize = 9;

// ---- geometry (reference pixels at 1920x1080) ------------------------------
/// Outer frame: 160..1762 by 164..917, corners cut by 49 px.
const OUTER: Frame = Frame {
    x0: 160.5,
    y0: 164.5,
    x1: 1762.5,
    y1: 918.5,
    chamfer: 49.0,
};
/// Inner panel: 206..1724 by 201..882, corners cut by 30 px.
const PANEL: Frame = Frame {
    x0: 207.0,
    y0: 202.0,
    x1: 1724.0,
    y1: 885.0,
    chamfer: 30.0,
};
/// The header band: the panel's top edge down to the divider, ending in a cut
/// at x 700..742 (reference: the band's right edge is a 45 degree cut).
const BAND_TOP_Y: f64 = 202.0;
const DIVIDER_Y: f64 = 274.0;
const BAND_RIGHT: f64 = 700.0;
const BAND_CUT: f64 = 42.0;
/// The divider runs to 1690 and then bends down to meet the panel's right edge.
const DIVIDER_END: f64 = 1690.0;
const DIVIDER_BEND: f64 = 22.0;
/// The footer's rule, and the same bend on its right end.
const FOOTER_RULE_Y: f64 = 811.0;
const FOOTER_RULE_X0: f64 = 248.0;
const FOOTER_RULE_END: f64 = 1685.0;
/// The menu, from theme.txt: left 24%, top 33%, width 52%, height 40% of 1920x1080,
/// item height 42, item spacing 9.
const MENU_X: i32 = 460; // 24% of 1920 = 460.8
const MENU_Y: i32 = 356; // 33% of 1080 = 356.4
const MENU_W: i32 = 998; // 52% of 1920 = 998.4
const ITEM_H: i32 = 42;
const ITEM_PITCH: i32 = 51; // item_height 42 + item_spacing 9
const ITEM_PAD: i32 = 10;
const ICON_W: i32 = 25; // theme.txt icon_width
const ICON_H: i32 = 19; // the mark's own 67:52 aspect, 25 wide
const ICON_SPACE: i32 = 15; // theme.txt item_icon_space
const ROW_RADIUS: f64 = 4.0;
/// The header's `A`: 67x52 at (256,219).
const HEAD_MARK_X: f64 = 256.0;
const HEAD_MARK_Y: f64 = 219.0;
const HEAD_MARK_W: f64 = 67.0;
const HEAD_MARK_H: f64 = 52.0;

/// A rectangle whose four corners are cut at 45 degrees.
#[derive(Clone, Copy)]
struct Frame {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    chamfer: f64,
}

impl Frame {
    /// Signed distance from a point to the chamfered rectangle: negative inside.
    ///
    /// A chamfered rectangle is convex, so the exact distance to its boundary is
    /// the largest of the distances to its eight edges' supporting half-planes.
    fn sdf(&self, px: f64, py: f64) -> f64 {
        let c = self.chamfer;
        // Edge start points, in order, with their outward normals.
        let edges = [
            (self.x0 + c, self.y0, 0.0, -1.0),
            (self.x1 - c, self.y0, 0.0, -1.0),
            (self.x1, self.y0 + c, 1.0, 0.0),
            (self.x1, self.y1 - c, 1.0, 0.0),
            (self.x1 - c, self.y1, 0.0, 1.0),
            (self.x0 + c, self.y1, 0.0, 1.0),
            (self.x0, self.y1 - c, -1.0, 0.0),
            (self.x0, self.y0 + c, -1.0, 0.0),
        ];
        let mut best = -1.0e9f64;
        for (ax, ay, nx, ny) in edges {
            let d = nx * (px - ax) + ny * (py - ay);
            if d > best {
                best = d;
            }
        }
        // The four diagonals.
        let k = core::f64::consts::FRAC_1_SQRT_2;
        let diagonals = [
            (self.x0 + c, self.y0, -k, -k),
            (self.x1 - c, self.y0, k, -k),
            (self.x1, self.y1 - c, k, k),
            (self.x0 + c, self.y1, -k, k),
        ];
        for (ax, ay, nx, ny) in diagonals {
            let d = nx * (px - ax) + ny * (py - ay);
            if d > best {
                best = d;
            }
        }
        best
    }

    /// Draw the outline: a core line plus the hot glow around it.
    fn draw(&self, surface: &Surface, line: u32, hot: u32, weight: impl Fn(f64, f64) -> f64) {
        let x0 = floor_i(self.x0 - 1.0);
        let x1 = ceil_i(self.x1 + 1.0);
        let y0 = floor_i(self.y0 - 1.0);
        let y1 = ceil_i(self.y1 + 1.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let d = self.sdf(px, py).abs();
                if d > 1.2 {
                    continue;
                }
                // The line is the base colour until the glow is strong, and
                // then goes white-hot over a short run: the reference is
                // (232,211,180) at 600,164 and already (98,69,53) at 900,164.
                let w = weight(px, py);
                let t = ((w - 0.12) / 0.40).clamp(0.0, 1.0);
                let colour = lerp(line, hot, t);
                let coverage = (1.3 - d).clamp(0.0, 1.0);
                surface.blend(x as u32, y as u32, colour, (coverage * 255.0) as u32);
            }
        }
    }
}

/// How hot the glow is at a point: two lobes, one at each lit corner.
///
/// The reference lights the frame at its top-left and bottom-right corners and
/// lets the glow run along the edges away from them (sampled: the top edge is
/// bright to x≈900 and gone by x≈1200; the bottom edge the same, mirrored).
fn corner_weight(x: f64, y: f64) -> f64 {
    // Each lobe is an ellipse: the reference lets the light run far along the
    // edges (the top edge is lit to x≈1000) and much less far across them.
    let lobe = |cx: f64, cy: f64, rx: f64, ry: f64| -> f64 {
        let dx = (x - cx) / rx;
        let dy = (y - cy) / ry;
        let t = 1.0 / (1.0 + dx * dx + dy * dy);
        t * t * t
    };
    let a = lobe(190.0, 180.0, 700.0, 320.0);
    let b = lobe(1730.0, 900.0, 700.0, 320.0);
    if a > b {
        a
    } else {
        b
    }
}

/// The falloff of the halo with distance from the frame, with no `exp` in `core`.
///
/// Two terms: a tight core that saturates on the line itself, and a wide, faint
/// wash that is the ambient warmth inside the frame.
fn halo(d: f64) -> f64 {
    let core = 1.0 / (1.0 + (d / 30.0) * (d / 30.0));
    let wash = 1.0 / (1.0 + (d / 120.0) * (d / 120.0));
    core * core * 320.0 + wash * wash * 26.0
}

/// Distance from a point to a segment, for the thin rules.
fn seg_distance(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64) -> f64 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len2 = vx * vx + vy * vy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0)
    };
    let dx = wx - vx * t;
    let dy = wy - vy * t;
    crate::paint::approx_sqrt(dx * dx + dy * dy)
}

/// One thin segment with a one-pixel analytic edge.
fn segment(surface: &Surface, x0: f64, y0: f64, x1: f64, y1: f64, rgb: u32) {
    // The reference's rules are two pixels of solid colour, so the coverage has
    // to reach 1 at half a pixel either side of the centre line.
    const HALF_WIDTH: f64 = 1.6;
    let bx0 = floor_i(x0.min(x1) - 2.0);
    let bx1 = ceil_i(x0.max(x1) + 2.0);
    let by0 = floor_i(y0.min(y1) - 2.0);
    let by1 = ceil_i(y0.max(y1) + 2.0);
    for y in by0..=by1 {
        for x in bx0..=bx1 {
            let d = seg_distance(x as f64 + 0.5, y as f64 + 0.5, x0, y0, x1, y1);
            let coverage = (HALF_WIDTH - d).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            surface.blend(x as u32, y as u32, rgb, (coverage * 255.0) as u32);
        }
    }
}

/// Fill a polygon, antialiased by 4x4 supersampling.
///
/// The `A` is concave (its counter is part of the outline) and the slashes are
/// skewed bars, so this is a general even-odd fill rather than a triangle one.
fn polygon(surface: &Surface, points: &[(f64, f64)], rgb: u32) {
    let mut minx = f64::MAX;
    let mut maxx = f64::MIN;
    let mut miny = f64::MAX;
    let mut maxy = f64::MIN;
    for (x, y) in points {
        if *x < minx {
            minx = *x;
        }
        if *x > maxx {
            maxx = *x;
        }
        if *y < miny {
            miny = *y;
        }
        if *y > maxy {
            maxy = *y;
        }
    }
    let x0 = floor_i(minx);
    let x1 = ceil_i(maxx);
    let y0 = floor_i(miny);
    let y1 = ceil_i(maxy);
    const N: i32 = 4;
    let step = 1.0 / N as f64;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let mut inside = 0u32;
            for sy in 0..N {
                for sx in 0..N {
                    let px = x as f64 + (sx as f64 + 0.5) * step;
                    let py = y as f64 + (sy as f64 + 0.5) * step;
                    if point_in_polygon(px, py, points) {
                        inside += 1;
                    }
                }
            }
            if inside == 0 {
                continue;
            }
            let a = (inside * 255) / (N * N) as u32;
            surface.blend(x as u32, y as u32, rgb, a);
        }
    }
}

fn point_in_polygon(px: f64, py: f64, points: &[(f64, f64)]) -> bool {
    let mut inside = false;
    let n = points.len();
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        if (yi > py) != (yj > py) {
            let t = (py - yi) / (yj - yi);
            let x_cross = xi + t * (xj - xi);
            if px < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// The `A` mark: two chevrons with a slit between them, in normalised units.
///
/// Sampled from the reference at 1:1 — the header mark is 67x52 at (256,219) —
/// and expressed as fractions of that box so the row icons scale from the same
/// six numbers.
fn mark(surface: &Surface, x: f64, y: f64, w: f64, h: f64, rgb: u32, seam: u32) {
    let p = |u: f64, v: f64| -> (f64, f64) { (x + u * w, y + v * h) };
    let upper = [
        p(0.507, 0.000),
        p(0.761, 0.000),
        p(0.925, 0.500),
        p(0.701, 0.500),
        p(0.642, 0.250),
        p(0.597, 0.250),
        p(0.418, 0.500),
        p(0.194, 0.500),
    ];
    let lower = [
        p(0.179, 0.615),
        p(0.955, 0.615),
        p(0.985, 0.980),
        p(0.761, 0.980),
        p(0.687, 0.827),
        p(0.358, 0.827),
        p(0.209, 0.980),
        p(0.000, 0.980),
    ];
    polygon(surface, &upper, rgb);
    polygon(surface, &lower, rgb);
    // The slit that separates the left leg from the crossbar in the lower
    // chevron. Two pixels wide at the header's size, so it is drawn at all sizes.
    let slit = [
        p(0.388, 0.615),
        p(0.418, 0.615),
        p(0.343, 0.827),
        p(0.313, 0.827),
    ];
    polygon(surface, &slit, seam);
}

/// A run of parallel slashes: the header's divider hatch and the footer's.
fn hatch(surface: &Surface, x: f64, y_bottom: f64, y_top: f64, count: i32, pitch: f64, lean: f64) {
    let thickness = if y_bottom - y_top > 20.0 { 3.2 } else { 2.4 };
    for k in 0..count {
        let x0 = x + pitch * k as f64;
        let points = [
            (x0, y_bottom),
            (x0 + lean, y_top),
            (x0 + lean + thickness, y_top),
            (x0 + thickness, y_bottom),
        ];
        polygon(surface, &points, MARK);
    }
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

/// How far from the outer frame the glow can still be seen.
///
/// The glow is `halo(d) * w` with `w <= 1`, and `halo(260) = 0.86 < 1`: past
/// this distance no pixel can reach the threshold that would light it, so the
/// halo pass never has to look there. It is also the depth at which the frame's
/// interior stops glowing, so everything this far inside the outline is a fill.
const HALO_REACH: f64 = 260.0;

/// Cube root by Newton iteration: the halo band needs `t^(-1/3)` and `core` has
/// no `powf` or `cbrt`.
fn cbrt(v: f64) -> f64 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut guess = 1.0;
    for _ in 0..40 {
        guess = (2.0 * guess + v / (guess * guess)) / 3.0;
    }
    guess
}

/// The half-open x range on row `py` where the halo can still be seen.
///
/// Every pixel of a row is at least as far from the frame as the row itself is,
/// and the halo falls off with distance, so a pixel can only be lit if its
/// weight is above `1 / halo(d_row)`. The weight is the larger of the two lobes
/// and each lobe is a function of the elliptical distance from its corner, so
/// the pixels that can pass that test are the two ellipses' intersections with
/// the row — a range, returned here.
fn halo_band(py: f64, width: u32) -> (u32, u32) {
    let d_row = if py < OUTER.y0 {
        OUTER.y0 - py
    } else if py > OUTER.y1 {
        py - OUTER.y1
    } else {
        0.0
    };
    let threshold = 1.0 / halo(d_row);
    if threshold >= 1.0 {
        return (0, 0);
    }
    // lobe = (1 / (1 + dx² + dy²))³ > threshold  ⟺  dx² + dy² < threshold^(-1/3) - 1
    let reach = cbrt(1.0 / threshold) - 1.0;
    let mut x0 = f64::MAX;
    let mut x1 = f64::MIN;
    for (cx, cy, rx, ry) in [
        (190.0, 180.0, 700.0, 320.0),
        (1730.0, 900.0, 700.0, 320.0),
    ] {
        let dy = (py - cy) / ry;
        let room = reach - dy * dy;
        if room <= 0.0 {
            continue;
        }
        let dx = approx_sqrt(room);
        let a = cx - dx * rx;
        let b = cx + dx * rx;
        if a < x0 {
            x0 = a;
        }
        if b > x1 {
            x1 = b;
        }
    }
    if x0 > x1 {
        return (0, 0);
    }
    let x0 = floor_i(x0 - 1.0).max(0) as u32;
    let x1 = ceil_i(x1 + 1.0).max(0) as u32;
    (x0.min(width), x1.min(width))
}

/// Desktop, frame and panel: everything that does not move.
fn background(surface: &Surface) {
    // 1. The desktop, plus the frame's halo, in one pass. The row is laid down
    //    as a fill and the halo is computed only in the band where it shows.
    let width = CANVAS_W.min(surface.width);
    let height = CANVAS_H.min(surface.height);
    for y in 0..height {
        surface.row_fill(y, 0, width, DESKTOP);
        let py = y as f64 + 0.5;
        let (band_x0, band_x1) = halo_band(py, width);
        if band_x1 <= band_x0 {
            continue;
        }
        // The interior is more than HALO_REACH from every edge of the frame, so
        // it cannot be lit: the band is two runs — outside the outline and
        // inside it — and never the middle.
        let interior = py > OUTER.y0 + HALO_REACH && py < OUTER.y1 - HALO_REACH;
        let (inner_x0, inner_x1) = if interior {
            (
                ceil_i(OUTER.x0 + HALO_REACH).max(0) as u32,
                floor_i(OUTER.x1 - HALO_REACH).max(0) as u32,
            )
        } else {
            (width, width)
        };
        for (span_x0, span_x1) in [
            (band_x0, band_x1.min(inner_x0)),
            (inner_x1.max(band_x0), band_x1),
        ] {
            for x in span_x0..span_x1 {
                let px = x as f64 + 0.5;
                let w = corner_weight(px, py);
                if w < 0.004 {
                    continue;
                }
                let d = OUTER.sdf(px, py).abs();
                if d > 420.0 {
                    continue;
                }
                let g = halo(d) * w;
                if g <= 1.0 {
                    continue;
                }
                let a = g.min(240.0) as u32;
                surface.blend(x, y, FRAME_HOT, a);
            }
        }
    }

    // 2. The header band: a warm panel between the top edge and the divider,
    //    its right end cut at 45 degrees.
    let band_top = BAND_TOP_Y;
    let band_bottom = DIVIDER_Y;
    let x0 = PANEL.x0;
    let x1 = BAND_RIGHT + BAND_CUT;
    for y in floor_i(band_top)..=ceil_i(band_bottom) {
        for x in floor_i(x0)..=ceil_i(x1) {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            // The cut: the band's right edge slopes from (BAND_RIGHT, top) to
            // (BAND_RIGHT + BAND_CUT, bottom).
            let t = ((py - band_top) / (band_bottom - band_top)).clamp(0.0, 1.0);
            let edge = BAND_RIGHT + BAND_CUT * t;
            if px > edge || px < x0 || py < band_top || py > band_bottom {
                continue;
            }
            let colour = lerp(BAND_TOP, BAND_BOTTOM, t);
            surface.blend(x as u32, y as u32, colour, 255);
        }
    }

    // 3. The panel's outline. It is not a rectangle: the header band stands on
    //    top of it, so the path climbs the left edge, runs along the band's top
    //    edge and down its cut, then along the divider to the right edge.
    let path = [
        (PANEL.x0, 240.0),
        (245.0, BAND_TOP_Y),
        (BAND_RIGHT, BAND_TOP_Y),
        (BAND_RIGHT + BAND_CUT, DIVIDER_Y),
        (DIVIDER_END, DIVIDER_Y),
        (PANEL.x1, DIVIDER_Y + DIVIDER_BEND),
        (PANEL.x1, 855.0),
        (1694.0, PANEL.y1),
        (236.0, PANEL.y1),
        (PANEL.x0, 852.0),
        (PANEL.x0, 240.0),
    ];
    for pair in path.windows(2) {
        segment(surface, pair[0].0, pair[0].1, pair[1].0, pair[1].1, PANEL_LINE);
    }
    // The band's top edge and its corner are the part of the outline the header
    // lights: bright at the corner, fading to the panel's own colour by x 760.
    for x in 206..=BAND_RIGHT as i32 {
        let t = ((x as f64 - 206.0) / 554.0).clamp(0.0, 1.0);
        let colour = lerp(PANEL_LINE_HOT, PANEL_LINE, t);
        surface.blend(x as u32, BAND_TOP_Y as u32, colour, 255);
        surface.blend(x as u32, BAND_TOP_Y as u32 + 1, colour, 200);
    }
    for y in 202..=240 {
        let t = ((y as f64 - 202.0) / 38.0).clamp(0.0, 1.0);
        let colour = lerp(PANEL_LINE_HOT, PANEL_LINE, t);
        let x = (245.0 - (y as f64 - 202.0) * 1.05) as u32;
        surface.blend(x, y as u32, colour, 255);
        surface.blend(x + 1, y as u32, colour, 200);
    }

    // 4. The outer frame: the one line on the screen with a halo around it.
    OUTER.draw(surface, FRAME_LINE, FRAME_HOT_LINE, corner_weight);
}

/// The header's divider and the footer's rule.
fn rules(surface: &Surface) {
    // The header band's cut: from the top edge down to the divider.
    segment(
        surface,
        BAND_RIGHT,
        BAND_TOP_Y,
        BAND_RIGHT + BAND_CUT,
        DIVIDER_Y,
        PANEL_LINE,
    );
    // The divider from the panel's left edge to the band's cut.
    segment(surface, PANEL.x0, DIVIDER_Y, BAND_RIGHT + BAND_CUT, DIVIDER_Y, PANEL_LINE);
    // The footer's rule, with the same bend on its right end.
    segment(
        surface,
        FOOTER_RULE_X0,
        FOOTER_RULE_Y,
        FOOTER_RULE_END,
        FOOTER_RULE_Y,
        FOOTER_RULE,
    );
    segment(
        surface,
        FOOTER_RULE_END,
        FOOTER_RULE_Y,
        PANEL.x1,
        FOOTER_RULE_Y + 29.0,
        FOOTER_RULE,
    );
}

/// The three menu rows: outline, fill when selected, icon and label.
fn rows(surface: &Surface, atlas: &Atlas) {
    const LABELS: [&str; 3] = [
        "ARGUS OS (default)",
        "Advanced options for ARGUS OS",
        "System setup (UEFI)",
    ];
    for (index, label) in LABELS.iter().enumerate() {
        let top = MENU_Y + ITEM_PITCH * index as i32;
        let bottom = top + ITEM_H - 1;
        let left = MENU_X;
        let right = MENU_X + MENU_W - 1;
        if index == 0 {
            surface.rounded_rect(left, top, right, bottom, ROW_RADIUS, ROW_FILL_SELECTED);
            surface.rounded_rect_border(
                left,
                top,
                right,
                bottom,
                ROW_RADIUS,
                2.0,
                ROW_EDGE_SELECTED,
            );
        } else {
            surface.rounded_rect_border(left, top, right, bottom, ROW_RADIUS, 1.4, ROW_EDGE);
        }

        // Icon box: item_padding in, then icon_width, then item_icon_space.
        let icon_x = (left + ITEM_PAD) as f64;
        let icon_y = (top + (ITEM_H - ICON_H) / 2) as f64;
        let ink = if index == 0 { MARK } else { MARK_DIM };
        mark(
            surface,
            icon_x,
            icon_y,
            ICON_W as f64,
            ICON_H as f64,
            ink,
            ROW_FILL_SELECTED,
        );

        let text_x = left + ITEM_PAD + ICON_W + ICON_SPACE;
        let colour = if index == 0 {
            TEXT_ROW_SELECTED
        } else {
            TEXT_ROW
        };
        surface.text(atlas, MONO_ROW, text_x, top + 26, label, colour);
    }
}

/// Header: the mark, the wordmark, the hatched divider and the right-hand label.
fn header(surface: &Surface, atlas: &Atlas) {
    mark(
        surface,
        HEAD_MARK_X,
        HEAD_MARK_Y,
        HEAD_MARK_W,
        HEAD_MARK_H,
        MARK,
        BAND_TOP,
    );
    surface.text(atlas, MONO_HEAD, 345, 243, "ARGUS", TEXT_HEAD);
    // The hatched divider: nine slashes, 24 px tall, 14 px apart (sampled
    // 543..669 by 231..255).
    hatch(surface, 543.0, 255.0, 231.0, 9, 14.0, 6.0);

    // The right-hand label names this screen for what it is. The reference says
    // "GRUB BOOT MENU"; this is not GRUB and does not claim to be.
    let width = surface.text(atlas, MONO_LABEL, 1405, 241, "ARGUS BOOT MENU", TEXT_LABEL);
    let slash_x = (1405 + width + 34) as f64;
    for k in 0..2 {
        let x = slash_x + 10.0 * k as f64;
        let points = [(x, 248.0), (x + 6.0, 228.0), (x + 9.6, 228.0), (x + 3.6, 248.0)];
        polygon(surface, &points, MARK);
    }
}

/// Footer: the sentence, its accent and the hatch on the right.
fn footer(surface: &Surface, atlas: &Atlas) {
    surface.text(atlas, MONO_LABEL, 267, 848, "ARGUS", TEXT_HEAD);
    for k in 0..2 {
        let x = 354.0 + 10.0 * k as f64;
        let points = [(x, 851.0), (x + 6.0, 833.0), (x + 9.6, 833.0), (x + 3.6, 851.0)];
        polygon(surface, &points, MARK);
    }
    surface.text(
        atlas,
        MONO_ROW,
        398,
        845,
        "boot sequence ready",
        TEXT_DIM,
    );
    hatch(surface, 1574.0, 850.0, 834.0, 6, 15.0, 4.0);
}

/// Draw the EMBER screen into `fb`.
pub fn paint(fb: FramebufferInfo) -> Result<(), Skip> {
    if fb.width != CANVAS_W || fb.height != CANVAS_H {
        return Err(Skip::NotMeasuredMode);
    }
    // SAFETY: the loader paints one screen at a time on one thread, and the
    // borrow ends when `paint` returns — nothing else refers to `CANVAS`.
    let canvas = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(CANVAS) as *mut u32,
            CANVAS_PIXELS,
        )
    };
    let surface = Surface::buffered(fb, canvas)?;
    let Some(atlas) = Atlas::parse() else {
        return Err(Skip::AtlasUnusable);
    };
    background(&surface);
    rules(&surface);
    header(&surface, &atlas);
    rows(&surface, &atlas);
    footer(&surface, &atlas);
    // The screen is composed; this is the only place it reaches the
    // framebuffer, one run of 1920 pixels per row.
    surface.flush();
    Ok(())
}
