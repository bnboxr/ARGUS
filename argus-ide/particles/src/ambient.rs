//! A sparse, moving point cloud for the editor and close-up exports.
//! All coordinates originate in the traced emblem. No raster fill or video.
//! Absolute time keeps the paths stable when the display drops a frame.
use super::{byte, ease, hill, mix, Field, View, TAU};

/// The loop never collapses to a still. Negative time is a one-shot assembly.
pub const PERIOD: f32 = 4.0;
pub const ASSEMBLY: f32 = 1.15;
pub const SEED: u32 = 0x47ac191b;

#[inline]
fn point(
    buf: &mut [[f32; 2]],
    w: usize,
    h: usize,
    x: f32,
    y: f32,
    r: f32,
    energy: f32,
    tint: usize,
) {
    // Smooth-edged disc. Conserve light as points get smaller than a pixel.
    let radius = r.max(1.05);
    let softness = (radius * 0.62).max(0.8);
    let extent = radius + 0.5 * softness;
    if x < -extent || y < -extent || x >= w as f32 + extent || y >= h as f32 + extent {
        return;
    }
    let energy = energy * (r / radius).powi(2);
    let inner = radius - 0.5 * softness;
    let inv = 1. / (extent * extent - inner * inner);
    let x0 = (x - extent).ceil().max(0.) as usize;
    let x1 = ((x + extent).floor() as usize + 1).min(w);
    let y0 = (y - extent).ceil().max(0.) as usize;
    let y1 = ((y + extent).floor() as usize + 1).min(h);
    for j in y0..y1 {
        let q = extent * extent - (j as f32 - y).powi(2);
        for i in x0..x1 {
            let a = ((q - (i as f32 - x).powi(2)) * inv).clamp(0., 1.);
            buf[j * w + i][tint] += energy * a * (0.72 + 0.28 * a);
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Voice {
    pub energy: f32,
    pub bass: f32,
    pub body: f32,
    pub air: f32,
    pub edge: f32,
    pub reply: bool,
    pub phase: f32,
}
impl Field {
    pub(super) fn ambient(&self, w: usize, h: usize, seconds: f32, view: View) -> Vec<u8> {
        self.responding(w, h, seconds, view, Voice::default())
    }
    pub fn responding(&self, w: usize, h: usize, seconds: f32, view: View, v: Voice) -> Vec<u8> {
        let mark = view == View::Mark;
        let level = v.energy.clamp(0., 1.);
        let direction = if v.reply { -1. } else { 1. };
        let pull = level * (0.6 + 0.4 * v.body);
        let opaque = matches!(view, View::Film | View::Mono);
        let (aw, ah) = if mark {
            (420., 326.)
        } else if opaque {
            (802., 578.)
        } else {
            (686., 543.)
        };
        let s = (w as f32 / aw).min(h as f32 / ah);
        let cx = w as f32 * 0.5;
        let cy = h as f32 * 0.5
            + s * if mark {
                100.5
            } else if view == View::Lockup {
                0.
            } else {
                29.
            };
        // At thumbnail sizes, reduce count and exaggerate subpixel travel
        // slightly. This keeps individual points readable against the editor.
        let small = 1. - ease(0.24, 1.27, s);
        let count = (11800. * (s / 1.35).min(1.).powf(1.58)).max(810.) as usize;
        let mut ink = vec![[0.0f32; 2]; w * h];
        let t = TAU * seconds.rem_euclid(PERIOD) / PERIOD;
        let pulse = 0.91 - 0.132 * (2. * t - 0.26).cos() - 0.07 * t.sin();
        let pocket = hill((seconds.rem_euclid(PERIOD) - 2.15) / 0.49);
        let sweep = (seconds.rem_euclid(PERIOD) - 2.15) * 805.;
        let settle = (seconds + ASSEMBLY) / ASSEMBLY;
        for g in self.grains.iter().take(count) {
            if mark && g.part != 0 {
                continue;
            }
            // Individual 3D orbits, with a much slower flow shared by nearby
            // particles. All frequencies are integer harmonics of the loop.
            let a = g.seed * TAU;
            let f = 2. + (g.k * 5.).floor();
            let b = f * t + a;
            let c = (9. - f) * t + g.z * 3.48 + g.a;
            let (sn, cs) = b.sin_cos();
            let (sv, cv) = c.sin_cos();
            let flow = t + g.x * 0.027 + g.y * 0.019;
            let dx = 0.74 * flow.sin() + 0.32 * (2. * flow - t * 3.).sin();
            let dy = 0.60 * (t * 2. - g.x * 0.018 + g.y * 0.014).cos();
            let amplitude = (1.10 + 1.53 * g.hot + small * 1.12) * (1. - 0.28 * g.part as f32);
            let ripple = pocket * hill((g.x + g.y * 0.41 - sweep) / 177.);
            let opening = if seconds < 0. {
                1. - ease(0.06 + g.seed * 0.18, 0.68 + g.k * 0.28, settle)
            } else {
                0.
            };
            let departure = opening * (14. + 48. * g.k) * (0.42 + 0.58 * g.seed);
            let lane = 0.014 * g.y + 0.007 * g.x.abs() + 0.24 * g.z;
            let crest = (lane * 2.6 - v.phase * direction).sin();
            let timbre = (0.018 * g.x + 0.009 * g.y + g.a + v.phase * 0.71).cos();
            let kick = (2.6 * v.bass + 4. * v.body) * crest + v.edge * 3.2;
            let spark = v.air * (1. + g.hot * 2.);
            let z = g.z * 0.8
                + 0.34 * sv
                + 0.14 * cs
                + 0.3 * ripple
                + level * (2.5 * crest + 0.8 * timbre);
            let perspective = 1. / (1. - 0.005 * z);
            let x = g.x
                + amplitude * (cs + 0.57 * sv + dx)
                + ripple * (1.8 + 5.2 * g.z)
                + departure * (g.z - 0.39);
            let y = g.y + amplitude * (cv + 0.47 * sn + dy) + ripple * (2.1 * cs - 1.2)
                - departure * (0.5 * sn + 0.58);
            let x = x
                + pull * g.x * 0.026
                + direction * (kick * 0.48 + timbre * 2.6 * level)
                + g.z * spark * (1.9 + g.seed);
            let y = y
                + pull * (g.y + 100.) * 0.034
                + kick * ((g.y + 104.) * 0.0053 + 0.45)
                + spark * sv
                - 1.6 * v.edge;
            let x = cx + x * s * perspective;
            let y = cy + (y + 28.) * s * perspective - 28. * s;
            let strength = (0.45 + 0.50 * g.k + 0.15 * g.seed)
                * (1.0 + 0.19 * sn + 0.14 * cv)
                * (1. + 0.12 * z)
                * (1. + 0.16 * ripple)
                * (1. - 0.52 * opening)
                * (1. + 0.60 * level + 0.30 * crest * level + 0.34 * v.edge);
            let radius = (s * (0.74 + 0.80 * (g.z * 0.5 + 0.5) + 0.58 * g.hot) * (1. + 0.08 * sn))
                .max((0.42 + 0.39 * g.k) * (1. + 0.24 * small));
            let ratio = if view == View::Lockup { 0.55 } else { 0.58 };
            let gleam = (view != View::Mono && g.seed > ratio) as usize;
            let sheen = hill((g.x - 0.42 * g.y - 292. * (t - 0.45).sin()) / 55.);
            let spec = if g.k > 0.85 {
                sheen * (g.k - 0.85) * 6.67
            } else {
                0.
            };
            point(
                &mut ink,
                w,
                h,
                x,
                y,
                radius,
                strength * pulse * (1. + 0.24 * sheen + spec),
                gleam,
            );
            if spec > 0.2 && !opaque {
                point(&mut ink, w, h, x, y, 3.8 * radius, 0.047 * spec, 1);
                point(&mut ink, w, h, x, y, 1.55 * radius, 0.29 * spec, 1);
            }
        }
        let mut rgba = vec![0; 4 * w * h];
        let base = if opaque { [4, 4, 4, 255] } else { [0, 0, 0, 0] };
        for ([white, accent], pixel) in ink.into_iter().zip(rgba.chunks_exact_mut(4)) {
            let total = white + accent;
            if total < 0.001 {
                pixel.copy_from_slice(&base);
                continue;
            }
            // Only the grains carry colour. Empty space stays transparent
            // in the IDE. No halo, underline, or opaque silhouette behind it.
            let blend = accent / total;
            let alpha = total * if opaque { 0.81 } else { 1.25 };
            let alpha = alpha / (1. + 0.67 * alpha);
            let alpha = alpha.min(0.95);
            let lumen = mix(if v.reply { 188. } else { 175. }, 255., blend) + 18. * level;
            let rgb = [lumen.min(255.); 3];
            if opaque {
                for j in 0..3 {
                    pixel[j] = byte(mix(base[j] as f32, rgb[j], alpha) + 0.5);
                }
                pixel[3] = 255;
            } else {
                pixel.copy_from_slice(&[
                    byte(rgb[0]),
                    byte(rgb[1]),
                    byte(rgb[2]),
                    byte(255. * alpha + 0.5),
                ]);
            }
        }
        // The small signature uses the original traced spans, kept out of the editor mark.
        if view == View::Lockup && w > 460 {
            let fade = ease(0.10, 1.3, seconds);
            for span in self.runs.iter().filter(|s| s.part == 2) {
                let x0 = (cx + span.x * s).max(0.);
                let x1 = (cx + span.r * s).min(w as f32);
                let top = (cy + span.y * s).max(0.);
                let bot = (cy + (span.y + 1.) * s).min(h as f32);
                for y in top as usize..bot.ceil() as usize {
                    for x in x0 as usize..x1.ceil() as usize {
                        let dx = (x1.min(x as f32 + 1.) - x0.max(x as f32)).max(0.);
                        let dy = (bot.min(y as f32 + 1.) - top.max(y as f32)).max(0.);
                        let p = (y * w + x) * 4;
                        let a = rgba[p + 3] as f32 + dx * dy * fade * 151.;
                        rgba[p..p + 4].copy_from_slice(&[232, 232, 232, byte(a.min(171.))]);
                    }
                }
            }
        }
        rgba
    }
}
