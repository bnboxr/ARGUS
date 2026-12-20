//! Pixels, glyphs and the maths they need — shared by the boot manager screens.
//!
//! [`Surface`] is the only thing in this crate that touches the framebuffer: a
//! rectangle, a disc, an ellipse arc, a rounded rectangle, a blended pixel and a
//! run of atlas glyphs. Everything above it (layout, colour, composition) is a
//! caller. Two screens draw into it — the measured teal interface in
//! [`crate::bootmenu`] and the EMBER theme in [`crate::ember`] — and neither
//! owns it.
//!
//! [`Atlas`] is the host-generated glyph atlas (`bootmenu_atlas.bin`, written by
//! `tools/gen-bootmenu-atlas.py` and compiled in). There is no font rasteriser
//! here, because spec §7 costs one at 1-3 ms *per glyph* on a loader with no GPU.
//! A glyph here is an alpha blit and nothing else.
//!
//! The maths helpers exist because `core` in a `no_std` UEFI image has no
//! `floor`, `ceil`, `sqrt` or `atan2`. Each one says why it is there.

use crate::bootinfo::{pixel_format, FramebufferInfo};

/// Why a screen was not drawn. Every variant is logged by the loader; none of
/// them stops a boot.
#[derive(Clone, Copy)]
pub enum Skip {
    NoFramebuffer,
    BitMaskFormat,
    BadStride,
    NotMeasuredMode,
    /// The mode is too small to carry the scaled layout: the screen falls back
    /// to the plain boot log, which is already on the framebuffer.
    CanvasTooSmall,
    AtlasUnusable,
}

impl Skip {
    pub const fn reason(self) -> &'static str {
        match self {
            Skip::NoFramebuffer => "no_framebuffer",
            Skip::BitMaskFormat => "bit_mask_format",
            Skip::BadStride => "stride_below_width",
            Skip::NotMeasuredMode => "mode_is_not_1920x1080",
            Skip::CanvasTooSmall => "canvas_below_ember_minimum",
            Skip::AtlasUnusable => "atlas_unusable",
        }
    }
}

// ---------------------------------------------------------------------------
// The glyph atlas
// ---------------------------------------------------------------------------

/// How many styles the atlas may carry. The file states its own count; this is
/// only the size of the array it is parsed into.
pub const MAX_STYLES: usize = 12;
const GLYPH_RECORD: usize = 16;

/// The generated atlas, compiled in. `tools/gen-bootmenu-atlas.py` writes it.
static ATLAS_BYTES: &[u8] = include_bytes!("bootmenu_atlas.bin");
const ATLAS_MAGIC: &[u8; 6] = b"ARGBA1";

fn read_u16(bytes: &[u8], at: usize) -> u32 {
    (bytes[at] as u32) | ((bytes[at + 1] as u32) << 8)
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    (bytes[at] as u32)
        | ((bytes[at + 1] as u32) << 8)
        | ((bytes[at + 2] as u32) << 16)
        | ((bytes[at + 3] as u32) << 24)
}

/// One glyph, as the atlas stores it.
#[derive(Clone, Copy)]
pub struct Glyph {
    /// Ink offset from the pen origin, in pixels.
    dx: i32,
    /// Ink offset from the baseline (up is negative).
    dy: i32,
    width: u32,
    height: u32,
    advance: i32,
    /// Byte offset into the atlas blob.
    offset: usize,
}

/// One style: a cap height, the reference's advance ÷ cap, and its glyphs.
#[derive(Clone, Copy)]
struct Style {
    cap: u32,
    /// advance ÷ cap × 1000, from the reference. Tracking is derived from it, so
    /// a rendered string keeps the reference's width-to-cap ratio whatever face
    /// the atlas was built from.
    advance_ratio: u32,
    first: usize,
    count: usize,
}

pub struct Atlas {
    styles: [Style; MAX_STYLES],
    /// How many of `styles` the file actually carries.
    pub count: usize,
    blob: &'static [u8],
}

impl Atlas {
    pub fn parse() -> Option<Atlas> {
        let bytes = ATLAS_BYTES;
        if bytes.len() < 16 || &bytes[..6] != ATLAS_MAGIC {
            return None;
        }
        let count = read_u16(bytes, 8) as usize;
        if count == 0 || count > MAX_STYLES {
            return None;
        }
        let mut styles = [Style {
            cap: 0,
            advance_ratio: 0,
            first: 0,
            count: 0,
        }; MAX_STYLES];
        let mut at = 12;
        for slot in styles.iter_mut().take(count) {
            if at + 8 > bytes.len() {
                return None;
            }
            slot.cap = read_u16(bytes, at);
            slot.count = read_u16(bytes, at + 4) as usize;
            slot.advance_ratio = read_u16(bytes, at + 6);
            slot.first = at + 8;
            at += 8 + slot.count * GLYPH_RECORD;
            if at > bytes.len() {
                return None;
            }
        }
        if at + 4 > bytes.len() {
            return None;
        }
        let blob_len = read_u32(bytes, at) as usize;
        let blob_start = at + 4;
        if blob_start + blob_len > bytes.len() {
            return None;
        }
        Some(Atlas {
            styles,
            count,
            blob: &bytes[blob_start..blob_start + blob_len],
        })
    }

    /// The glyph for `ch`, or `None` when the atlas does not carry it.
    pub fn glyph(&self, style: usize, ch: char) -> Option<Glyph> {
        if style >= self.count {
            return None;
        }
        let style = &self.styles[style];
        // The generator writes printable ASCII in order, then the two arrows.
        let index = match ch as u32 {
            cp @ 0x20..=0x7E => (cp - 0x20) as usize,
            0x2191 => 95,
            0x2193 => 96,
            _ => return None,
        };
        if index >= style.count {
            return None;
        }
        let at = style.first + index * GLYPH_RECORD;
        let bytes = ATLAS_BYTES;
        Some(Glyph {
            dx: read_u16(bytes, at + 6) as i16 as i32,
            dy: read_u16(bytes, at + 8) as i16 as i32,
            width: read_u16(bytes, at + 2),
            height: read_u16(bytes, at + 4),
            advance: read_u16(bytes, at + 10) as i16 as i32,
            offset: read_u32(bytes, at + 12) as usize,
        })
    }

    /// The cap height of `style`, in pixels (0 when the style is absent).
    pub fn cap(&self, style: usize) -> u32 {
        if style >= self.count {
            0
        } else {
            self.styles[style].cap
        }
    }

    fn alpha(&self, glyph: &Glyph, row: u32, col: u32) -> u8 {
        let at = glyph.offset + (row * glyph.width + col) as usize;
        self.blob.get(at).copied().unwrap_or(0)
    }
}

// ---------------------------------------------------------------------------
// Surface: pixels only. No colours above, no layout below.
// ---------------------------------------------------------------------------

pub struct Surface {
    base: *mut u8,
    /// Where `put`, `blend` and the fills actually write, when the screen is
    /// being composed in RAM first: `width * height` pixels, row-major, no
    /// stride padding. Null means every pixel goes straight to `base`.
    back: *mut u32,
    pub width: u32,
    pub height: u32,
    stride: u32,
    bgr: bool,
}

impl Surface {
    pub fn new(fb: FramebufferInfo) -> Result<Surface, Skip> {
        if fb.phys == 0 || fb.width == 0 || fb.height == 0 {
            return Err(Skip::NoFramebuffer);
        }
        if fb.stride < fb.width {
            return Err(Skip::BadStride);
        }
        let bgr = match fb.pixel_format {
            pixel_format::RED_GREEN_BLUE_RESERVED_8BIT => false,
            pixel_format::BLUE_GREEN_RED_RESERVED_8BIT => true,
            _ => return Err(Skip::BitMaskFormat),
        };
        let mut height = fb.height;
        if fb.size_bytes != 0 {
            let row_bytes = fb.stride as u64 * 4;
            let rows_that_fit = (fb.size_bytes / row_bytes) as u32;
            if rows_that_fit < height {
                height = rows_that_fit;
            }
        }
        if height == 0 {
            return Err(Skip::NoFramebuffer);
        }
        Ok(Surface {
            base: fb.phys as *mut u8,
            back: core::ptr::null_mut(),
            width: fb.width,
            height,
            stride: fb.stride,
            bgr,
        })
    }

    /// True when this surface composes into a RAM canvas: the framebuffer is
    /// then written only by [`Surface::flush`] or [`Surface::flush_rect`], and
    /// the canvas holds exactly the pixels the screen has drawn.
    pub fn is_buffered(&self) -> bool {
        !self.back.is_null()
    }

    /// A surface that composes into `canvas` and writes the framebuffer only in
    /// [`Surface::flush`].
    ///
    /// A framebuffer pixel is not a memory store: on real hardware it is
    /// uncached write-combining memory, and under emulation it is a device
    /// access. Composing in RAM makes a blended pixel cost a load and a store,
    /// and turns the screen's ~2 M scattered framebuffer writes into one run of
    /// `width` pixels per row.
    ///
    /// `canvas` must hold at least `width * height` pixels. If it does not, the
    /// surface falls back to writing the framebuffer directly — slower, never
    /// wrong.
    pub fn buffered(fb: FramebufferInfo, canvas: &'static mut [u32]) -> Result<Surface, Skip> {
        let mut surface = Surface::new(fb)?;
        if canvas.len() >= (surface.width as usize) * (surface.height as usize) {
            surface.back = canvas.as_mut_ptr();
        }
        Ok(surface)
    }

    /// Write the composed frame to the framebuffer: one run of `width` pixels
    /// per row. Does nothing on a surface that was not built with
    /// [`Surface::buffered`].
    pub fn flush(&self) {
        if self.back.is_null() {
            return;
        }
        let row_bytes = self.width as usize * 4;
        for y in 0..self.height {
            // SAFETY: the source is row `y` of a canvas of `width * height`
            // pixels, the destination is row `y` of a surface at least
            // `width * height` (stride `>=` width) pixels long, and the two are
            // different allocations: one is the caller's RAM, the other the
            // firmware's framebuffer.
            unsafe {
                let src = self.back.add(y as usize * self.width as usize) as *const u8;
                let dst = self.base.add(y as usize * self.stride as usize * 4);
                core::ptr::copy_nonoverlapping(src, dst, row_bytes);
            }
        }
    }

    /// Write one rectangle of the composed canvas to the framebuffer: rows
    /// `y0..y1`, columns `x0..x1`. The boot menu's countdown ticks and its
    /// selection moves redraw a small box, and sending the whole 2 M pixel
    /// frame for that would be an access it does not need.
    ///
    /// Does nothing on a surface that was not built with [`Surface::buffered`]:
    /// an unbuffered surface writes every pixel straight to the framebuffer, so
    /// there is nothing left to flush.
    pub fn flush_rect(&self, x0: u32, y0: u32, x1: u32, y1: u32) {
        if self.back.is_null() {
            return;
        }
        let x0 = x0.min(self.width);
        let x1 = x1.min(self.width);
        let y1 = y1.min(self.height);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let bytes = (x1 - x0) as usize * 4;
        for y in y0..y1 {
            // SAFETY: `x0..x1` and `y0..y1` are inside the canvas and the
            // surface (`width`, `height`, `stride >= width`), and the source
            // canvas is a different allocation from the framebuffer.
            unsafe {
                let src = self
                    .back
                    .add(y as usize * self.width as usize + x0 as usize) as *const u8;
                let dst = self
                    .base
                    .add((y as usize * self.stride as usize + x0 as usize) * 4);
                core::ptr::copy_nonoverlapping(src, dst, bytes);
            }
        }
    }

    /// Fill `x0..x1` of row `y` with `rgb`, as one run.
    pub fn row_fill(&self, y: u32, x0: u32, x1: u32, rgb: u32) {
        let x0 = x0.min(self.width);
        let x1 = x1.min(self.width);
        if y >= self.height || x1 <= x0 {
            return;
        }
        if !self.back.is_null() {
            let value = self.encode(rgb);
            // SAFETY: `back` is a canvas of `width * height` pixels, so row `y`
            // columns `x0..x1` are inside it, and a `u32` slice of a `u32`
            // canvas is aligned.
            unsafe {
                let start = y as usize * self.width as usize + x0 as usize;
                let run = core::slice::from_raw_parts_mut(self.back.add(start), (x1 - x0) as usize);
                run.fill(value);
            }
            return;
        }
        for x in x0..x1 {
            self.put(x, y, rgb);
        }
    }

    #[inline]
    fn encode(&self, rgb: u32) -> u32 {
        let r = (rgb >> 16) & 0xFF;
        let g = (rgb >> 8) & 0xFF;
        let b = rgb & 0xFF;
        if self.bgr {
            b | (g << 8) | (r << 16)
        } else {
            r | (g << 8) | (b << 16)
        }
    }

    #[inline]
    fn offset(&self, x: u32, y: u32) -> usize {
        (y as usize * self.stride as usize + x as usize) * 4
    }

    /// The pixel's index in the RAM canvas (which has no stride padding).
    #[inline]
    fn canvas_offset(&self, x: u32, y: u32) -> usize {
        y as usize * self.width as usize + x as usize
    }

    #[inline]
    pub fn put(&self, x: u32, y: u32, rgb: u32) {
        if x >= self.width || y >= self.height {
            return;
        }
        let value = self.encode(rgb);
        if !self.back.is_null() {
            // SAFETY: `back` is the caller's canvas of `width * height` pixels
            // (see `buffered`), and (x, y) is inside it.
            unsafe {
                core::ptr::write_unaligned(self.back.add(self.canvas_offset(x, y)), value);
            }
            return;
        }
        // SAFETY: `offset` is inside the surface for any in-range (x, y), and the
        // firmware handed us this range as a writable linear framebuffer.
        unsafe {
            core::ptr::write_unaligned(self.base.add(self.offset(x, y)) as *mut u32, value);
        }
    }

    #[inline]
    pub fn get(&self, x: u32, y: u32) -> u32 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        // SAFETY: as `put`.
        let value = if !self.back.is_null() {
            unsafe { core::ptr::read_unaligned(self.back.add(self.canvas_offset(x, y))) }
        } else {
            unsafe { core::ptr::read_unaligned(self.base.add(self.offset(x, y)) as *const u32) }
        };
        // Undo `encode` exactly: in RGBx8 the red byte is the low one, in BGRx8
        // it is the high one, so one of the two has to be swapped back and the
        // other is already 0x00RRGGBB. Getting this backwards blends against a
        // colour with red and blue exchanged — visible only where alpha is used.
        if self.bgr {
            value & 0x00FF_FFFF
        } else {
            ((value & 0xFF) << 16) | (value & 0xFF00) | ((value >> 16) & 0xFF)
        }
    }

    /// Blend `rgb` over the pixel with 8-bit coverage `a`.
    #[inline]
    pub fn blend(&self, x: u32, y: u32, rgb: u32, a: u32) {
        if a == 0 {
            return;
        }
        if a >= 255 {
            self.put(x, y, rgb);
            return;
        }
        let dst = self.get(x, y);
        let mix = |shift: u32| -> u32 {
            let d = (dst >> shift) & 0xFF;
            let s = (rgb >> shift) & 0xFF;
            (d * (255 - a) + s * a) / 255
        };
        self.put(x, y, (mix(16) << 16) | (mix(8) << 8) | mix(0));
    }

    /// Filled rectangle, `x0..x1` and `y0..y1` inclusive.
    pub fn rect(&self, x0: i32, y0: i32, x1: i32, y1: i32, rgb: u32) {
        if x1 < x0 || y1 < y0 {
            return;
        }
        for y in y0.max(0)..=y1.min(self.height as i32 - 1) {
            for x in x0.max(0)..=x1.min(self.width as i32 - 1) {
                self.put(x as u32, y as u32, rgb);
            }
        }
    }

    /// Filled circle with a one-pixel analytic edge, centre in pixel units.
    ///
    /// Coverage comes from the first-order expansion of the circle equation,
    /// `d - r ≈ (d² - r²) / 2r`, which needs no square root — `core` has none.
    pub fn disc(&self, cx: f64, cy: f64, r: f64, rgb: u32) {
        let x0 = floor_i(cx - r - 1.0);
        let x1 = ceil_i(cx + r + 1.0);
        let y0 = floor_i(cy - r - 1.0);
        let y1 = ceil_i(cy + r + 1.0);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f64 + 0.5 - cx;
                let dy = y as f64 + 0.5 - cy;
                let d2 = dx * dx + dy * dy;
                let coverage = 0.5 - (d2 - r * r) / (2.0 * r);
                if coverage <= 0.0 {
                    continue;
                }
                let a = (coverage.min(1.0) * 255.0) as u32;
                self.blend(x as u32, y as u32, rgb, a);
            }
        }
    }

    /// One-pixel ellipse outline, anti-aliased, over an arc range in degrees
    /// (0 = +x, 90 = down; a full 0..360 draws the closed ellipse).
    pub fn ellipse_arc(
        &self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        rgb: u32,
        alpha: u32,
        from_deg: f64,
        to_deg: f64,
    ) {
        let x0 = floor_i(cx - rx - 1.0);
        let x1 = ceil_i(cx + rx + 1.0);
        let y0 = floor_i(cy - ry - 1.0);
        let y1 = ceil_i(cy + ry + 1.0);
        let r_eff = (rx + ry) * 0.5;
        let full = (to_deg - from_deg).abs() >= 359.0;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f64 + 0.5 - cx) / rx;
                let dy = (y as f64 + 0.5 - cy) / ry;
                let q = dx * dx + dy * dy;
                let coverage = 0.5 - ((q - 1.0) * r_eff * 0.5).abs();
                if coverage <= 0.0 {
                    continue;
                }
                if !full {
                    let mut deg = atan2_deg(dy, dx);
                    if deg < 0.0 {
                        deg += 360.0;
                    }
                    let from = wrap360(from_deg);
                    let to = wrap360(to_deg);
                    let inside = if from <= to {
                        deg >= from && deg <= to
                    } else {
                        deg >= from || deg <= to
                    };
                    if !inside {
                        continue;
                    }
                }
                let a = (coverage.min(1.0) * alpha as f64) as u32;
                self.blend(x as u32, y as u32, rgb, a);
            }
        }
    }

    /// Signed distance from a pixel centre to a rounded rectangle's edge.
    pub fn rounded_rect_sdf(
        &self,
        x: i32,
        y: i32,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: f64,
    ) -> f64 {
        let cx = (x0 as f64 + x1 as f64 + 1.0) * 0.5;
        let cy = (y0 as f64 + y1 as f64 + 1.0) * 0.5;
        let hx = (x1 - x0 + 1) as f64 * 0.5 - radius;
        let hy = (y1 - y0 + 1) as f64 * 0.5 - radius;
        let qx = (x as f64 + 0.5 - cx).abs() - hx;
        let qy = (y as f64 + 0.5 - cy).abs() - hy;
        // Away from the four corner quadrants the distance is `max(qx, qy)`,
        // and the square root is only needed where both are positive — a
        // radius-sized square at each corner. The root is the expensive part
        // under emulation, so it is not evaluated for the straight runs.
        if qx > 0.0 && qy > 0.0 {
            approx_sqrt(qx * qx + qy * qy) - radius
        } else {
            qx.max(qy) - radius
        }
    }

    /// Blend `rgb` at one constant coverage `a` over `x0..x1` of row `y`.
    ///
    /// The straight sides of a rounded rectangle have the same signed distance
    /// along the whole run, so a per-pixel evaluation turns into one run.
    pub fn row_blend(&self, y: u32, x0: u32, x1: u32, rgb: u32, a: u32) {
        if a == 0 {
            return;
        }
        if a >= 255 {
            self.row_fill(y, x0, x1, rgb);
            return;
        }
        let x0 = x0.min(self.width);
        let x1 = x1.min(self.width);
        if y >= self.height || x1 <= x0 {
            return;
        }
        for x in x0..x1 {
            self.blend(x, y, rgb, a);
        }
    }

    /// Walk a rounded rectangle row by row: the straight run between the two
    /// corner zones is handed to `middle` as one span with its signed distance
    /// (`qy - r`, the same for every pixel of the run because `qx <= -2.5`
    /// there), and the `radius + 2` columns at each end to `edge` per pixel
    /// with the exact distance.
    ///
    /// This is the cost-critical path of the boot menu: under TCG a per-pixel
    /// float evaluation is thousands of cycles, and evaluating a 42-row,
    /// 998-column row twice was the whole of a key's repaint time. The pixels
    /// are the same as evaluating every one of them.
    fn rounded_rect_rows(
        &self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: f64,
        mut middle: impl FnMut(u32, f64, u32, u32),
        mut edge: impl FnMut(i32, i32, f64),
    ) {
        if x1 < x0 || y1 < y0 || self.width == 0 || self.height == 0 {
            return;
        }
        let cy = (y0 as f64 + y1 as f64 + 1.0) * 0.5;
        let hy = (y1 - y0 + 1) as f64 * 0.5 - radius;
        let zone = radius as i32 + 2;
        let last_x = x1.min(self.width as i32 - 1);
        let last_y = y1.min(self.height as i32 - 1);
        for y in y0.max(0)..=last_y {
            let qy = (y as f64 + 0.5 - cy).abs() - hy;
            // Left corner zone: [x0, x0 + zone); right: [x1 - zone + 1, x1].
            let l1 = (x0 + zone).min(x1 + 1);
            let r0 = (x1 - zone + 1).max(x0);
            if l1 < r0 {
                let sx0 = l1.max(0).min(self.width as i32) as u32;
                let sx1 = r0.min(last_x + 1).max(0) as u32;
                if sx1 > sx0 {
                    middle(y as u32, qy - radius, sx0, sx1);
                }
                let el1 = l1.min(last_x + 1);
                for x in x0.max(0)..el1 {
                    edge(x, y, self.rounded_rect_sdf(x, y, x0, y0, x1, y1, radius));
                }
                for x in r0.max(0)..=last_x {
                    edge(x, y, self.rounded_rect_sdf(x, y, x0, y0, x1, y1, radius));
                }
            } else {
                for x in x0.max(0)..=last_x {
                    edge(x, y, self.rounded_rect_sdf(x, y, x0, y0, x1, y1, radius));
                }
            }
        }
    }

    /// Rounded rectangle, filled.
    pub fn rounded_rect(&self, x0: i32, y0: i32, x1: i32, y1: i32, radius: f64, rgb: u32) {
        self.rounded_rect_rows(
            x0,
            y0,
            x1,
            y1,
            radius,
            |y, sdf, sx0, sx1| {
                let coverage = (0.5 - sdf).clamp(0.0, 1.0);
                self.row_blend(y, sx0, sx1, rgb, (coverage * 255.0) as u32);
            },
            |x, y, sdf| {
                let coverage = 0.5 - sdf;
                if coverage > 0.0 {
                    self.blend(x as u32, y as u32, rgb, (coverage.min(1.0) * 255.0) as u32);
                }
            },
        );
    }

    /// Rounded rectangle outline of `width` pixels, following the same edge.
    pub fn rounded_rect_border(
        &self,
        x0: i32,
        y0: i32,
        x1: i32,
        y1: i32,
        radius: f64,
        width: f64,
        rgb: u32,
    ) {
        let stroke = |sdf: f64| -> f64 {
            (0.5 - sdf).clamp(0.0, 1.0) - (0.5 - (sdf + width)).clamp(0.0, 1.0)
        };
        self.rounded_rect_rows(
            x0,
            y0,
            x1,
            y1,
            radius,
            |y, sdf, sx0, sx1| {
                let coverage = stroke(sdf);
                self.row_blend(y, sx0, sx1, rgb, (coverage * 255.0) as u32);
            },
            |x, y, sdf| {
                let coverage = stroke(sdf);
                if coverage > 0.0 {
                    self.blend(x as u32, y as u32, rgb, (coverage.min(1.0) * 255.0) as u32);
                }
            },
        );
    }

    /// Draw a string with its ink starting at `x_ink` and its baseline at
    /// `baseline`. Returns the ink width.
    pub fn text(
        &self,
        atlas: &Atlas,
        style: usize,
        x_ink: i32,
        baseline: i32,
        text: &str,
        rgb: u32,
    ) -> i32 {
        if style >= atlas.count {
            return 0;
        }
        // Tracking: the reference's advance ÷ cap is the one number that
        // survives a face change, so the space between glyphs is adjusted until
        // this string's mean advance matches it.
        let mut count = 0i32;
        let mut advance_sum = 0i32;
        for ch in text.chars() {
            if let Some(g) = atlas.glyph(style, ch) {
                advance_sum += g.advance;
                count += 1;
            }
        }
        if count == 0 {
            return 0;
        }
        let cap = atlas.cap(style) as i32;
        let target = (atlas.styles[style].advance_ratio as i32 * cap) / 1000;
        let tracking = target - advance_sum / count;

        let Some(first) = text.chars().next().and_then(|ch| atlas.glyph(style, ch)) else {
            return 0;
        };
        let mut pen = x_ink - first.dx;
        let start = pen;
        for ch in text.chars() {
            let Some(glyph) = atlas.glyph(style, ch) else {
                continue;
            };
            for row in 0..glyph.height {
                for col in 0..glyph.width {
                    let a = atlas.alpha(&glyph, row, col) as u32;
                    if a == 0 {
                        continue;
                    }
                    let x = pen + glyph.dx + col as i32;
                    let y = baseline + glyph.dy + row as i32;
                    if x < 0 || y < 0 {
                        continue;
                    }
                    self.blend(x as u32, y as u32, rgb, a);
                }
            }
            pen += glyph.advance + tracking;
        }
        pen - tracking - start
    }
}

// ---------------------------------------------------------------------------
// Maths the `core` of a `no_std` image does not carry
// ---------------------------------------------------------------------------

/// `atan2` in degrees without `core`'s missing float intrinsics.
///
/// Only used to decide whether a pixel belongs to a ring's arc, so a polynomial
/// approximation good to a fraction of a degree is far more than enough.
pub fn atan2_deg(y: f64, x: f64) -> f64 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = x.abs();
    let ay = y.abs();
    let (num, den) = if ax >= ay { (ay, ax) } else { (ax, ay) };
    let angle = if den == 0.0 { 0.0 } else { num / den };
    let a2 = angle * angle;
    // atan on [0,1] — Abramowitz & Stegun 4.4.49, error < 0.02 rad.
    let mut result = angle
        * (0.999_866_3
            + a2 * (-0.332_623_5
                + a2 * (0.193_778_6 + a2 * (-0.107_386_3 + a2 * 0.038_250_6))));
    if ay > ax {
        result = core::f64::consts::FRAC_PI_2 - result;
    }
    if x < 0.0 {
        result = core::f64::consts::PI - result;
    }
    let degrees = result * (180.0 / core::f64::consts::PI);
    if y < 0.0 {
        -degrees
    } else {
        degrees
    }
}

/// `floor` for the box bounds: casting truncates toward zero, so a negative
/// value needs one step down. `core` has no `f64::floor`.
pub fn floor_i(v: f64) -> i32 {
    let t = v as i32;
    if (t as f64) > v {
        t - 1
    } else {
        t
    }
}

/// `ceil`, for the same reason as [`floor_i`].
pub fn ceil_i(v: f64) -> i32 {
    let t = v as i32;
    if (t as f64) < v {
        t + 1
    } else {
        t
    }
}

/// Bring an angle in degrees into `0..360` without `f64::rem_euclid`.
pub fn wrap360(v: f64) -> f64 {
    let mut r = v;
    while r < 0.0 {
        r += 360.0;
    }
    while r >= 360.0 {
        r -= 360.0;
    }
    r
}

/// Square root of a non-negative number.
///
/// On x86-64 this is the hardware's own `sqrtsd` — one instruction, instead of
/// sixteen Newton steps each costing a division, which under TCG's software
/// floating point was the dominant cost of every anti-aliased edge.
#[cfg(target_arch = "x86_64")]
pub fn approx_sqrt(v: f64) -> f64 {
    if v <= 0.0 {
        return 0.0;
    }
    // SAFETY: SSE2 is part of the x86-64 baseline; `sqrtsd` is always present.
    unsafe {
        core::arch::x86_64::_mm_cvtsd_f64(core::arch::x86_64::_mm_sqrt_sd(
            core::arch::x86_64::_mm_set_sd(v),
            core::arch::x86_64::_mm_set_sd(v),
        ))
    }
}

/// Square root by Newton iteration, for targets without `sqrtsd`.
#[cfg(not(target_arch = "x86_64"))]
pub fn approx_sqrt(v: f64) -> f64 {
    if v <= 0.0 {
        return 0.0;
    }
    let mut guess = v * 0.5 + 0.5;
    for _ in 0..16 {
        guess = 0.5 * (guess + v / guess);
    }
    guess
}

pub fn lerp(a: u32, b: u32, t: f64) -> u32 {
    let ch = |shift: u32| -> u32 {
        let av = (a >> shift) & 0xFF;
        let bv = (b >> shift) & 0xFF;
        let mixed = av as f64 + (bv as f64 - av as f64) * t;
        mixed.clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}
