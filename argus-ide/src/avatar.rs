//! The person who speaks for ARGUS: lips that follow the sounds of the real
//! voice, a face with small uneven movements, and hands that go with the words.
//! Everything is computed here and drawn by `cpp/render/avatar.cpp`.
use super::*;
use std::sync::mpsc::{Receiver, Sender};
const SHAPES: usize = 34;
const BONES: usize = 52;
static MODEL: &[u8] = include_bytes!("../media/avatar.bin");
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pose {
    shape: [f32; SHAPES],
    turn: [[f32; 3]; BONES],
    gaze: [f32; 2],
    female: f32,
    frame: [f32; 4],
    quality: i32,
}
extern "C" {
    fn arg_avatar(model: *const u8, size: usize, bgra: *mut u8, w: i32, h: i32, pose: *const Pose) -> i32;
}
fn paint(p: &Pose, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0; w * h * 4];
    unsafe { arg_avatar(MODEL.as_ptr(), MODEL.len(), out.as_mut_ptr(), w as i32, h as i32, p) };
    // The window takes red first.
    out.chunks_exact_mut(4).for_each(|c| c.swap(0, 2));
    // The body fades out at the lower edge.
    let fade = h / 7;
    for y in h - fade..h {
        let part = (h - 1 - y) as f32 / fade as f32;
        out[y * w * 4..(y + 1) * w * 4].chunks_exact_mut(4).for_each(|c| c[3] = (c[3] as f32 * part * (2. - part)) as u8);
    }
    out
}
/// Groups of sounds that look the same on the lips.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mouth {
    Rest,
    /// p, b, m
    Closed,
    /// f, v
    Teeth,
    A,
    /// ă, â, î
    Mid,
    E,
    I,
    O,
    U,
    /// s, z, ț
    Hiss,
    /// ș, j, ce, gi
    Hush,
    /// t, d, n, l
    Tongue,
    Roll,
    /// c, g, h
    Back,
}
use Mouth::*;
/// Usual length in seconds, how loud, and how much of the sound is a hiss.
fn nature(m: Mouth) -> (f32, f32, f32) {
    match m {
        Rest => (0.12, 0., 0.3),
        Closed => (0.075, 0.42, 0.05),
        Teeth => (0.085, 0.40, 0.45),
        A => (0.095, 1., 0.12),
        Mid => (0.065, 0.80, 0.08),
        E => (0.080, 0.90, 0.16),
        I => (0.070, 0.72, 0.18),
        O => (0.085, 0.90, 0.05),
        U => (0.070, 0.70, 0.04),
        Hiss => (0.105, 0.50, 0.95),
        Hush => (0.105, 0.55, 0.80),
        Tongue => (0.060, 0.50, 0.20),
        Roll => (0.045, 0.62, 0.15),
        Back => (0.075, 0.32, 0.25),
    }
}
/// Romanian is written almost as it is spoken, so the letters give the sounds.
/// True marks a sound that starts a word.
pub fn sounds(text: &str) -> Vec<Mouth> {
    let c = text.to_lowercase().chars().collect::<Vec<_>>();
    let mut out = vec![Rest];
    let mut i = 0;
    while i < c.len() {
        let next = c.get(i + 1).copied().unwrap_or(' ');
        let after = c.get(i + 2).copied().unwrap_or(' ');
        let soft = matches!(next, 'e' | 'i');
        let m = match c[i] {
            'a' => A,
            'ă' | 'â' | 'î' => Mid,
            'e' => E,
            'i' | 'y' => {
                // The last i of a word is only a trace: pomi, lupi.
                let last = !next.is_alphabetic() && i > 0 && !"aeiouăâî".contains(c[i - 1]) && c[i - 1].is_alphabetic();
                let vowels = c[..i].iter().rev().take_while(|c| c.is_alphabetic()).any(|c| "aeiouăâî".contains(*c));
                if last && vowels {
                    i += 1;
                    continue;
                }
                I
            }
            'o' => O,
            'u' | 'w' => U,
            'p' | 'b' | 'm' => Closed,
            'f' | 'v' => Teeth,
            's' | 'z' | 'ț' | 'ţ' => Hiss,
            'ș' | 'ş' | 'j' => Hush,
            'c' | 'g' if soft => {
                // ce, ci, ge, gi. The i before another vowel is silent.
                out.push(Hush);
                if next == 'i' && "aou".contains(after) {
                    i += 1;
                }
                i += 1;
                continue;
            }
            'c' | 'g' if next == 'h' => {
                i += 1;
                Back
            }
            'x' => {
                out.push(Back);
                Hiss
            }
            'c' | 'g' | 'k' | 'q' | 'h' => Back,
            't' | 'd' | 'n' | 'l' => Tongue,
            'r' => Roll,
            ',' | ';' | ':' | '.' | '?' | '!' | '(' | ')' | '–' | '—' => Rest,
            _ => {
                i += 1;
                continue;
            }
        };
        if m != Rest || out.last() != Some(&Rest) {
            out.push(m);
        }
        i += 1;
    }
    if out.last() != Some(&Rest) {
        out.push(Rest);
    }
    out
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub at: f32,
    pub end: f32,
    pub mouth: Mouth,
}
const FRAME: f32 = 0.01;
/// Loudness from 0 to 1 and the part of the sound above 3 kHz, every 10 ms.
fn features(wave: &[i16], rate: u32) -> Vec<(f32, f32)> {
    let n = (rate as f32 * FRAME) as usize;
    if n == 0 {
        return vec![];
    }
    let k = 1. - (-std::f32::consts::TAU * 3000. / rate as f32).exp();
    let (mut a, mut b) = (0f32, 0f32);
    let mut out = wave
        .chunks(n)
        .map(|c| {
            let (mut all, mut high) = (1e-9f32, 0f32);
            for &s in c {
                let x = s as f32 / 32768.;
                a += (x - a) * k;
                b += (a - b) * k;
                all += x * x;
                high += (x - b).powi(2);
            }
            ((all / c.len() as f32).sqrt(), (high / all).min(1.))
        })
        .collect::<Vec<_>>();
    let mut sorted = out.iter().map(|f| f.0).collect::<Vec<_>>();
    sorted.sort_by(f32::total_cmp);
    let top = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(1.).max(1e-4);
    for f in &mut out {
        // 40 dB below the loud parts counts as silence.
        f.0 = (1. + 20. * (f.0 / top).max(1e-6).log10() / 40.).clamp(0., 1.);
    }
    out
}
/// Puts each sound of the sentence at its place in the voice that was really
/// made. It looks for the cheapest order of borders over the whole sentence.
pub fn align(text: &str, wave: &[i16], rate: u32) -> Vec<Cue> {
    let units = sounds(text);
    let f = features(wave, rate);
    let (n, t) = (units.len(), f.len());
    if t < n || n > 2000 || t > 12000 {
        return vec![];
    }
    // The voice may be faster or slower than usual.
    let voiced = f.iter().filter(|f| f.0 > 0.25).count() as f32 * FRAME;
    let usual = units.iter().filter(|u| **u != Rest).map(|u| nature(*u).0).sum::<f32>().max(0.05);
    let pace = (voiced / usual).clamp(0.5, 2.5);
    let cost = |u: Mouth, i: usize| {
        let (_, loud, hiss) = nature(u);
        let (e, h) = f[i];
        if u == Rest {
            return e * 3.;
        }
        let quiet = if e < 0.2 { 1.2 } else { 0. };
        (e - (0.45 + 0.5 * loud)).abs() * 1.5 + (h - hiss).abs() * 1.8 + quiet
    };
    const BIG: f32 = 1e30;
    let longest = 60usize;
    let mut best = vec![BIG; t + 1];
    best[0] = 0.;
    let mut from = vec![0u16; n * (t + 1)];
    for (k, &u) in units.iter().enumerate() {
        let mut sum = vec![0f32; t + 1];
        for i in 0..t {
            sum[i + 1] = sum[i] + cost(u, i);
        }
        let want = nature(u).0 * pace / FRAME;
        let mut next = vec![BIG; t + 1];
        for e in 1..=t {
            let most = if u == Rest { e } else { longest.min(e) };
            // A pause may be missing when the voice does not stop at a comma.
            let least = if u == Rest { 0 } else { 2 };
            for d in least..=most {
                let old = best[e - d];
                if old >= BIG {
                    continue;
                }
                let time = if u == Rest { if d > 0 { 0.3 } else { 0. } } else { let r = (d as f32 / want).ln(); r * r * 2.2 };
                let c = old + sum[e] - sum[e - d] + time;
                if c < next[e] {
                    next[e] = c;
                    from[k * (t + 1) + e] = d as u16;
                }
            }
        }
        if u == Rest && k == 0 {
            next[0] = 0.;
        }
        best = next;
    }
    if best[t] >= BIG {
        return vec![];
    }
    let mut out = vec![];
    let mut e = t;
    for k in (0..n).rev() {
        let d = from[k * (t + 1) + e] as usize;
        if d > 0 {
            out.push(Cue { at: (e - d) as f32 * FRAME, end: e as f32 * FRAME, mouth: units[k] });
        }
        e -= d;
    }
    out.reverse();
    out
}
const CLOSE: [usize; 2] = [0, 3];
const WIDE: [usize; 2] = [1, 4];
const NARROW: [usize; 2] = [2, 5];
const LOWER: [usize; 2] = [6, 10];
const OUTER: [usize; 2] = [7, 11];
const INNER: [usize; 2] = [8, 12];
const RAISE: [usize; 2] = [9, 13];
const PRESS: usize = 14;
const SMILE: usize = 15;
const DROOP: usize = 16;
const LIP_DOWN: usize = 17;
const LIP_UP: usize = 18;
const OPEN: usize = 20;
const PART: usize = 21;
const FORWARD: usize = 23;
const ROUND: usize = 24;
const STRETCH: usize = 25;
/// The lips for one sound: jaw, press, round, forward, stretch, part, lower
/// lip down, upper lip up, smile.
const LIPS: [usize; 9] = [OPEN, PRESS, ROUND, FORWARD, STRETCH, PART, LIP_DOWN, LIP_UP, SMILE];
fn lips(m: Mouth) -> [f32; 9] {
    match m {
        Rest => [0., 0.45, 0., 0., 0., 0., 0., 0., 0.],
        Closed => [0., 1., 0.05, 0., 0., 0., 0., 0., 0.],
        Teeth => [0.03, 0.30, 0., 0., 0.15, 0., 0., 0.45, 0.],
        A => [0.46, 0., 0., 0., 0., 0.15, 0.10, 0.10, 0.],
        Mid => [0.22, 0., 0., 0., 0.20, 0.20, 0.10, 0., 0.],
        E => [0.25, 0., 0., 0., 0.40, 0.25, 0.10, 0., 0.15],
        I => [0.10, 0., 0., 0., 0.60, 0.35, 0.10, 0., 0.22],
        O => [0.30, 0., 0.75, 0.15, 0., 0., 0., 0., 0.],
        U => [0.12, 0., 1., 0.28, 0., 0., 0., 0., 0.],
        Hiss => [0.04, 0., 0., 0., 0.35, 0.25, 0.32, 0., 0.05],
        Hush => [0.07, 0., 0.50, 0.55, 0., 0.10, 0.10, 0., 0.],
        Tongue => [0.14, 0., 0., 0., 0.10, 0.35, 0.05, 0., 0.],
        Roll => [0.18, 0., 0., 0., 0.10, 0.25, 0.05, 0., 0.],
        Back => [0.18, 0., 0., 0., 0.05, 0.25, 0., 0., 0.],
    }
}
/// Neighbours mix, as in speech. Closed lips are never lost between vowels.
pub fn mouth(cues: &[Cue], t: f32) -> [f32; 9] {
    let mut sum = [0f32; 9];
    let mut all = 0.;
    let mut shut = 0f32;
    let first = cues.partition_point(|c| c.end < t - 0.12);
    for c in cues[first..].iter().take_while(|c| c.at < t + 0.12) {
        let (mid, half) = ((c.at + c.end) * 0.5, ((c.end - c.at) * 0.5).min(0.12) + 0.035);
        let away = ((t - mid).abs() - ((c.end - c.at) * 0.5 - 0.12).max(0.)).max(0.) / half;
        let w = (-away * away * 1.4).exp() * if matches!(c.mouth, Closed | Teeth | U | O | Hush) { 1.6 } else { 1. };
        if c.mouth == Closed {
            shut = shut.max((-away * away * 2.2).exp());
        }
        all += w;
        for (s, v) in sum.iter_mut().zip(lips(c.mouth)) {
            *s += w * v;
        }
    }
    if all < 1e-4 {
        return lips(Rest);
    }
    let mut out = sum.map(|s| s / all);
    for (o, v) in out.iter_mut().zip(lips(Closed)) {
        *o += (v - *o) * shut * 0.9;
    }
    out
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mood {
    #[default]
    Calm,
    Listens,
    Thinks,
    Speaks,
    /// Something went wrong.
    Sorry,
}
/// Shoulder and elbow turns, wrist turn, how closed the hand is.
#[derive(Clone, Copy)]
struct Arm([f32; 3], [f32; 3], [f32; 3], f32);
const REST: Arm = Arm([0., 0., -0.75], [0., -0.8, 0.], [0., 0., 0.], 0.15);
const PALM: Arm = Arm([-0.1, 0., -0.75], [-1.0, -0.98, 0.], [0., 0., 0.], 0.05);
const EXPLAIN: Arm = Arm([-0.1, 0., -0.75], [-1.15, -1.0, 0.], [0., 0., 0.], 0.2);
const LOW: Arm = Arm([0., 0., -0.75], [-0.5, -0.2, 0.5], [-0.6, 0., 0.], 0.1);
const GESTURES: [[Arm; 2]; 7] = [[PALM, PALM], [REST, EXPLAIN], [EXPLAIN, REST], [LOW, LOW], [EXPLAIN, EXPLAIN], [REST, PALM], [REST, REST]];
fn ease(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// A slow wave that never repeats exactly.
fn drift(t: f32, seed: f32) -> f32 {
    ((t * 0.71 + seed * 5.1).sin() + (t * 1.13 + seed * 3.7).sin() * 0.6 + (t * 0.29 + seed * 9.3).sin()) / 2.6
}
fn chance(n: u32, salt: u32) -> f32 {
    let mut h = n.wrapping_mul(374761393) ^ salt.wrapping_mul(668265263);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.
}
/// What the face knows about this moment.
#[derive(Clone, Copy, Default)]
pub struct Moment<'a> {
    pub mood: Mood,
    pub energy: f32,
    pub edge: f32,
    pub cues: &'a [Cue],
    /// Place in the voice, in seconds.
    pub place: f32,
    pub question: bool,
    /// Grows with each sentence.
    pub sentence: u32,
    pub female: bool,
    /// Without movement, except the lips.
    pub still: bool,
}
/// Remembers the previous picture, so nothing jumps.
pub struct Actor {
    now: [f32; 80],
    speed: [f32; 80],
    last: Option<f32>,
    since: f32,
    mood: Mood,
    blink: f32,
    blinks: u32,
    glance: (f32, u32),
    beat: f32,
}
impl Default for Actor {
    fn default() -> Self {
        Self { now: [0.; 80], speed: [0.; 80], last: None, since: 0., mood: Mood::Calm, blink: 1.6, blinks: 0, glance: (0., 0), beat: -9. }
    }
}
impl Actor {
    pub fn pose(&mut self, t: f32, m: Moment) -> Pose {
        let first = self.last.is_none();
        let dt = self.last.map_or(1., |l| (t - l).clamp(0., 0.25));
        self.last = Some(t);
        if m.mood != self.mood {
            (self.mood, self.since) = (m.mood, t);
        }
        let (busy, talks) = (t - self.since, m.mood == Mood::Speaks);
        let life = if m.still { 0. } else { 1. };
        let mut p = Pose { shape: [0.; SHAPES], turn: [[0.; 3]; BONES], gaze: [0.; 2], female: f32::from(m.female), frame: [0.; 4], quality: 1 };
        // Lips. The sides are never quite equal.
        let l = if talks { mouth(m.cues, m.place) } else { lips(Rest) };
        // Without sounds in time, the loudness still moves the jaw.
        let l = if talks && m.cues.is_empty() { let mut l = lips(Mid); l[0] = 0.06 + 0.42 * m.energy; l } else { l };
        let loud = if talks { 0.72 + 0.45 * m.energy } else { 1. };
        for (i, v) in LIPS.iter().zip(l) {
            p.shape[*i] = v * if *i == OPEN { loud } else { 1. };
        }
        // The targets of the slow movements: brows, head, body, arms.
        let mut g = [0f32; 80];
        if talks && m.edge > 0.35 && t - self.beat > 0.55 {
            self.beat = t;
        }
        let beat = if talks { (-(t - self.beat - 0.10).powi(2) * 60.).exp() } else { 0. };
        let (brow, frown, smile, tilt, nod, look) = match m.mood {
            Mood::Calm => (0., 0., 0.16, 0., 0., [0., 0.]),
            Mood::Listens => (0.22, 0., 0.14, 0.07, 0.05, [0., 0.]),
            Mood::Thinks => (0.05, 0.28, 0., -0.05, -0.06, [0.24, 0.20]),
            Mood::Speaks => (0.06, 0., 0.10, 0., 0., [0., 0.]),
            Mood::Sorry => (0.30, 0.15, 0., 0.09, 0.10, [0., -0.10]),
        };
        let ask = if talks && m.question { 0.40 } else { 0. };
        for s in 0..2 {
            let uneven = life * drift(t * 0.7, 3. + s as f32) * 0.10 + if s == 0 { 0.05 } else { -0.03 };
            g[s] = (brow + ask + beat * 0.38 + uneven).max(0.);
            g[2 + s] = frown + life * drift(t * 0.4, 8. + s as f32).max(0.) * 0.06;
            g[4 + s] = if m.mood == Mood::Sorry { 0.5 } else { ask * 0.5 };
        }
        g[6] = smile + life * drift(t * 0.3, 1.) * 0.05;
        // Head: slow drift, a nod with the stress of the voice.
        g[7] = nod + life * (drift(t * 0.55, 0.3) * 0.030 + beat * 0.055);
        g[8] = life * drift(t * 0.45, 1.7) * if talks { 0.075 } else { 0.040 } + look[0] * 0.35;
        g[9] = tilt + life * drift(t * 0.38, 2.9) * 0.030;
        // The eyes rest on a point and jump to another.
        if t > self.glance.0 {
            self.glance.1 += 1;
            self.glance.0 = t + 0.7 + 2.4 * chance(self.glance.1, 7);
        }
        let jump = |salt| (chance(self.glance.1, salt) - 0.5) * 2. * life;
        p.gaze = [look[0] + jump(1) * 0.05 - g[8] * 0.8, look[1] + jump(2) * 0.03 + g[7] * 0.6];
        // Arms.
        let set = if talks && busy > 0.25 && !m.still { GESTURES[(chance(m.sentence, 11) * 6.99) as usize] } else { GESTURES[6] };
        for (s, a) in set.iter().enumerate() {
            let b = 12 + s * 10;
            g[b..b + 3].copy_from_slice(&a.0);
            g[b + 3..b + 6].copy_from_slice(&a.1);
            g[b + 6..b + 9].copy_from_slice(&a.2);
            g[b + 9] = a.3;
            let up = if a.1[0] < -0.1 { 1. } else { 0. };
            // The raised hand follows the voice.
            g[b + 3] += up * life * (-beat * 0.16 + drift(t * 0.9, 4. + s as f32) * 0.07);
            g[b + 4] += up * life * drift(t * 0.8, 6. + s as f32) * 0.06;
            g[b + 8] += up * life * drift(t * 0.7, 7. + s as f32) * 0.12;
        }
        for i in 0..80 {
            // Springs without overshoot. The arms are heavier than the face.
            let k: f32 = if i < 7 { 15. } else if i < 12 { 9. } else { 5.5 };
            if first || m.still {
                (self.now[i], self.speed[i]) = (g[i], 0.);
                continue;
            }
            let mut left = dt;
            while left > 0. {
                let d = left.min(0.016);
                self.speed[i] += (k * k * (g[i] - self.now[i]) - 2. * k * self.speed[i]) * d;
                self.now[i] += self.speed[i] * d;
                left -= d;
            }
        }
        let n = &self.now;
        for s in 0..2 {
            p.shape[RAISE[s]] = n[s] * 0.8 + if m.female { 0. } else { 0.14 };
            p.shape[OUTER[s]] = n[s] * 0.25;
            p.shape[LOWER[s]] = n[2 + s];
            p.shape[INNER[s]] = n[4 + s];
            p.shape[WIDE[s]] = if m.female { 0.10 } else { 0.32 } + n[s] * 0.35;
            p.shape[NARROW[s]] = n[2 + s] * 0.45 + n[6] * 0.35;
        }
        p.shape[SMILE] += n[6] * if talks { 0.5 } else { 1. };
        p.shape[DROOP] = if m.mood == Mood::Sorry { 0.18 } else { 0. };
        // Blink. One eye is a few milliseconds late.
        if t > self.blink + 0.32 {
            self.blinks += 1;
            let twice = chance(self.blinks, 5) > 0.86;
            self.blink = t + if twice { 0.05 } else { 1.5 + 3.8 * chance(self.blinks, 3) };
        }
        for s in 0..2 {
            let x = t - self.blink - s as f32 * 0.012;
            let shut = life * ease(0., 0.07, x) * (1. - ease(0.10, 0.27, x));
            p.shape[CLOSE[s]] = shut;
            p.shape[WIDE[s]] *= 1. - shut;
            p.shape[NARROW[s]] *= 1. - shut;
        }
        // Breath lifts the chest and the shoulders.
        let breath = life * (t * 1.55).sin();
        p.turn[2][0] = -0.008 * breath;
        p.turn[3][0] = 0.006 * breath;
        p.turn[1][1] = n[8] * 0.12;
        for (b, part) in [(4, 0.2), (5, 0.2), (6, 0.2), (7, 0.4)] {
            p.turn[b] = [n[7] * part, n[8] * part, n[9] * part];
        }
        for s in 0..2 {
            let (b, side, a) = (8 + s * 22, if s == 0 { 1. } else { -1. }, 12 + s * 10);
            let flip = |v: &[f32]| [v[0], v[1] * side, v[2] * side];
            p.turn[b][2] = side * 0.010 * breath;
            p.turn[b + 2] = flip(&n[a..a + 3]);
            p.turn[b + 4] = flip(&n[a + 3..a + 6]);
            p.turn[b + 6] = flip(&n[a + 6..a + 9]);
            for f in 1..5 {
                for j in 0..3 {
                    p.turn[b + 7 + f * 3 + j][0] = n[a + 9] * (0.35 + 0.12 * f as f32);
                }
            }
        }
        p
    }
}
/// Draws in its own thread. The window shows the newest finished picture.
struct Job(Pose, usize, usize);
pub struct Stage {
    pub actor: Actor,
    jobs: Option<Sender<Job>>,
    done: Option<Receiver<(Vec<u8>, usize, usize)>>,
    waits: bool,
    shown: (Vec<u8>, usize, usize),
    pub ms: u64,
    sent: Instant,
}
impl Default for Stage {
    fn default() -> Self {
        Self { actor: Actor::default(), jobs: None, done: None, waits: false, shown: (vec![], 0, 0), ms: 0, sent: Instant::now() }
    }
}
impl Stage {
    fn picture(&mut self, p: Pose, w: usize, h: usize, wait: bool, rest: u64) -> &(Vec<u8>, usize, usize) {
        if wait {
            self.shown = (paint(&p, w, h), w, h);
            return &self.shown;
        }
        if self.jobs.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<Job>();
            let (out, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                for Job(p, w, h) in rx {
                    if out.send((paint(&p, w, h), w, h)).is_err() {
                        break;
                    }
                }
            });
            (self.jobs, self.done) = (Some(tx), Some(done));
        }
        if let Some(Ok(v)) = self.done.as_ref().map(|d| d.try_recv()) {
            self.shown = v;
            self.waits = false;
            self.ms = self.sent.elapsed().as_millis() as u64;
        }
        // A slow computer gets fewer pictures and never a slow editor.
        // While the model works, the processor belongs to the model.
        let due = self.shown.0.is_empty() || self.sent.elapsed().as_millis() as u64 >= rest;
        if !self.waits && due && self.jobs.as_ref().unwrap().send(Job(p, w, h)).is_ok() {
            self.waits = true;
            self.sent = Instant::now();
        }
        &self.shown
    }
}
impl App {
    pub(crate) fn person(&self) -> bool {
        // A slow moment does not change the face, only its detail.
        !self.state.letter && !(self.pace.eco && self.pace.forced)
    }
    /// `close` shows only the face, for the narrow panel.
    pub(crate) fn draw_person(&mut self, area: render::R, t: f64, close: bool) {
        use voice::Phase;
        let v = self.talk.signal(false);
        let (cues, place) = self.talk.lips();
        let mood = match self.talk.phase {
            Phase::Speaking => Mood::Speaks,
            Phase::Hearing | Phase::Decoding => Mood::Listens,
            Phase::Waiting | Phase::Setup => Mood::Thinks,
            Phase::Idle if self.ai.busy && !self.ai.warming => Mood::Thinks,
            Phase::Idle if self.last_error() => Mood::Sorry,
            Phase::Idle => Mood::Calm,
        };
        let m = Moment {
            mood,
            energy: v.energy,
            edge: v.edge,
            cues: &cues,
            place,
            question: self.talk.line.0.trim_end().ends_with('?'),
            sentence: self.talk.line.1,
            female: self.state.voice.starts_with('F'),
            still: self.state.reduced,
        };
        let mut p = self.person.actor.pose(t as f32, m);
        // Only what the picture shows is computed.
        p.frame = if close { [3.1, -0.12, 14., 0.] } else { [1.95, -1.22, 14., 0.] };
        let slow = self.person.ms > 90 || self.pace.eco;
        p.quality = i32::from(!slow);
        let scale = if close { 1.25 } else { 1. } * if slow { 0.75 } else { 1. };
        let (w, h) = (((area.2 * scale) as usize).clamp(48, 900), ((area.3 * scale) as usize).clamp(48, 700));
        let render = self.render;
        let rest = match mood {
            Mood::Speaks | Mood::Listens => 30,
            _ if self.ai.busy => 300,
            _ if self.pace.eco => 200,
            _ => 90,
        };
        let (data, w, h) = self.person.picture(p, w, h, render, rest);
        if !data.is_empty() {
            area.rgba(data, *w, *h);
        }
    }
    fn last_error(&self) -> bool {
        self.person.ms > 0 && self.last_fail.is_some_and(|t| t.elapsed() < Duration::from_secs(6))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn romanian_letters_become_sounds() {
        assert_eq!(sounds("Mama."), [Rest, Closed, A, Closed, A, Rest]);
        assert_eq!(sounds("ceas, ghid"), [Rest, Hush, E, A, Hiss, Rest, Back, I, Tongue, Rest]);
        assert_eq!(sounds("gioc"), [Rest, Hush, O, Back, Rest]);
        assert_eq!(sounds("pomi știu"), [Rest, Closed, O, Closed, Hush, Tongue, I, U, Rest]);
    }
    #[test]
    fn lips_close_for_m_and_open_for_a() {
        let cues = [Cue { at: 0., end: 0.1, mouth: A }, Cue { at: 0.1, end: 0.17, mouth: Closed }, Cue { at: 0.17, end: 0.3, mouth: A }];
        let (a, m) = (mouth(&cues, 0.24), mouth(&cues, 0.135));
        assert!(a[0] > 0.3 && a[1] < 0.2 && m[0] < 0.08 && m[1] > 0.85, "{a:?} {m:?}");
        assert_eq!(mouth(&cues, 5.), lips(Rest));
        assert_eq!(mouth(&[], 0.), lips(Rest));
    }
    #[test]
    fn the_face_moves_smoothly_and_never_the_same_on_both_sides() {
        let mut a = Actor::default();
        let m = Moment { mood: Mood::Speaks, energy: 0.6, edge: 0.5, ..Moment::default() };
        let mut old = a.pose(0., m);
        let (mut uneven, mut blinks, mut raised) = (0, 0, 0f32);
        for i in 1..1200 {
            let sentence = i / 200;
            let p = a.pose(i as f32 / 60., Moment { sentence, ..m });
            for b in 0..BONES {
                for k in 0..3 {
                    assert!((p.turn[b][k] - old.turn[b][k]).abs() < 0.09, "os {b} la {i}");
                }
            }
            uneven += i32::from((p.shape[RAISE[0]] - p.shape[RAISE[1]]).abs() > 0.01);
            blinks += i32::from(p.shape[CLOSE[0]] > 0.9 && old.shape[CLOSE[0]] <= 0.9);
            raised = raised.max(-p.turn[12][0]).max(-p.turn[34][0]);
            old = p;
        }
        assert!(uneven > 700 && (3..14).contains(&blinks) && raised > 0.6, "{uneven} {blinks} {raised}");
        // With reduced movement only the lips follow the voice.
        let s = Moment { still: true, ..m };
        let (x, y) = (a.pose(30., s), a.pose(31.3, s));
        assert_eq!(x.turn, y.turn);
        assert_eq!(x.shape[CLOSE[0]], 0.);
    }
    #[test]
    fn the_person_is_drawn() {
        let mut p = Actor::default().pose(0., Moment::default());
        p.frame = [3.3, -0.05, 14., 0.];
        let v = paint(&p, 120, 120);
        let at = |x: usize, y: usize| &v[(y * 120 + x) * 4..][..4];
        assert_eq!((at(2, 2)[3], at(60, 60)[3]), (0, 255));
        // Skin is warm: more red than blue.
        assert!(at(60, 75)[0] > at(60, 75)[2].saturating_add(20));
        p.female = 1.;
        assert_ne!(paint(&p, 120, 120), v);
    }
    /// `ARGUS_ALINIERE` is a folder with `.wav` and `.json` files that hold the
    /// true start of every sound: `{"text": .., "sounds": [[seconds, "a"], ..]}`.
    #[test]
    #[ignore = "cere înregistrări cu timpi cunoscuți"]
    fn sounds_are_found_in_a_known_voice() -> Result<()> {
        let mut errors = vec![];
        for f in fs::read_dir(std::env::var("ARGUS_ALINIERE")?)?.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")) {
            let v: serde_json::Value = serde_json::from_slice(&fs::read(&f)?)?;
            let raw = fs::read(f.with_extension("wav"))?;
            let rate = u32::from_le_bytes(raw[24..28].try_into()?);
            let wave = raw[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>();
            let cues = align(v["text"].as_str().unwrap(), &wave, rate);
            ensure!(!cues.is_empty(), "{f:?}");
            let known = v["sounds"].as_array().unwrap().iter().map(|s| (s[0].as_f64().unwrap() as f32, s[1].as_str().unwrap().to_owned())).collect::<Vec<_>>();
            // The same groups in the same order: compare where both agree.
            let (a, b) = (cues.iter().filter(|c| c.mouth != Rest).collect::<Vec<_>>(), known);
            let names = a.iter().map(|c| format!("{:?}", c.mouth)).collect::<Vec<_>>();
            let (n, m) = (names.len(), b.len());
            let mut l = vec![vec![0u16; m + 1]; n + 1];
            for i in (0..n).rev() {
                for j in (0..m).rev() {
                    l[i][j] = if names[i] == b[j].1 { l[i + 1][j + 1] + 1 } else { l[i + 1][j].max(l[i][j + 1]) };
                }
            }
            let (mut i, mut j) = (0, 0);
            while i < n && j < m {
                if names[i] == b[j].1 {
                    errors.push((a[i].at - b[j].0) * 1000.);
                    (i, j) = (i + 1, j + 1);
                } else if l[i + 1][j] >= l[i][j + 1] {
                    i += 1
                } else {
                    j += 1
                }
            }
        }
        let mut e = errors.iter().map(|e| e.abs()).collect::<Vec<_>>();
        e.sort_by(f32::total_cmp);
        let q = |p: usize| e[e.len() * p / 100];
        println!("{} sunete · medie {:.0} ms · abatere {:.0} ms · mediana {:.0} · p90 {:.0} · p95 {:.0}", e.len(), e.iter().sum::<f32>() / e.len() as f32, errors.iter().sum::<f32>() / e.len() as f32, q(50), q(90), q(95));
        ensure!(e.len() > 200 && q(50) <= 30. && q(90) <= 90.);
        Ok(())
    }
    /// `ARGUS_FILM` holds `voce.wav` and `voce.txt`. The pictures of the whole
    /// window are written next to them, 25 every second.
    #[test]
    #[ignore = "scrie cadre pentru un film"]
    fn film_of_the_conversation() -> Result<()> {
        let dir = PathBuf::from(std::env::var("ARGUS_FILM")?);
        let raw = fs::read(dir.join("voce.wav"))?;
        let rate = u32::from_le_bytes(raw[24..28].try_into()?);
        let wave = raw[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect::<Vec<_>>();
        let text = fs::read_to_string(dir.join("voce.txt"))?;
        let cues = align(text.trim(), &wave, rate);
        ensure!(!cues.is_empty());
        let root = dir.join("proiect");
        fs::create_dir_all(&root)?;
        let mut app = App::new(root, true, true)?;
        app.state.voice = std::env::var("ARGUS_FILM_VOCE").unwrap_or("F1".into());
        app.dialogue = true;
        let mut desktop = Desktop::open(true)?;
        let mut meter = sound::Meter::default();
        let n = rate as usize / 25;
        for i in 0..wave.len() / n + 12 {
            if let Some(b) = wave.get(i * n..(i + 1) * n) {
                meter.push(b, rate, true);
                app.talk.show_line(text.trim(), cues.clone(), i as f32 / 25.);
                app.talk.line.1 = i as u32 / 60;
                app.talk.level(meter.value);
            } else {
                app.talk.phase = voice::Phase::Idle;
            }
            let t = i as f64 / 25. + 3.;
            let _ = desktop.events();
            let (w, h) = desktop.size();
            desktop.begin(t, -1., -1.);
            app.draw(w, h, t, desktop.gpu);
            desktop.end(dir.join(format!("{i:04}.png")).to_str())?;
        }
        Ok(())
    }
}
