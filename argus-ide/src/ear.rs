//! Listening without recording: the wake phrase and speech over the reply.
//! Works on 16 kHz blocks in memory. No I/O, no device access.
use std::{collections::VecDeque, f32::consts::PI, ffi::CString};
extern "C" {
    fn arg_wake(folder: *const std::ffi::c_char, mel: *const f32, fresh: bool) -> f32;
}
const SIZE: usize = 512;
const WINDOW: usize = 400;
const HOP: usize = 160;
const MEL: usize = 80;
const BLOCK: usize = 45;
/// In-place radix-2 transform of SIZE points.
fn fft(re: &mut [f32; SIZE], im: &mut [f32; SIZE]) {
    let mut j = 0;
    for i in 1..SIZE {
        let mut bit = SIZE >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= SIZE {
        let (s, c) = (-2. * PI / len as f32).sin_cos();
        for start in (0..SIZE).step_by(len) {
            let (mut wr, mut wi) = (1f32, 0f32);
            for k in start..start + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * wr - im[m] * wi, re[m] * wi + im[m] * wr);
                re[m] = re[k] - tr;
                im[m] = im[k] - ti;
                re[k] += tr;
                im[k] += ti;
                (wr, wi) = (wr * c - wi * s, wr * s + wi * c);
            }
        }
        len <<= 1;
    }
}
fn power(re: &mut [f32; SIZE]) -> [f32; SIZE / 2 + 1] {
    let mut im = [0.; SIZE];
    fft(re, &mut im);
    std::array::from_fn(|i| re[i] * re[i] + im[i] * im[i])
}
/// Kaldi-compatible log-mel filters, as used to train the wake model.
struct Bank {
    window: [f32; WINDOW],
    filters: Vec<(usize, Vec<f32>)>,
    tail: VecDeque<f32>,
}
impl Bank {
    fn new() -> Self {
        let mel = |f: f32| 1127. * (1. + f / 700.).ln();
        let (low, high) = (mel(20.), mel(7600.));
        let step = (high - low) / (MEL + 1) as f32;
        let filters = (0..MEL)
            .map(|b| {
                let left = low + b as f32 * step;
                let (center, right) = (left + step, left + 2. * step);
                let mut first = 0;
                let mut w = vec![];
                for i in 0..SIZE / 2 {
                    let m = mel(i as f32 * 16000. / SIZE as f32);
                    if m > left && m < right {
                        if w.is_empty() {
                            first = i;
                        }
                        w.push(if m <= center {
                            (m - left) / step
                        } else {
                            (right - m) / step
                        });
                    }
                }
                (first, w)
            })
            .collect();
        Self {
            window: std::array::from_fn(|i| {
                (0.5 - 0.5 * (2. * PI * i as f32 / (WINDOW - 1) as f32).cos()).powf(0.85)
            }),
            filters,
            tail: std::iter::repeat_n(0., 120).collect(),
        }
    }
    fn push(&mut self, s: &[f32], out: &mut VecDeque<[f32; MEL]>) {
        self.tail.extend(s);
        while self.tail.len() >= WINDOW {
            let mut re = [0f32; SIZE];
            for (r, v) in re.iter_mut().zip(self.tail.iter().take(WINDOW)) {
                *r = *v;
            }
            let mean = re[..WINDOW].iter().sum::<f32>() / WINDOW as f32;
            for v in &mut re[..WINDOW] {
                *v -= mean;
            }
            for i in (1..WINDOW).rev() {
                re[i] -= 0.97 * re[i - 1];
            }
            re[0] -= 0.97 * re[0];
            for (v, w) in re.iter_mut().zip(self.window) {
                *v *= w;
            }
            let p = power(&mut re);
            out.push_back(std::array::from_fn(|b| {
                let (first, w) = &self.filters[b];
                w.iter()
                    .zip(&p[*first..])
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    .max(f32::EPSILON)
                    .ln()
            }));
            self.tail.drain(..HOP);
        }
    }
}
/// Detects "Hey ARGUS" in a continuous 16 kHz signal.
pub struct Wake {
    folder: CString,
    bank: Bank,
    frames: VecDeque<[f32; MEL]>,
    fresh: bool,
}
impl Wake {
    pub const THRESHOLD: f32 = 0.2;
    pub fn new(folder: CString) -> Self {
        Self {
            folder,
            bank: Bank::new(),
            frames: VecDeque::new(),
            fresh: true,
        }
    }
    /// Best phrase score completed in this signal, or None when the model fails.
    pub fn push(&mut self, s: &[f32]) -> Option<f32> {
        self.bank.push(s, &mut self.frames);
        let mut best = 0f32;
        while self.frames.len() >= BLOCK {
            let mel: Vec<f32> = self.frames.iter().take(BLOCK).flatten().copied().collect();
            let score = unsafe { arg_wake(self.folder.as_ptr(), mel.as_ptr(), self.fresh) };
            self.fresh = false;
            if score < 0. {
                return None;
            }
            best = best.max(score);
            self.frames.drain(..32);
        }
        Some(best)
    }
}
const BANDS: usize = 16;
const FRAME: usize = 320;
/// Frames of microphone delay, so the loudspeaker position may be late.
const AHEAD: usize = 5;
/// Frames of room echo still explained by the reply.
const ECHO: usize = 14;
type Levels = [f32; BANDS];
/// Finds a person speaking over the reply. The expected echo is learned per band
/// from what the loudspeaker plays, so ARGUS does not interrupt itself.
pub struct Overlap {
    window: [f32; FRAME],
    edges: [usize; BANDS + 1],
    speaker: Vec<f32>,
    played: VecDeque<Levels>,
    microphone: Vec<f32>,
    heard: VecDeque<Levels>,
    coupling: Levels,
    noise: Levels,
    learned: usize,
    recent: VecDeque<bool>,
}
impl Overlap {
    pub fn new() -> Self {
        Self {
            window: std::array::from_fn(|i| 0.5 - 0.5 * (2. * PI * i as f32 / FRAME as f32).cos()),
            edges: std::array::from_fn(|i| {
                (200. * 20f32.powf(i as f32 / BANDS as f32) * SIZE as f32 / 16000.).round() as usize
            }),
            speaker: vec![],
            played: VecDeque::from(vec![[0.; BANDS]; ECHO + AHEAD]),
            microphone: vec![],
            heard: VecDeque::new(),
            coupling: [0.; BANDS],
            noise: [1e-4; BANDS],
            learned: 0,
            recent: VecDeque::new(),
        }
    }
    fn levels(&self, s: &[f32]) -> Levels {
        let mut re = [0.; SIZE];
        for (i, v) in s.iter().enumerate().take(FRAME) {
            re[i] = v * self.window[i];
        }
        let p = power(&mut re);
        std::array::from_fn(|b| {
            let (a, z) = (self.edges[b], self.edges[b + 1].max(self.edges[b] + 1));
            (p[a..z].iter().sum::<f32>() / (z - a) as f32).sqrt()
        })
    }
    /// Audio that left the loudspeaker, at 16 kHz.
    pub fn played(&mut self, s: &[f32]) {
        self.speaker.extend(s);
        while self.speaker.len() >= FRAME {
            let l = self.levels(&self.speaker[..FRAME]);
            self.speaker.drain(..FRAME);
            self.played.push_back(l);
        }
    }
    /// True once a voice has been over the reply for about a third of a second.
    pub fn push(&mut self, s: &[f32]) -> bool {
        self.microphone.extend(s);
        let mut found = false;
        while self.microphone.len() >= FRAME {
            let l = self.levels(&self.microphone[..FRAME]);
            self.microphone.drain(..FRAME);
            self.heard.push_back(l);
            if self.heard.len() > AHEAD {
                let l = self.heard.pop_front().unwrap();
                found |= self.frame(l);
                // Keep both clocks together when playback stalls or runs ahead.
                while self.played.len() > ECHO + AHEAD {
                    self.played.pop_front();
                }
            }
        }
        found
    }
    fn frame(&mut self, mic: Levels) -> bool {
        let mut votes = 0;
        let mut active = false;
        for b in 0..BANDS {
            let sent = self.played.iter().map(|l| l[b]).fold(0f32, f32::max);
            let echo = self.coupling[b] * sent;
            if sent > 0.05 {
                active = true;
                let ratio = (mic[b] - self.noise[b]).max(0.) / sent;
                let c = &mut self.coupling[b];
                *c = if self.learned < 40 {
                    c.max(ratio)
                } else if ratio > *c {
                    (*c * 1.006).max(1e-4).min(ratio)
                } else {
                    *c * 0.9977
                };
            }
            if mic[b] < self.noise[b] {
                self.noise[b] += (mic[b] - self.noise[b]) * 0.2;
            } else {
                self.noise[b] = (self.noise[b] * 1.004).min(mic[b]);
            }
            votes += usize::from(mic[b] > 1.6 * echo + 3.5 * self.noise[b] + 0.03);
        }
        self.learned += usize::from(active);
        self.recent.push_back(votes >= 4);
        if self.recent.len() > 18 {
            self.recent.pop_front();
        }
        self.learned >= 40 && self.recent.iter().filter(|v| **v).count() >= 9
    }
    /// Forget the current votes after an interruption.
    pub fn clear(&mut self) {
        self.recent.clear();
        self.heard.clear();
        self.microphone.clear();
    }
}
/// Averages playback down to 16 kHz. Accurate enough to predict band levels.
#[derive(Default)]
pub struct Shrink {
    sum: f32,
    count: f32,
    phase: u32,
}
impl Shrink {
    pub fn push(&mut self, s: &[i16], rate: u32, out: &mut VecDeque<f32>) {
        for v in s {
            self.sum += *v as f32 / 32768.;
            self.count += 1.;
            self.phase += 16000;
            if self.phase >= rate {
                self.phase -= rate;
                out.push_back(self.sum / self.count);
                self.sum = 0.;
                self.count = 0.;
            }
        }
    }
}
/// The question after the wake phrase. None when only the phrase was said.
pub fn after_wake(text: &str) -> Option<&str> {
    let mut rest = text.trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut words = rest.splitn(2, |c: char| !c.is_alphanumeric());
    let first = words.next().unwrap_or_default().to_lowercase();
    let mut tail = words.next().unwrap_or_default();
    if ["hei", "hey", "hai", "ei", "hi"].contains(&first.as_str()) {
        tail = tail.trim_start_matches(|c: char| !c.is_alphanumeric());
        let end = tail
            .find(|c: char| !c.is_alphanumeric())
            .unwrap_or(tail.len());
        if ["argus", "argos", "arcus", "arghus"].contains(&tail[..end].to_lowercase().as_str()) {
            rest = tail[end..].trim_start_matches(|c: char| !c.is_alphanumeric());
        }
    }
    (!rest.is_empty()).then_some(rest)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn spectrum_finds_a_tone() {
        let mut re: [f32; SIZE] =
            std::array::from_fn(|i| (2. * PI * 32. * i as f32 / SIZE as f32).sin());
        let p = power(&mut re);
        let top = (0..p.len()).max_by(|a, b| p[*a].total_cmp(&p[*b])).unwrap();
        assert_eq!(top, 32);
        assert!((p[32] - 65536.).abs() < 100.);
    }
    /// ARGUS_WAKE_MODEL=dir ARGUS_WAKE_WAV=dir with 16 kHz mono pos/ and neg/ files.
    #[test]
    #[ignore = "needs the wake model and recordings"]
    fn local_wake() {
        let model = std::env::var("ARGUS_WAKE_MODEL").unwrap();
        let root = std::path::PathBuf::from(std::env::var("ARGUS_WAKE_WAV").unwrap());
        for kind in ["pos", "neg"] {
            let mut files: Vec<_> = std::fs::read_dir(root.join(kind))
                .unwrap()
                .map(|f| f.unwrap().path())
                .collect();
            files.sort();
            let mut row = vec![];
            for f in files {
                let data = std::fs::read(&f).unwrap();
                let mut s: Vec<f32> = data[44..]
                    .chunks_exact(2)
                    .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
                    .collect();
                s.splice(0..0, vec![0.; 8000]);
                s.resize(s.len() + 16000, 0.);
                let mut w = Wake::new(CString::new(model.as_str()).unwrap());
                let best = s
                    .chunks(320)
                    .map(|b| w.push(b).expect("model"))
                    .fold(0., f32::max);
                row.push((
                    (best * 100.) as i32,
                    f.file_stem().unwrap().to_string_lossy().into_owned(),
                ));
            }
            row.sort();
            println!("{kind} {row:?}");
        }
    }
    #[test]
    fn wake_phrase_is_not_part_of_the_question() {
        assert_eq!(
            after_wake("Hei, Argus, ce face funcția?"),
            Some("ce face funcția?")
        );
        assert_eq!(after_wake("Hey ARGUS!"), None);
        assert_eq!(after_wake("Hai să vedem."), Some("Hai să vedem."));
        assert_eq!(after_wake("Argus e gata"), Some("Argus e gata"));
        assert_eq!(after_wake("..."), None);
    }
    #[test]
    fn playback_is_reduced_to_16_khz() {
        let mut out = VecDeque::new();
        let mut s = Shrink::default();
        for _ in 0..10 {
            s.push(&[8192; 441], 44100, &mut out);
        }
        assert_eq!(out.len(), 1600);
        assert!(out.iter().all(|v| (*v - 0.25).abs() < 1e-3));
    }
    /// Voiced syllables without recordings: harmonics under a slow envelope.
    fn babble(n: usize, pitch: f32, pace: f32) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / 16000.;
                let e = (2. * PI * pace * t).sin().max(0.).powi(2);
                let f = pitch * (1. + 0.08 * (2. * PI * 0.7 * t).sin());
                (1..18)
                    .map(|h| (2. * PI * f * h as f32 * t).sin() / h as f32)
                    .sum::<f32>()
                    * e
                    * 0.15
            })
            .collect()
    }
    #[test]
    fn only_another_voice_interrupts() {
        let reply = babble(16000 * 5, 115., 2.6);
        let person = babble(16000 * 2, 233., 3.4);
        for delay in [400, 1600] {
            assert_eq!(simulate(&reply, None, delay, 0.2), None);
            let hit = simulate(&reply, Some((&person, 40000, 1.2)), delay, 0.2);
            assert!(hit.is_some_and(|t| t > 40000 && t < 64000), "{hit:?}");
        }
        // Headphones: the microphone hears no reply at all.
        assert!(simulate(&reply, Some((&person, 40000, 0.6)), 400, 0.).is_some());
    }
    fn load(f: &std::path::Path) -> Vec<f32> {
        std::fs::read(f).unwrap()[44..]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.)
            .collect()
    }
    /// Loudspeaker to microphone: delay, decaying room echo, clipping and noise.
    fn room(s: &[f32], delay: usize, gain: f32, seed: &mut u32) -> Vec<f32> {
        let mut random = || {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 17;
            *seed ^= *seed << 5;
            *seed as f32 / u32::MAX as f32 * 2. - 1.
        };
        let taps: Vec<(usize, f32)> = (0..70)
            .map(|i| {
                let t = i * 53 + (random().abs() * 50.) as usize;
                (
                    t,
                    if i == 0 {
                        1.
                    } else {
                        random() * 0.5 * (-(t as f32) / 1100.).exp()
                    },
                )
            })
            .collect();
        (0..s.len())
            .map(|i| {
                let e: f32 = taps
                    .iter()
                    .filter(|(t, _)| i >= t + delay)
                    .map(|(t, g)| s[i - t - delay] * g)
                    .sum();
                (e * gain).tanh() + random() * 0.002
            })
            .collect()
    }
    fn simulate(
        reply: &[f32],
        person: Option<(&[f32], usize, f32)>,
        delay: usize,
        gain: f32,
    ) -> Option<usize> {
        let mut seed = 0x1234567 + delay as u32;
        let mut mic = room(reply, delay, gain, &mut seed);
        if let Some((v, at, g)) = person {
            for (m, v) in mic[at..].iter_mut().zip(v) {
                *m += v * g;
            }
        }
        let mut o = Overlap::new();
        for (i, (a, b)) in reply.chunks(160).zip(mic.chunks(160)).enumerate() {
            o.played(a);
            if o.push(b) {
                return Some(i * 160);
            }
        }
        None
    }
    /// ARGUS_WAKE_WAV: every reply alone, then with another voice over it.
    #[test]
    #[ignore = "needs recordings"]
    fn local_overlap() {
        let root = std::path::PathBuf::from(std::env::var("ARGUS_WAKE_WAV").unwrap());
        let voice = |k: &str, v: usize, i: usize| load(&root.join(format!("{k}/{v}_{i}.wav")));
        for gain in [0.05, 0.2, 0.6] {
            let (mut wrong, mut total) = (0, 0);
            for v in 0..10 {
                for i in 0..3 {
                    total += 1;
                    let delay = 320 + 397 * v;
                    if let Some(t) = simulate(&voice("neg", v, i), None, delay, gain) {
                        wrong += 1;
                        print!("[{v}_{i} {t}]");
                    }
                }
            }
            for level in [0.4, 0.8] {
                let mut late = vec![];
                for v in 0..10 {
                    let person = voice("pos", 9 - v, 1);
                    let at = 48000;
                    let hit = simulate(&voice("neg", v, 0), Some((&person, at, level)), 800, gain);
                    late.push(hit.map_or(-1, |t| (t as i64 - at as i64) / 16));
                }
                println!("ecou {gain} om {level}: {late:?} ms");
            }
            println!("ecou {gain}: {wrong} false din {total}");
        }
    }
}
