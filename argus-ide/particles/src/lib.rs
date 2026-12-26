//! ARGUS. One analytic particle field for native icons, the workspace and film.
//! Positions are in artwork coordinates. Motion is periodic and frame-rate
//! independent. No video, image sequence, network or system metrics are inputs.
#[path = "ambient.rs"]
mod ambient;
#[allow(unused_imports)]
pub use self::ambient::{Voice, ASSEMBLY, PERIOD, SEED};
use std::f32::consts::TAU;
const RUNS: &[u8] = include_bytes!("argus.spans");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Film,
    Mono,
    Cinema,
    Poster,
    Lockup,
    Mark,
    Icon,
    Word,
}
struct Rng(u32);
impl Rng {
    fn u(&mut self) -> f32 {
        let mut a = self.0;
        a ^= a << 13;
        a ^= a >> 17;
        a ^= a << 5;
        self.0 = a;
        (a >> 8) as f32 / 16777216.
    }
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn ease(a: f32, b: f32, t: f32) -> f32 {
    let v = ((t - a) / (b - a)).clamp(0., 1.);
    v * v * (3. - 2. * v)
}
fn hill(x: f32) -> f32 {
    let t = (1. - x * x).max(0.);
    t * t * t
}
fn byte(x: f32) -> u8 {
    x.clamp(0., 255.) as u8
}
#[derive(Clone, Copy)]
struct Span {
    x: f32,
    r: f32,
    y: f32,
    part: u8,
}
struct Grain {
    x: f32,
    y: f32,
    a: f32,
    k: f32,
    seed: f32,
    z: f32,
    start: f32,
    part: u8,
    hot: f32,
}
pub struct Field {
    runs: Vec<Span>,
    grains: Vec<Grain>,
    dust: Vec<[f32; 5]>,
}
impl Field {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng(seed | 1);
        let mut runs = Vec::new();
        let mut grains = Vec::new();
        for row in RUNS.chunks_exact(6) {
            let at = |i: usize| u16::from_le_bytes([row[i], row[i + 1]]) as f32;
            let y = at(0) - 1039.;
            let s = Span {
                x: at(2) / 16. - 472.5,
                r: at(4) / 16. - 472.5,
                y,
                part: if y < 50. {
                    0
                } else if y < 200. {
                    1
                } else {
                    2
                },
            };
            runs.push(s);
            if s.part == 2 {
                continue;
            }
            let count = ((s.r - s.x) * 0.82 + rng.u()) as usize;
            for i in 0..count {
                let x = mix(s.x, s.r, (i as f32 + rng.u()) / count as f32);
                let y = s.y + rng.u();
                let a = (y + 62.).atan2(x);
                let k = rng.u();
                let seed = rng.u();
                let z = rng.u() * 2. - 1.;
                let start = if s.part == 0 {
                    0.06 + 0.46 * (x / 380. + 0.5) + 0.4 * seed + 0.18 * (y / 260. + 0.55)
                } else {
                    1.28 + 0.72 * (x / 590. + 0.5) + seed * 0.42
                };
                grains.push(Grain {
                    x,
                    y,
                    a,
                    k,
                    seed,
                    z,
                    start,
                    part: s.part,
                    hot: rng.u().powi(5),
                });
            }
        }
        // A deterministic shuffle lets lower-power views use a representative subset.
        for i in (1..grains.len()).rev() {
            let j = (rng.u() * (i + 1) as f32) as usize;
            grains.swap(i, j);
        }
        let dust = (0..4400)
            .map(|_| [rng.u(), rng.u(), rng.u(), rng.u(), rng.u()])
            .collect();
        Self { runs, grains, dust }
    }
    pub fn draw(&self, w: usize, h: usize, seconds: f32, view: View) -> Vec<u8> {
        if matches!(view, View::Film | View::Mono | View::Mark | View::Lockup) {
            return self.ambient(w, h, seconds, view);
        }
        let film = matches!(view, View::Cinema | View::Poster);
        let icon = view == View::Icon;
        let mark = icon;
        let word = view == View::Word;
        let animated = !icon && !word;
        let t = if animated {
            seconds.rem_euclid(10.)
        } else {
            5.7
        };
        let phase = TAU * t / 10.;
        let scale = if mark {
            (w as f32 / 410.).min(h as f32 / 322.)
        } else if word {
            (w as f32 / 594.).min(h as f32 / 86.)
        } else {
            (w as f32 / 725.).min(h as f32 / if film { 672. } else { 529. })
        };
        let scale = scale
            * if film {
                1. + 0.021 * (phase + 0.55).cos()
            } else {
                1.
            };
        let center_x = w as f32 * 0.5;
        let center_y = h as f32 * 0.5
            + (if mark {
                100.5
            } else if word {
                -137.
            } else if film {
                -9.
            } else {
                1.
            }) * scale;
        let mut p = Plane::new(w, h);
        let mut signature = Vec::<Span>::new();
        let burst = 1. - ease(7.84, 9.98, t);
        let sweep = -395. + (t - 3.85) * 452.;
        let wave = 7.6 * (phase - 3.67);
        let mut line_seed = Rng(34687);
        for s in &self.runs {
            if (mark && s.part != 0) || (word && s.part != 1) {
                continue;
            }
            if s.part == 2 {
                if w > 395 {
                    signature.push(*s)
                }
                continue;
            }
            let a = (center_x + s.x * scale).max(0.);
            let b = (center_x + s.r * scale).min(w as f32);
            let y0 = (center_y + s.y * scale).max(0.);
            let y1 = (center_y + (s.y + 1.) * scale).min(h as f32);
            let band = if s.part == 0 { 0. } else { 0.78 };
            let locked = ease(2.15 + band, 4.2 + band, t) * ease(8.92, 7.63, t);
            let scatter = if animated { 0.045 + 0.14 * locked } else { 1. };
            let streak = 0.76 + 0.23 * line_seed.u();
            let y = s.y;
            for i in y0 as usize..(y1.ceil() as usize).min(h) {
                let dy = y1.min(i as f32 + 1.) - y0.max(i as f32);
                for j in a as usize..(b.ceil() as usize).min(w) {
                    let x = (j as f32 - center_x) / scale;
                    let dx = b.min(j as f32 + 1.) - a.max(j as f32);
                    let edge = (x - s.x).min(s.r - x);
                    let light = hill((x + 0.39 * y - sweep) / 94.);
                    let ripple = hill((x - 0.58 * y - wave * 26.) / 72.) * hill((t - 6.24) / 1.06);
                    let cover = if animated {
                        locked * (0.075 + 0.44 * light + 0.14 * hill(edge / 1.6) + 0.07 * ripple)
                            + scatter * ease(s.part as f32 + 0.4, 2.1 + s.part as f32, t) * burst
                    } else {
                        1.22 + 0.25 * hill(edge / 2.) + 0.24 * (1. - (x / 420. + 0.5))
                    };
                    p.f[i * w + j] += dx * dy * cover * (if animated { streak } else { 1. });
                }
            }
        }
        if animated {
            let total = (self.grains.len() as f32 * (0.13 + 0.87 * scale.min(1.0))) as usize;
            let intensity = if film {
                1.
            } else {
                0.67 + 0.32 * scale.min(1.)
            };
            for g in &self.grains[..total] {
                if mark && g.part != 0 {
                    continue;
                }
                let u = ease(g.start, g.start + 1.93 + g.k * 0.38, t);
                let release = ease(7.67 + 0.66 * g.seed + 0.41 * (g.x / 370. + 0.5), 9.98, t);
                let free = 1. - u + release;
                let locked = 1. - free;
                let angle = g.a + free * (2.25 + g.seed * 1.35) + phase * 2.;
                let r = (250. + g.k * 545.) * free;
                let (s, c) = angle.sin_cos();
                let drift = free * (1. - free);
                let flicker = (phase * (3. + (g.k * 4.).floor()) + g.a + g.seed * TAU).sin();
                let lift = hill((g.x + g.y * 0.45 - ((t - 6.36) * 336.)) / 167.)
                    * hill((t - 6.32) / 1.15)
                    * g.hot;
                let noise = (g.z * 0.8 + 0.4 * flicker) * (0.9 + 9. * drift);
                let z = g.z * (10. + free * 460.) + 126. * drift * s + lift * 130.;
                let perspective = 1250. / (1250. - z);
                let px =
                    (g.x + c * r + drift * (100. * g.z - 100.) + noise + lift * (38. + g.z * 69.))
                        * perspective;
                let py = (g.y
                    + r * s * (0.32 + 0.31 * g.k)
                    + drift * (g.x * 0.19 + g.z * 95.)
                    + noise * 0.65
                    - lift * (44. + g.seed * 97.))
                    * perspective;
                let x = center_x + px * scale;
                let y = center_y + py * scale;
                let highlight = hill((g.x + 0.39 * g.y - sweep) / 81.);
                let size =
                    ((0.34 + 0.29 * g.hot + 0.17 * (1. - g.k)) * scale * perspective).max(0.53);
                let flare = (0.18 + 0.99 * g.hot + 0.31 * g.seed)
                    * (0.94 + 0.33 * flicker)
                    * (0.33 + locked * 0.85 + 1.56 * highlight + 0.48 * lift)
                    * intensity;
                let power = flare * (0.18 + 0.82 * ease(0., 0.46, locked) + 0.51 * g.hot * free);
                if free > 0.096 && g.k > 0.73 && film {
                    let d = scale * (free * 4. + drift * 46.) * (0.23 + g.hot);
                    p.streak(x, y, -s * d, c * d * 0.52, size, power * 0.58);
                } else {
                    p.spark(x, y, size, power);
                }
                if g.hot > 0.989 && film && flicker > 0.4 {
                    let e = power * hill((flicker - 1.) / 0.6);
                    p.spark(x, y, size * 2.7, e * 0.58);
                    p.streak(x - 6. * scale, y, 12. * scale, 0., 0.62, e * 0.34);
                }
            }
            if film || !mark {
                for &[a, b, k, z, s] in self.dust.iter().take(if film { 4400 } else { 240 }) {
                    let theta = a * TAU + phase * if z < 0.7 { 1. } else { -1. } + k * 0.3;
                    let (sn, cs) = theta.sin_cos();
                    let d = 185. + 450. * b;
                    let r = d + 24. * (phase * 3. + s * TAU).sin();
                    let x = center_x + r * cs * scale;
                    let y = center_y
                        + ((0.42 + z * 0.58) * r * sn - 35. * cs
                            + 25. * (phase * 2. + k * TAU).sin())
                            * scale;
                    let size = (0.18 + 0.69 * k.powi(9) + z.powi(26) * 1.95) * scale;
                    let strength = (0.07 + 0.48 * s.powi(7))
                        * (0.6 + 0.35 * (phase * 3. + a * 148.).cos())
                        * (1. - 0.65 * z.powi(18));
                    p.spark(x, y, size.max(0.54), strength);
                }
            }
            if film {
                // A nest of moving field lines. Every streamline is sampled
                // separately; their intersections produce the bright knots.
                let mut rng = Rng(91237);
                for n in 0..56 {
                    let strand = n as f32 / 56.;
                    let offset = (strand - 0.5) * 2.;
                    let speed = if n % 3 == 0 { 1. } else { 2. };
                    let amp = 0.3 + 0.7 * rng.u();
                    for i in 0..w {
                        let u = i as f32 / w as f32;
                        let a = TAU * u;
                        let y = h as f32 * 0.917
                            + scale
                                * (22. * (a * 1.21 + phase - 0.67).sin()
                                    + 11. * (a * 1.96 - phase * 2. + 1.7).sin()
                                    + offset
                                        * (7. + 28. * (a * 0.96 + phase * speed + 1.75).cos())
                                    + offset * offset * 11. * (a * 2.4 - phase).sin());
                        let plume = hill((u - 0.5) / 0.55);
                        let focus = 0.14 + 0.86 * hill((u - 0.52 - 0.29 * phase.sin()) / 0.34);
                        let e = amp
                            * (0.018 + 0.29 * hill(offset / 0.19))
                            * (0.4 + focus)
                            * (0.56 + 0.44 * plume);
                        p.spark(i as f32, y, 0.86 * scale, e);
                        if rng.u() < 0.034 {
                            p.spark(
                                i as f32,
                                y + scale * (rng.u() - 0.5) * 52.,
                                0.52 + 0.8 * rng.u(),
                                e * 7.,
                            );
                        }
                    }
                }
            }
        }
        let mut rgba = p.develop(film, scale, animated, phase);
        let reveal = ease(3.71, 4.72, t) * ease(8.08, 7.46, t);
        if reveal > 0. {
            for s in signature {
                let a = (center_x + s.x * scale).max(0.);
                let b = (center_x + s.r * scale).min(w as f32);
                let y0 = (center_y + s.y * scale).max(0.);
                let y1 = (center_y + (s.y + 1.) * scale).min(h as f32);
                for i in y0 as usize..(y1.ceil() as usize).min(h) {
                    for j in a as usize..(b.ceil() as usize).min(w) {
                        let area = (y1.min(i as f32 + 1.) - y0.max(i as f32))
                            * (b.min(j as f32 + 1.) - a.max(j as f32));
                        let alpha = (area * reveal * 1.25).clamp(0., 1.);
                        let k = 4 * (i * w + j);
                        for (n, v) in [233., 233., 233., 255.].iter().enumerate() {
                            rgba[k + n] = byte(mix(rgba[k + n] as f32, *v, alpha));
                        }
                    }
                }
            }
        }
        rgba
    }
}
struct Plane {
    w: usize,
    h: usize,
    f: Vec<f32>,
}
impl Plane {
    fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            f: vec![0.; w * h],
        }
    }
    #[inline]
    fn spark(&mut self, x: f32, y: f32, r: f32, e: f32) {
        if e < 0.002 || x < 0. || y < 0. || x >= self.w as f32 - 1. || y >= self.h as f32 - 1. {
            return;
        }
        if r < 0.8 {
            let i = y as usize * self.w + x as usize;
            let (dx, dy) = (x.fract(), y.fract());
            let e = e * r * 2.25;
            self.f[i] += e * (1. - dx) * (1. - dy);
            self.f[i + 1] += e * dx * (1. - dy);
            self.f[i + self.w] += e * (1. - dx) * dy;
            self.f[i + self.w + 1] += e * dx * dy;
        } else {
            let r = r.min(12.);
            let inv = 1. / (r * r);
            for j in (y - r) as usize..=((y + r) as usize).min(self.h - 1) {
                let d = (j as f32 - y).powi(2) * inv;
                for i in (x - r) as usize..=((x + r) as usize).min(self.w - 1) {
                    let f = (1. - (i as f32 - x).powi(2) * inv - d).max(0.);
                    self.f[j * self.w + i] += e * 1.45 * f;
                }
            }
        }
    }
    fn streak(&mut self, x: f32, y: f32, dx: f32, dy: f32, r: f32, e: f32) {
        let n = (dx.abs().max(dy.abs()) as usize + 1).min(46);
        for i in 0..n {
            let q = i as f32 / n as f32;
            self.spark(x + dx * q, y + dy * q, r, e * (1. - q * 0.84));
        }
    }
    fn develop(self, film: bool, s: f32, animated: bool, t: f32) -> Vec<u8> {
        let (w, h) = (self.w, self.h);
        let mut rgba = vec![0; 4 * w * h];
        let block = if w > 900 { 5 } else { 3 };
        let (bw, bh) = (w.div_ceil(block), h.div_ceil(block));
        let mut sm = vec![0.; bw * bh];
        let mult = 1. / (block * block) as f32;
        for (i, row) in self.f.chunks_exact(w).enumerate() {
            for (j, p) in row.iter().enumerate() {
                sm[(i / block) * bw + j / block] += p * mult;
            }
        }
        let b1 = blur(&sm, bw, bh, (s * 1.37).round().max(1.) as usize);
        let b2 = blur(&b1, bw, bh, (s * 6.5).round().max(2.) as usize);
        let b3 = blur(&b2, bw, bh, (s * 17.).round().max(5.) as usize);
        let mut rng = Rng(78403);
        for y in 0..h {
            let v = y as f32 / h as f32;
            let fy = ((y as f32 + 0.5) / block as f32 - 0.5).max(0.);
            let j = fy as usize * bw;
            let j2 = (j + bw).min((bh - 1) * bw);
            for x in 0..w {
                let u = x as f32 / w as f32;
                let pos = y * w + x;
                let direct = self.f[pos];
                let fx = ((x as f32 + 0.5) / block as f32 - 0.5).max(0.);
                let i = fx as usize;
                let i2 = (i + 1).min(bw - 1);
                let at = |a: &[f32]| {
                    mix(
                        mix(a[j + i], a[j + i2], fx.fract()),
                        mix(a[j2 + i], a[j2 + i2], fx.fract()),
                        fy.fract(),
                    )
                };
                let glow = if animated {
                    at(&b1) * 0.17 + at(&b2) * 0.105 + at(&b3) * 0.13
                } else {
                    0.
                };
                let haze = if film {
                    hill((u - 0.5) / 0.8) * hill((v - 0.51) / 0.84)
                } else {
                    0.
                };
                let grain = if film { (rng.u() - 0.5) * 3.2 } else { 0. };
                let warm = if film {
                    4. * haze * (1. + 0.39 * ((u * 12. + t).sin() + v * 3.).cos())
                } else {
                    0.
                };
                let glow = glow * 0.45;
                let q = direct + glow * 0.61;
                let light = 255. * (direct * 1.35 + glow * 1.63).min(1.) + warm;
                let a = if film {
                    1.
                } else if !animated {
                    (direct * 0.94).min(1.)
                } else {
                    (light / 255.).min(1.)
                };
                let luminance = if film {
                    light + 3. + grain + 1.25 * haze
                } else if animated {
                    174. + 81. * q.min(1.)
                } else {
                    241. + 14. * q.min(1.)
                };
                let rgb = [luminance; 3];
                rgba[4 * pos..4 * pos + 4].copy_from_slice(&[
                    byte(rgb[0]),
                    byte(rgb[1]),
                    byte(rgb[2]),
                    byte(255. * a),
                ]);
            }
        }
        rgba
    }
}
fn blur(p: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = p.to_vec();
    let mut b = vec![0.; w * h];
    for _ in 0..2 {
        for (ww, hh) in [(w, h), (h, w)] {
            for y in 0..hh {
                let row = &a[y * ww..(y + 1) * ww];
                let mut acc: f32 = row[..r.min(ww)].iter().sum();
                for x in 0..ww {
                    if x + r < ww {
                        acc += row[x + r]
                    }
                    b[x * hh + y] = acc / (2 * r + 1) as f32;
                    if x >= r {
                        acc -= row[x - r]
                    }
                }
            }
            std::mem::swap(&mut a, &mut b);
        }
    }
    a
}
