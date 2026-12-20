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
//!   `item_color #e6d9cc`, `selected_item_color #fff1dc`, `desktop #080808`),
//!   which is applied literally below — except the desktop, where `theme.txt`
//!   asks for a darker value than the `#080808` measured on the reference
//!   capture; the drawn value wins;
//! * `GRUB-PREVIEW.png` at 1920x1080, sampled for everything the theme file does
//!   not state: the two chamfered frames, the header band and its hatched
//!   divider, the footer rule and the glow. Every constant says which.
//!
//! **The screen is not tied to 1920x1080.** Every length below is written in
//! reference pixels — the canvas the theme was measured on — and [`Geo`] carries
//! the real canvas and the factor `s = min(W / 1920, H / 1080)` that turns one
//! into the other, exactly as `design/ember-scaling-amendment.md` states. The
//! theme's percentages are recomputed from the real canvas; the 8x16 font is
//! never scaled, only re-centred in its row; and a canvas too small to carry the
//! layout draws no menu at all, leaving the plain boot log on screen.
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

/// Where the real countdown stands, as the screen shows it.
///
/// It is always the state of the UEFI timer that will launch the default entry:
/// `Running(secs)` while it is armed for that many more whole seconds, and
/// `Stopped` once a key has stopped it. Nothing displays a number that is not
/// this value.
#[derive(Clone, Copy, PartialEq)]
pub enum Countdown {
    Running(u32),
    Stopped,
}

/// The live parts of the boot menu: the entries the loader really offers,
/// which one is selected, and the countdown. Everything else on the screen is
/// the theme, fixed by geometry.
#[derive(Clone, Copy)]
pub struct MenuState<'a> {
    pub labels: &'a [&'a str],
    pub selected: usize,
    pub countdown: Countdown,
}

/// The canvas the theme was measured on: `GRUB-PREVIEW.png`, 1920x1080.
const REF_W: u32 = 1920;
const REF_H: u32 = 1080;

/// Pixels in that canvas, and so in the compose buffer below.
const CANVAS_PIXELS: usize = REF_W as usize * REF_H as usize;

/// Where the screen is composed before it reaches the framebuffer.
///
/// The picture is ~2 M pixels and most of them are blended, so writing each one
/// to the framebuffer costs a device access per pixel; composing in RAM and
/// writing one run per row costs 1080. The bytes are the same either way — this
/// buffer holds the encoded pixel the framebuffer would have received. It is
/// sized for the reference canvas, which is the largest mode the menu is drawn
/// for; a bigger framebuffer composes straight into it instead
/// (`Surface::buffered` falls back), so nothing here limits the resolution.
static mut CANVAS: [u32; CANVAS_PIXELS] = [0; CANVAS_PIXELS];

/// What the desktop and the frame's halo look like behind the live menu box,
/// as [`paint`] left them.
///
/// Nothing else the screen draws reaches into the menu box: the header band,
/// the rules and the footer all sit outside it, and the rows and status lines
/// are redrawn on every [`update`]. So the background under the box is the same
/// every time and does not have to be recomputed per key — under TCG that
/// per-pixel halo evaluation was 85% of an [`update`].
const BG_CACHE_W: usize = 1024;
const BG_CACHE_H: usize = 448;
static mut BG_CACHE: [u32; BG_CACHE_W * BG_CACHE_H] = [0; BG_CACHE_W * BG_CACHE_H];
/// The canvas geometry the cache holds: `(width, x0, y0, x1, y1)`.
static mut BG_CACHED: Option<(u32, u32, u32, u32, u32)> = None;

/// The composed canvas, as paint and update both see it.
///
/// # Safety
/// One screen at a time on one thread, as for `CANVAS` itself.
unsafe fn canvas_slice() -> &'static mut [u32] {
    core::slice::from_raw_parts_mut(core::ptr::addr_of_mut!(CANVAS) as *mut u32, CANVAS_PIXELS)
}

/// Save the pixels under the live menu box from the composed canvas.
fn remember_background(g: &Geo, surface: &Surface) {
    let (x0, y0, x1, y1) = live_rect(g, surface);
    // SAFETY: one screen at a time on one thread, as for `CANVAS`.
    unsafe {
        BG_CACHED = None;
        let w = (x1 - x0) as usize;
        let h = (y1 - y0) as usize;
        if !surface.is_buffered() || w == 0 || h == 0 || w > BG_CACHE_W || h > BG_CACHE_H {
            return;
        }
        let canvas = canvas_slice();
        let stride = surface.width as usize;
        let cache = core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(BG_CACHE) as *mut u32,
            BG_CACHE_W * BG_CACHE_H,
        );
        for row in 0..h {
            let src = &canvas[(y0 as usize + row) * stride + x0 as usize..][..w];
            cache[row * BG_CACHE_W..][..w].copy_from_slice(src);
        }
        BG_CACHED = Some((surface.width, x0, y0, x1, y1));
    }
}

/// Put the saved background back under the live menu box. False when this
/// canvas has no saved background, in which case the caller recomputes it.
fn restore_cached_background(surface: &Surface, rect: (u32, u32, u32, u32)) -> bool {
    let (x0, y0, x1, y1) = rect;
    // SAFETY: as in `remember_background`.
    unsafe {
        if !surface.is_buffered() || BG_CACHED != Some((surface.width, x0, y0, x1, y1)) {
            return false;
        }
        let canvas = canvas_slice();
        let w = (x1 - x0) as usize;
        let h = (y1 - y0) as usize;
        let stride = surface.width as usize;
        let cache = core::slice::from_raw_parts(
            core::ptr::addr_of!(BG_CACHE) as *const u32,
            BG_CACHE_W * BG_CACHE_H,
        );
        for row in 0..h {
            let src = &cache[row * BG_CACHE_W..][..w];
            let dst = &mut canvas[(y0 as usize + row) * stride + x0 as usize..][..w];
            dst.copy_from_slice(src);
        }
    }
    true
}

// ---- colour tokens ---------------------------------------------------------
/// The desktop behind everything: `#080808` measured on the reference capture,
/// not the darker `desktop-color` theme.txt asks for (the capture wins).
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

// ---- absolute minimums (amendment §4) --------------------------------------
/// No line or outline may end up thinner than this: below 1 px it cannot be
/// drawn at all.
const MIN_LINE: f64 = 1.0;
/// A row is 16 px of glyph plus 2 x 4 px of padding, and never less.
const MIN_ITEM_H: i32 = 24;
/// Below this an icon stops reading as an icon.
const MIN_ICON: i32 = 12;
/// The text never touches the row's edge.
const MIN_TEXT_PAD: i32 = 6;

/// The height the design is drawn at below which no menu is drawn (§5).
const MIN_DRAWN_H: f64 = 600.0;

/// The 8x16 cell of the theme's font, and the descent inside it: the ink of a
/// capital sits on a baseline 3 px above the cell's bottom. The font is never
/// scaled (amendment §3) — this is the cell that gets placed, whole.
const FONT_H: i32 = 16;
const FONT_DESCENT: i32 = 3;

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
    /// The same rectangle on a canvas scaled by `s`.
    fn scaled(self, s: f64) -> Frame {
        Frame {
            x0: self.x0 * s,
            y0: self.y0 * s,
            x1: self.x1 * s,
            y1: self.y1 * s,
            chamfer: self.chamfer * s,
        }
    }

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
    ///
    /// `half` is half the line's width in pixels — the theme's 2 px contour
    /// scaled, so the same code draws a 2 px line at 1920x1080 and a 1 px one at
    /// 1366x768.
    fn draw(
        &self,
        surface: &Surface,
        line: u32,
        hot: u32,
        half: f64,
        weight: impl Fn(f64, f64) -> f64,
    ) {
        let x0 = floor_i(self.x0 - 1.0);
        let x1 = ceil_i(self.x1 + 1.0);
        let y0 = floor_i(self.y0 - 1.0);
        let y1 = ceil_i(self.y1 + 1.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let d = self.sdf(px, py).abs();
                if d > half + 0.1 {
                    continue;
                }
                // The line is the base colour until the glow is strong, and
                // then goes white-hot over a short run: the reference is
                // (232,211,180) at 600,164 and already (98,69,53) at 900,164.
                let w = weight(px, py);
                let t = ((w - 0.12) / 0.40).clamp(0.0, 1.0);
                let colour = lerp(line, hot, t);
                let coverage = (half + 0.1 - d).clamp(0.0, 1.0);
                surface.blend(x as u32, y as u32, colour, (coverage * 255.0) as u32);
            }
        }
    }
}

/// The theme's geometry on one particular canvas.
///
/// The reference numbers live in [`Geo::new`] beside the theme file's own
/// wording, and every one of them is multiplied by `s` on the way in, so no
/// drawing function below ever sees a 1920x1080 constant. Percentages are the
/// exception the amendment names: they are recomputed from the real canvas,
/// because that is the whole point of writing them as percentages.
#[derive(Clone, Copy)]
struct Geo {
    /// The real canvas: what the firmware's GOP actually gave us.
    w: u32,
    h: u32,
    /// Amendment §1: `s = min(W / 1920, H / 1080)`.
    s: f64,

    /// Outer frame: 160..1762 by 164..917, corners cut by 49 px.
    outer: Frame,
    /// Inner panel: 206..1724 by 201..882, corners cut by 30 px.
    panel: Frame,
    /// The header band: the panel's top edge down to the divider, ending in a
    /// cut at x 700..742 (reference: the band's right edge is a 45 degree cut).
    band_top_y: f64,
    divider_y: f64,
    band_right: f64,
    band_cut: f64,
    /// The divider runs to 1690 and then bends down to meet the panel's edge.
    divider_end: f64,
    divider_bend: f64,
    /// The footer's rule, and the same bend on its right end.
    footer_rule_y: f64,
    footer_rule_x0: f64,
    footer_rule_end: f64,

    /// The menu box, from theme.txt's percentages of the real canvas.
    menu_x: i32,
    menu_y: i32,
    menu_w: i32,
    menu_h: i32,
    /// The row: `item_height`, the pitch it repeats at, and its padding.
    item_h: i32,
    item_pitch: i32,
    item_pad: i32,
    /// `icon_width` and the mark's own 67:52 aspect at that width.
    icon_w: i32,
    icon_h: i32,
    /// theme.txt `item_icon_space`.
    icon_space: i32,
    row_radius: f64,

    /// The header's `A`: 67x52 at (256,219).
    head_mark_x: f64,
    head_mark_y: f64,
    head_mark_w: f64,
    head_mark_h: f64,
}

impl Geo {
    /// The geometry for a `w x h` canvas, or `None` when that canvas is too
    /// small to carry the menu (amendment §5) — the caller then leaves the
    /// plain boot log on screen, exactly as on the `log` path.
    fn new(w: u32, h: u32) -> Option<Geo> {
        if w == 0 || h == 0 {
            return None;
        }
        let sw = w as f64 / REF_W as f64;
        let sh = h as f64 / REF_H as f64;
        // `min`, not the mean: a canvas wider than 16:9 has to fit in height.
        let s = if sw < sh { sw } else { sh };
        if s <= 0.0 {
            return None;
        }
        // §5's two gates. The height one is measured on the reference canvas
        // scaled by `s` — the size the design is actually being drawn at —
        // because `H * s` as literally written is `H * H / 1080` on a 16:9
        // screen: 546 at 1366x768, which would switch the menu off on the very
        // mode §6 gives values for and §7 demands a capture of. The row gate is
        // the one that does the real work: 42 px x 0.333 = 14 px at 640x480.
        if REF_H as f64 * s < MIN_DRAWN_H {
            return None;
        }
        if 42.0 * s < MIN_ITEM_H as f64 {
            return None;
        }

        let item_h = scaled_i(42.0, s, MIN_ITEM_H);
        let spacing = scaled_i(9.0, s, MIN_LINE as i32);
        Some(Geo {
            w,
            h,
            s,
            outer: Frame {
                x0: 160.5,
                y0: 164.5,
                x1: 1762.5,
                y1: 918.5,
                chamfer: 49.0,
            }
            .scaled(s),
            panel: Frame {
                x0: 207.0,
                y0: 202.0,
                x1: 1724.0,
                y1: 885.0,
                chamfer: 30.0,
            }
            .scaled(s),
            band_top_y: 202.0 * s,
            divider_y: 274.0 * s,
            band_right: 700.0 * s,
            band_cut: 42.0 * s,
            divider_end: 1690.0 * s,
            divider_bend: 22.0 * s,
            footer_rule_y: 811.0 * s,
            footer_rule_x0: 248.0 * s,
            footer_rule_end: 1685.0 * s,

            // theme.txt: left 24%, top 33%, width 52%, height 40%. The
            // percentages are not scaled — they are taken off the real canvas,
            // which is what a percentage is for. Truncated, as the reference
            // 460.8 -> 460 and 356.4 -> 356 were.
            menu_x: (0.24 * w as f64) as i32,
            menu_y: (0.33 * h as f64) as i32,
            menu_w: (0.52 * w as f64) as i32,
            menu_h: (0.40 * h as f64) as i32,
            item_h,
            item_pitch: item_h + spacing,
            item_pad: scaled_i(10.0, s, MIN_TEXT_PAD),
            icon_w: scaled_i(25.0, s, MIN_ICON),
            // 19 reference pixels: 25 wide at the mark's own 67:52 aspect.
            icon_h: scaled_i(19.0, s, MIN_ICON),
            icon_space: scaled_i(15.0, s, MIN_TEXT_PAD),
            row_radius: scaled_f(4.0, s, MIN_LINE),

            head_mark_x: 256.0 * s,
            head_mark_y: 219.0 * s,
            head_mark_w: 67.0 * s,
            head_mark_h: 52.0 * s,
        })
    }

    /// A reference coordinate, scaled: a position, so no minimum applies.
    fn at(&self, v: f64) -> f64 {
        v * self.s
    }

    /// A reference length, scaled and rounded to whole pixels (`.5` up), never
    /// below `min` (amendment §2 and §4).
    fn px(&self, v: f64, min: i32) -> i32 {
        scaled_i(v, self.s, min)
    }

    /// A reference length that stays fractional — a radius, a stroke half-width
    /// — scaled, never below `min`.
    fn len(&self, v: f64, min: f64) -> f64 {
        scaled_f(v, self.s, min)
    }
}

/// `v * s`, rounded to the nearest whole pixel with `.5` up, floored at `min`.
fn scaled_i(v: f64, s: f64, min: i32) -> i32 {
    let r = (v * s + 0.5) as i32;
    if r < min {
        min
    } else {
        r
    }
}

/// `v * s`, kept fractional, floored at `min`.
fn scaled_f(v: f64, s: f64, min: f64) -> f64 {
    let r = v * s;
    if r < min {
        min
    } else {
        r
    }
}

/// How hot the glow is at a point: two lobes, one at each lit corner.
///
/// The reference lights the frame at its top-left and bottom-right corners and
/// lets the glow run along the edges away from them (sampled: the top edge is
/// bright to x≈900 and gone by x≈1200; the bottom edge the same, mirrored).
fn corner_weight(g: &Geo, x: f64, y: f64) -> f64 {
    // Each lobe is an ellipse: the reference lets the light run far along the
    // edges (the top edge is lit to x≈1000) and much less far across them.
    let lobe = |cx: f64, cy: f64, rx: f64, ry: f64| -> f64 {
        let dx = (x - cx) / rx;
        let dy = (y - cy) / ry;
        let t = 1.0 / (1.0 + dx * dx + dy * dy);
        t * t * t
    };
    let a = lobe(g.at(190.0), g.at(180.0), g.at(700.0), g.at(320.0));
    let b = lobe(g.at(1730.0), g.at(900.0), g.at(700.0), g.at(320.0));
    if a > b {
        a
    } else {
        b
    }
}

/// The falloff of the halo with distance from the frame, with no `exp` in `core`.
///
/// Two terms: a tight core that saturates on the line itself, and a wide, faint
/// wash that is the ambient warmth inside the frame. Both widths are reference
/// pixels, so they scale with `s`.
fn halo(d: f64, s: f64) -> f64 {
    let core_w = 30.0 * s;
    let wash_w = 120.0 * s;
    let core = 1.0 / (1.0 + (d / core_w) * (d / core_w));
    let wash = 1.0 / (1.0 + (d / wash_w) * (d / wash_w));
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
fn segment(surface: &Surface, x0: f64, y0: f64, x1: f64, y1: f64, half: f64, rgb: u32) {
    // The reference's rules are two pixels of solid colour, so the coverage has
    // to reach 1 at half a pixel either side of the centre line.
    let bx0 = floor_i(x0.min(x1) - 2.0);
    let bx1 = ceil_i(x0.max(x1) + 2.0);
    let by0 = floor_i(y0.min(y1) - 2.0);
    let by1 = ceil_i(y0.max(y1) + 2.0);
    for y in by0..=by1 {
        for x in bx0..=bx1 {
            let d = seg_distance(x as f64 + 0.5, y as f64 + 0.5, x0, y0, x1, y1);
            let coverage = (half - d).clamp(0.0, 1.0);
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
///
/// Each of the four sub-rows of a pixel row is crossed against the edges once;
/// the sorted crossings bound the spans where samples are inside, and the
/// samples in each column of a span are counted from those bounds. Testing all
/// 16 samples against every edge instead was the dominant cost of a key's
/// repaint under TCG, where one floating-point instruction costs over a
/// hundred cycles. The pixels are the same: a sample is inside exactly when
/// the even-odd rule says so.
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
    // The scanline walk keeps one count per column of the bounding box and one
    // crossing per edge; shapes wider than that (none on this screen) take the
    // per-sample path instead.
    const CHUNK: usize = 128;
    if points.len() > 32 || (x1 - x0 + 1) as usize > CHUNK {
        polygon_samples(surface, points, rgb, x0, y0, x1, y1);
        return;
    }
    let width = (x1 - x0 + 1) as usize;
    let mut cov = [0u16; CHUNK];
    let mut cross = [0.0f64; 32];
    let n_edges = points.len();
    for y in y0..=y1 {
        for c in cov[..width].iter_mut() {
            *c = 0;
        }
        for sy in 0..N {
            let py = y as f64 + (sy as f64 + 0.5) * step;
            let mut n = 0usize;
            let mut j = n_edges - 1;
            for i in 0..n_edges {
                let (xi, yi) = points[i];
                let (xj, yj) = points[j];
                if (yi > py) != (yj > py) {
                    cross[n] = xi + (py - yi) / (yj - yi) * (xj - xi);
                    n += 1;
                }
                j = i;
            }
            // Insertion sort: n is at most the edge count.
            for a in 1..n {
                let v = cross[a];
                let mut b = a;
                while b > 0 && cross[b - 1] > v {
                    cross[b] = cross[b - 1];
                    b -= 1;
                }
                cross[b] = v;
            }
            let mut k = 0;
            while k + 1 < n {
                let xa = cross[k];
                let xb = cross[k + 1];
                k += 2;
                let c0 = floor_i(xa).max(x0);
                let c1 = ceil_i(xb).min(x1);
                for c in c0..=c1 {
                    let base = c as f64;
                    if base >= xb || base + 1.0 <= xa {
                        continue;
                    }
                    let mut inside = 0u16;
                    for sx in 0..N {
                        let px = base + (sx as f64 + 0.5) * step;
                        if px >= xa && px < xb {
                            inside += 1;
                        }
                    }
                    cov[(c - x0) as usize] += inside;
                }
            }
        }
        for c in 0..width {
            let inside = cov[c] as u32;
            if inside == 0 {
                continue;
            }
            let a = (inside * 255) / (N * N) as u32;
            surface.blend((x0 + c as i32) as u32, y as u32, rgb, a);
        }
    }
}

/// The per-sample fill: every one of the 16 sub-samples is tested against the
/// whole outline. Kept for outlines the scanline walk does not take.
fn polygon_samples(
    surface: &Surface,
    points: &[(f64, f64)],
    rgb: u32,
    x0: i32,
    x1: i32,
    y0: i32,
    y1: i32,
) {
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
            // The crossing is `px < xi + (py - yi)(xj - xi)/(yj - yi)`. Multiply
            // through by the edge's dy — a division per edge per 4x4 sample was
            // measurable under TCG — and flip the comparison when dy < 0.
            let dy = yj - yi;
            let lhs = (px - xi) * dy;
            let rhs = (py - yi) * (xj - xi);
            if if dy > 0.0 { lhs < rhs } else { lhs > rhs } {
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
///
/// `thickness` and `pitch` are already in pixels of the canvas being drawn on,
/// so this is the one place that does not care which resolution it is.
fn hatch(
    surface: &Surface,
    x: f64,
    y_bottom: f64,
    y_top: f64,
    count: i32,
    pitch: f64,
    lean: f64,
    thickness: f64,
) {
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

/// How far from the outer frame the glow can still be seen, in reference pixels.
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
fn halo_band(g: &Geo, py: f64, width: u32) -> (u32, u32) {
    let d_row = if py < g.outer.y0 {
        g.outer.y0 - py
    } else if py > g.outer.y1 {
        py - g.outer.y1
    } else {
        0.0
    };
    let threshold = 1.0 / halo(d_row, g.s);
    if threshold >= 1.0 {
        return (0, 0);
    }
    // lobe = (1 / (1 + dx² + dy²))³ > threshold  ⟺  dx² + dy² < threshold^(-1/3) - 1
    let reach = cbrt(1.0 / threshold) - 1.0;
    let mut x0 = f64::MAX;
    let mut x1 = f64::MIN;
    for (cx, cy, rx, ry) in [
        (g.at(190.0), g.at(180.0), g.at(700.0), g.at(320.0)),
        (g.at(1730.0), g.at(900.0), g.at(700.0), g.at(320.0)),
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
fn background(g: &Geo, surface: &Surface) {
    let reach = g.at(HALO_REACH);
    // 1. The desktop, plus the frame's halo, in one pass. The row is laid down
    //    as a fill and the halo is computed only in the band where it shows.
    let width = surface.width;
    let height = surface.height;
    for y in 0..height {
        surface.row_fill(y, 0, width, DESKTOP);
        let py = y as f64 + 0.5;
        let (band_x0, band_x1) = halo_band(g, py, width);
        if band_x1 <= band_x0 {
            continue;
        }
        // The interior is more than HALO_REACH from every edge of the frame, so
        // it cannot be lit: the band is two runs — outside the outline and
        // inside it — and never the middle.
        let interior = py > g.outer.y0 + reach && py < g.outer.y1 - reach;
        let (inner_x0, inner_x1) = if interior {
            (
                ceil_i(g.outer.x0 + reach).max(0) as u32,
                floor_i(g.outer.x1 - reach).max(0) as u32,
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
                let w = corner_weight(g, px, py);
                if w < 0.004 {
                    continue;
                }
                let d = g.outer.sdf(px, py).abs();
                if d > g.at(420.0) {
                    continue;
                }
                let glow = halo(d, g.s) * w;
                if glow <= 1.0 {
                    continue;
                }
                let a = glow.min(240.0) as u32;
                surface.blend(x, y, FRAME_HOT, a);
            }
        }
    }

    // 2. The header band: a warm panel between the top edge and the divider,
    //    its right end cut at 45 degrees.
    let band_top = g.band_top_y;
    let band_bottom = g.divider_y;
    let x0 = g.panel.x0;
    let x1 = g.band_right + g.band_cut;
    for y in floor_i(band_top)..=ceil_i(band_bottom) {
        for x in floor_i(x0)..=ceil_i(x1) {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            // The cut: the band's right edge slopes from (BAND_RIGHT, top) to
            // (BAND_RIGHT + BAND_CUT, bottom).
            let t = ((py - band_top) / (band_bottom - band_top)).clamp(0.0, 1.0);
            let edge = g.band_right + g.band_cut * t;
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
        (g.panel.x0, g.at(240.0)),
        (g.at(245.0), g.band_top_y),
        (g.band_right, g.band_top_y),
        (g.band_right + g.band_cut, g.divider_y),
        (g.divider_end, g.divider_y),
        (g.panel.x1, g.divider_y + g.divider_bend),
        (g.panel.x1, g.at(855.0)),
        (g.at(1694.0), g.panel.y1),
        (g.at(236.0), g.panel.y1),
        (g.panel.x0, g.at(852.0)),
        (g.panel.x0, g.at(240.0)),
    ];
    let hairline = g.len(1.6, MIN_LINE * 0.5);
    for pair in path.windows(2) {
        segment(
            surface,
            pair[0].0,
            pair[0].1,
            pair[1].0,
            pair[1].1,
            hairline,
            PANEL_LINE,
        );
    }
    // The band's top edge and its corner are the part of the outline the header
    // lights: bright at the corner, fading to the panel's own colour by x 760.
    let edge_x0 = g.at(206.0);
    let edge_x1 = g.band_right;
    let fade = g.at(760.0) - edge_x0;
    for x in edge_x0 as i32..=edge_x1 as i32 {
        let t = ((x as f64 - edge_x0) / fade).clamp(0.0, 1.0);
        let colour = lerp(PANEL_LINE_HOT, PANEL_LINE, t);
        surface.blend(x as u32, g.band_top_y as u32, colour, 255);
        surface.blend(x as u32, g.band_top_y as u32 + 1, colour, 200);
    }
    let corner_y0 = g.band_top_y;
    let corner_y1 = g.at(240.0);
    for y in corner_y0 as i32..=corner_y1 as i32 {
        let t = ((y as f64 - corner_y0) / (corner_y1 - corner_y0)).clamp(0.0, 1.0);
        let colour = lerp(PANEL_LINE_HOT, PANEL_LINE, t);
        let x = (g.at(245.0) - (y as f64 - corner_y0) * 1.05) as u32;
        surface.blend(x, y as u32, colour, 255);
        surface.blend(x + 1, y as u32, colour, 200);
    }

    // 4. The outer frame: the one line on the screen with a halo around it. The
    //    theme's 2 px contour, so 1.2 x s either side of the path.
    g.outer.draw(
        surface,
        FRAME_LINE,
        FRAME_HOT_LINE,
        g.len(1.2, MIN_LINE * 0.5),
        |px, py| corner_weight(g, px, py),
    );
}

/// The header's divider and the footer's rule.
fn rules(g: &Geo, surface: &Surface) {
    let half = g.len(1.6, MIN_LINE * 0.5);
    // The header band's cut: from the top edge down to the divider.
    segment(
        surface,
        g.band_right,
        g.band_top_y,
        g.band_right + g.band_cut,
        g.divider_y,
        half,
        PANEL_LINE,
    );
    // The divider from the panel's left edge to the band's cut.
    segment(
        surface,
        g.panel.x0,
        g.divider_y,
        g.band_right + g.band_cut,
        g.divider_y,
        half,
        PANEL_LINE,
    );
    // The footer's rule, with the same bend on its right end.
    segment(
        surface,
        g.footer_rule_x0,
        g.footer_rule_y,
        g.footer_rule_end,
        g.footer_rule_y,
        half,
        FOOTER_RULE,
    );
    segment(
        surface,
        g.footer_rule_end,
        g.footer_rule_y,
        g.panel.x1,
        g.footer_rule_y + g.at(29.0),
        half,
        FOOTER_RULE,
    );
}

/// The row's text baseline: the whole 8x16 cell, centred in the row.
///
/// The font is never scaled (amendment §3), so what follows `s` is where the
/// cell sits, not how big it is. `FONT_DESCENT` is the part of the cell below
/// the baseline, so a centred cell puts the baseline `FONT_H - FONT_DESCENT`
/// above the cell's bottom — 26 px below the row's top at 1920x1080, and 20 px
/// at 1366x768, where the row is 30 px.
fn row_baseline(g: &Geo, top: i32) -> i32 {
    top + (g.item_h - FONT_H) / 2 + (FONT_H - FONT_DESCENT)
}

/// The menu rows: outline, fill when selected, icon and label — one row per
/// entry the loader really offers, with the selection at `state.selected`.
///
/// The labels are not a literal list: they come from the loader, which builds
/// them from what it knows at this boot (the slot, the A/B state). A row that
/// would fall out of the menu box is not drawn: the box is the theme's, and a
/// row outside it would be a layout defect.
fn rows(g: &Geo, surface: &Surface, atlas: &Atlas, state: &MenuState) {
    let border = g.px(2.0, MIN_LINE as i32) as f64;
    let hairline = g.len(1.4, MIN_LINE * 0.5);
    let limit = g.menu_y + g.menu_h;
    for (index, label) in state.labels.iter().enumerate() {
        let top = g.menu_y + g.item_pitch * index as i32;
        let bottom = top + g.item_h - 1;
        if bottom >= limit {
            break;
        }
        let left = g.menu_x;
        let right = g.menu_x + g.menu_w - 1;
        let selected = index == state.selected;
        if selected {
            surface.rounded_rect(left, top, right, bottom, g.row_radius, ROW_FILL_SELECTED);
            surface.rounded_rect_border(
                left,
                top,
                right,
                bottom,
                g.row_radius,
                border,
                ROW_EDGE_SELECTED,
            );
        } else {
            surface.rounded_rect_border(
                left,
                top,
                right,
                bottom,
                g.row_radius,
                hairline,
                ROW_EDGE,
            );
        }

        // Icon box: item_padding in, then icon_width, then item_icon_space.
        let icon_x = (left + g.item_pad) as f64;
        let icon_y = (top + (g.item_h - g.icon_h) / 2) as f64;
        let ink = if selected { MARK } else { MARK_DIM };
        let seam = if selected { ROW_FILL_SELECTED } else { DESKTOP };
        mark(
            surface,
            icon_x,
            icon_y,
            g.icon_w as f64,
            g.icon_h as f64,
            ink,
            seam,
        );

        let text_x = left + g.item_pad + g.icon_w + g.icon_space;
        let colour = if selected { TEXT_ROW_SELECTED } else { TEXT_ROW };
        surface.text(atlas, MONO_ROW, text_x, row_baseline(g, top), label, colour);
    }
}

/// The two lines under the rows: what the keyboard does, and where the real
/// countdown stands.
///
/// Both are live facts, not decoration: the arrows and Enter are read from the
/// firmware's keyboard, and the number is the remaining time of the UEFI timer
/// event that launches the default entry when it expires.
fn status(g: &Geo, surface: &Surface, atlas: &Atlas, state: &MenuState) {
    let x = g.menu_x + g.item_pad;
    let bottom = g.menu_y + g.menu_h;
    let countdown_baseline = bottom - g.px(22.0, 20);
    let hints_baseline = countdown_baseline - g.px(28.0, 20);
    surface.text(
        atlas,
        MONO_ROW,
        x,
        hints_baseline,
        "[ \u{2191} / \u{2193} ] SELECT   [ ENTER ] LAUNCH",
        TEXT_ROW,
    );
    let mut text = crate::fbcon::Line::new();
    use core::fmt::Write;
    match state.countdown {
        Countdown::Running(secs) => {
            let _ = write!(text, "AUTO BOOT IN {} S", secs);
        }
        Countdown::Stopped => {
            let _ = write!(text, "AUTO BOOT STOPPED - PRESS ENTER TO LAUNCH");
        }
    }
    surface.text(
        atlas,
        MONO_ROW,
        x,
        countdown_baseline,
        text.as_str(),
        TEXT_ROW_SELECTED,
    );
}

/// The rectangle the live part of the menu occupies: the rows and the two
/// status lines, from the top of the first row to the bottom of the menu box.
fn live_rect(g: &Geo, surface: &Surface) -> (u32, u32, u32, u32) {
    let x0 = g.menu_x.max(0) as u32;
    let x1 = (g.menu_x + g.menu_w).max(0).min(surface.width as i32) as u32;
    let y0 = g.menu_y.max(0) as u32;
    let y1 = (g.menu_y + g.menu_h).max(0).min(surface.height as i32) as u32;
    (x0.min(x1), y0.min(y1), x1, y1)
}

/// Put the desktop back behind `x0..x1` on rows `y0..y1`, exactly as
/// [`background`] painted it: the fill, then the frame's halo on the rows where
/// it reaches. The menu box sits too far from the frame for the glow to pass
/// the threshold, but this is the same computation, not a guess about it.
fn restore_background(g: &Geo, surface: &Surface, x0: u32, x1: u32, y0: u32, y1: u32) {
    for y in y0..y1.min(surface.height) {
        surface.row_fill(y, x0, x1, DESKTOP);
        let py = y as f64 + 0.5;
        let (band_x0, band_x1) = halo_band(g, py, surface.width);
        let sx0 = band_x0.max(x0);
        let sx1 = band_x1.min(x1);
        if sx1 <= sx0 {
            continue;
        }
        for x in sx0..sx1 {
            let px = x as f64 + 0.5;
            let w = corner_weight(g, px, py);
            if w < 0.004 {
                continue;
            }
            let d = g.outer.sdf(px, py).abs();
            if d > g.at(420.0) {
                continue;
            }
            let glow = halo(d, g.s) * w;
            if glow <= 1.0 {
                continue;
            }
            let a = glow.min(240.0) as u32;
            surface.blend(x, y, FRAME_HOT, a);
        }
    }
}

/// Header: the mark, the wordmark, the hatched divider and the right-hand label.
fn header(g: &Geo, surface: &Surface, atlas: &Atlas) {
    mark(
        surface,
        g.head_mark_x,
        g.head_mark_y,
        g.head_mark_w,
        g.head_mark_h,
        MARK,
        BAND_TOP,
    );
    surface.text(
        atlas,
        MONO_HEAD,
        g.at(345.0) as i32,
        g.at(243.0) as i32,
        "ARGUS",
        TEXT_HEAD,
    );
    // The hatched divider: nine slashes, 24 px tall, 14 px apart (sampled
    // 543..669 by 231..255).
    hatch(
        surface,
        g.at(543.0),
        g.at(255.0),
        g.at(231.0),
        9,
        g.len(14.0, MIN_LINE),
        g.len(6.0, MIN_LINE),
        g.len(3.2, MIN_LINE),
    );

    // The right-hand label names this screen for what it is. The reference says
    // "GRUB BOOT MENU"; this is not GRUB and does not claim to be.
    let label_x = g.at(1405.0) as i32;
    let baseline = g.at(241.0) as i32;
    let width = surface.text(atlas, MONO_LABEL, label_x, baseline, "ARGUS BOOT MENU", TEXT_LABEL);
    let slash_x = label_x as f64 + width as f64 + g.at(34.0);
    let step = g.len(10.0, MIN_LINE);
    let y_bottom = g.at(248.0);
    let y_top = g.at(228.0);
    let lean = g.len(6.0, MIN_LINE);
    let thickness = g.len(3.6, MIN_LINE);
    for k in 0..2 {
        let x = slash_x + step * k as f64;
        let points = [
            (x, y_bottom),
            (x + lean, y_top),
            (x + lean + thickness, y_top),
            (x + thickness, y_bottom),
        ];
        polygon(surface, &points, MARK);
    }
}

/// Footer: the sentence, its accent and the hatch on the right.
fn footer(g: &Geo, surface: &Surface, atlas: &Atlas) {
    surface.text(
        atlas,
        MONO_LABEL,
        g.at(267.0) as i32,
        g.at(848.0) as i32,
        "ARGUS",
        TEXT_HEAD,
    );
    let step = g.len(10.0, MIN_LINE);
    let y_bottom = g.at(851.0);
    let y_top = g.at(833.0);
    let lean = g.len(6.0, MIN_LINE);
    let thickness = g.len(3.6, MIN_LINE);
    for k in 0..2 {
        let x = g.at(354.0) + step * k as f64;
        let points = [
            (x, y_bottom),
            (x + lean, y_top),
            (x + lean + thickness, y_top),
            (x + thickness, y_bottom),
        ];
        polygon(surface, &points, MARK);
    }
    surface.text(
        atlas,
        MONO_ROW,
        g.at(398.0) as i32,
        g.at(845.0) as i32,
        "boot sequence ready",
        TEXT_DIM,
    );
    hatch(
        surface,
        g.at(1574.0),
        g.at(850.0),
        g.at(834.0),
        6,
        g.len(15.0, MIN_LINE),
        g.len(4.0, MIN_LINE),
        g.len(2.4, MIN_LINE),
    );
}

/// Draw the EMBER screen into `fb`, at whatever resolution `fb` is, with the
/// entries, selection and countdown from `state`.
///
/// Returns [`Skip::CanvasTooSmall`] when the mode cannot carry the layout: the
/// boot log console has been drawing since the banner and is left on screen, so
/// the machine still shows a readable boot rather than a shrunken design.
pub fn paint(fb: FramebufferInfo, state: &MenuState) -> Result<(), Skip> {
    // SAFETY: the loader paints one screen at a time on one thread, and the
    // borrow ends when `paint` returns — nothing else refers to `CANVAS`.
    let canvas = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(CANVAS) as *mut u32,
            CANVAS_PIXELS,
        )
    };
    let surface = Surface::buffered(fb, canvas)?;
    let Some(g) = Geo::new(surface.width, surface.height) else {
        return Err(Skip::CanvasTooSmall);
    };
    let Some(atlas) = Atlas::parse() else {
        return Err(Skip::AtlasUnusable);
    };
    background(&g, &surface);
    remember_background(&g, &surface);
    rules(&g, &surface);
    header(&g, &surface, &atlas);
    rows(&g, &surface, &atlas, state);
    status(&g, &surface, &atlas, state);
    footer(&g, &surface, &atlas);
    // The screen is composed; this is the only place it reaches the
    // framebuffer, one run of `width` pixels per row.
    surface.flush();
    Ok(())
}

/// Redraw only the live part of an already-painted menu — the rows and the two
/// status lines — from `state`, and flush just that rectangle.
///
/// This is what a countdown tick and a selection move call. It leaves the rest
/// of the composed canvas untouched, so the cost is the menu box (a few tens
/// of thousands of pixels), not the 2 M pixel frame a full [`paint`] costs.
pub fn update(fb: FramebufferInfo, state: &MenuState) -> Result<(), Skip> {
    // SAFETY: as in `paint` — one screen at a time on one thread.
    let canvas = unsafe {
        core::slice::from_raw_parts_mut(
            core::ptr::addr_of_mut!(CANVAS) as *mut u32,
            CANVAS_PIXELS,
        )
    };
    let surface = Surface::buffered(fb, canvas)?;
    let Some(g) = Geo::new(surface.width, surface.height) else {
        return Err(Skip::CanvasTooSmall);
    };
    let Some(atlas) = Atlas::parse() else {
        return Err(Skip::AtlasUnusable);
    };
    let (x0, y0, x1, y1) = live_rect(&g, &surface);
    if !restore_cached_background(&surface, (x0, y0, x1, y1)) {
        restore_background(&g, &surface, x0, x1, y0, y1);
    }
    rows(&g, &surface, &atlas, state);
    status(&g, &surface, &atlas, state);
    surface.flush_rect(x0, y0, x1, y1);
    Ok(())
}
