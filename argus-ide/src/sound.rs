//! Direct, nonblocking mono PCM. One ALSA device open at a time.
use anyhow::{bail, ensure, Result};
use argus_particles::Voice;
use std::{
    ffi::{c_char, c_void, CString},
    thread,
    time::{Duration, Instant},
};
type Pcm = *mut c_void;
extern "C" {
    fn snd_pcm_open(p: *mut Pcm, name: *const c_char, stream: i32, mode: i32) -> i32;
    fn snd_pcm_set_params(
        p: Pcm,
        format: i32,
        access: i32,
        channels: u32,
        rate: u32,
        resample: i32,
        latency: u32,
    ) -> i32;
    fn snd_pcm_readi(p: Pcm, b: *mut i16, n: usize) -> isize;
    fn snd_pcm_writei(p: Pcm, b: *const i16, n: usize) -> isize;
    fn snd_pcm_delay(p: Pcm, n: *mut isize) -> i32;
    fn snd_pcm_state(p: Pcm) -> i32;
    fn snd_pcm_start(p: Pcm) -> i32;
    fn snd_pcm_prepare(p: Pcm) -> i32;
    fn snd_pcm_drop(p: Pcm) -> i32;
    fn snd_pcm_close(p: Pcm) -> i32;
}
pub struct Device(Pcm);
impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            snd_pcm_drop(self.0);
            snd_pcm_close(self.0);
        }
    }
}
impl Device {
    pub fn open(input: bool, rate: u32) -> Result<Self> {
        let name = if input { "ARGUS_MIC" } else { "ARGUS_OUTPUT" };
        let label = if input { "Microfon" } else { "Ieșire audio" };
        let dev = CString::new(std::env::var(name).unwrap_or_else(|_| "default".into()))?;
        let mut p = std::ptr::null_mut();
        unsafe {
            let code = snd_pcm_open(&mut p, dev.as_ptr(), input as i32, 1);
            ensure!(code >= 0, "{label} indisponibil · ALSA {code} · {name}");
            let d = Self(p);
            let code = snd_pcm_set_params(p, 2, 3, 1, rate, 1, 80_000);
            ensure!(
                code >= 0,
                "{label} · format mono {rate} Hz refuzat ({code})"
            );
            Ok(d)
        }
    }
    fn count(&self, n: isize) -> Result<usize> {
        if n > 0 {
            return Ok(n as usize);
        }
        if n == -(libc::EPIPE as isize) || n == -(libc::ESTRPIPE as isize) {
            ensure!(
                unsafe { snd_pcm_prepare(self.0) } >= 0,
                "Dispozitiv audio suspendat"
            );
        } else if n != 0 && n != -(libc::EAGAIN as isize) && n != -(libc::EINTR as isize) {
            bail!("Dispozitiv audio deconectat · ALSA {n}")
        }
        thread::sleep(Duration::from_millis(4));
        Ok(0)
    }
    pub fn read(&self, b: &mut [i16]) -> Result<usize> {
        self.count(unsafe { snd_pcm_readi(self.0, b.as_mut_ptr(), b.len()) })
    }
    /// Report heard samples, accounting for the device queue.
    pub fn play(
        &self,
        wave: &[i16],
        rate: u32,
        mut on_audio: impl FnMut(&[i16]) -> Result<()>,
    ) -> Result<()> {
        let quantum = (rate as usize / 100).max(1);
        let (mut sent, mut shown) = (0, 0);
        let mut last = Instant::now();
        while shown < wave.len() {
            ensure!(last.elapsed().as_secs() < 4, "Redarea nu avansează");
            let before = Instant::now();
            on_audio(&[])?;
            if before.elapsed() > Duration::from_millis(100) {
                last = Instant::now();
            }
            if sent < wave.len() {
                let b = &wave[sent..(sent + quantum * 2).min(wave.len())];
                sent += self.count(unsafe { snd_pcm_writei(self.0, b.as_ptr(), b.len()) })?;
            }
            let mut left = 0isize;
            unsafe {
                if sent == wave.len() && snd_pcm_state(self.0) == 2 {
                    ensure!(snd_pcm_start(self.0) >= 0, "ALSA nu poate porni redarea");
                }
                if snd_pcm_delay(self.0, &mut left) < 0 {
                    left = if snd_pcm_state(self.0) == 4 {
                        0
                    } else {
                        (sent - shown) as isize
                    };
                }
            }
            let heard = sent.saturating_sub(left.max(0) as usize);
            if heard >= shown + quantum || heard == wave.len() {
                for b in wave[shown..heard].chunks(quantum) {
                    on_audio(b)?;
                }
                shown = heard;
                last = Instant::now();
            }
            if sent == wave.len() && shown < sent {
                thread::sleep(Duration::from_millis(5))
            }
        }
        Ok(())
    }
}
/// Envelope and three bands. Each time constant is independent of display FPS.
#[derive(Default)]
pub struct Meter {
    dc: f32,
    low: f32,
    mid: f32,
    previous: f32,
    pub value: Voice,
}
impl Meter {
    pub fn push(&mut self, s: &[i16], rate: u32, reply: bool) -> f32 {
        if s.is_empty() || rate == 0 {
            return 0.;
        }
        let n = s.len() as f32;
        let dt = n / rate as f32;
        let coeff = |hz: f32| 1. - (-std::f32::consts::TAU * hz / rate as f32).exp();
        let (a, b, c) = (coeff(52.), coeff(330.), coeff(2400.));
        let (mut all, mut bass, mut body, mut air) = (0., 0., 0., 0.);
        for &v in s {
            let x = v as f32 / 32768.;
            self.dc += (x - self.dc) * a;
            let x = x - self.dc;
            self.low += (x - self.low) * b;
            self.mid += (x - self.mid) * c;
            all += x * x;
            bass += self.low * self.low;
            body += (self.mid - self.low).powi(2);
            air += (x - self.mid).powi(2);
        }
        let rms = (all / n).sqrt();
        let level = |x: f32| (1. - (-16. * (x - 0.0035).max(0.)).exp()).clamp(0., 1.);
        let smooth = |v: &mut f32, target: f32| {
            let tau = if target > *v { 0.024 } else { 0.137 };
            *v += (target - *v) * (1. - (-dt / tau).exp());
        };
        let v = &mut self.value;
        smooth(&mut v.energy, level(rms));
        smooth(&mut v.bass, level(1.3 * (bass / n).sqrt()));
        smooth(&mut v.body, level(1.7 * (body / n).sqrt()));
        smooth(&mut v.air, level(3.2 * (air / n).sqrt()));
        smooth(
            &mut v.edge,
            ((level(rms) - self.previous) * 2.5).clamp(0., 1.),
        );
        self.previous = level(rms);
        v.phase += dt * (v.energy * 6.8 + v.edge * 4.3 + v.air * 1.6);
        v.reply = reply;
        rms
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_and_release() {
        let mut m = Meter::default();
        m.push(&[0; 320], 16000, false);
        assert_eq!(m.value.energy, 0.);
        m.push(&[9000, -9000].repeat(160), 16000, true);
        assert!(m.value.reply && m.value.energy > 0.4 && m.value.air > m.value.bass);
        for _ in 0..55 {
            m.push(&[0; 320], 16000, true);
        }
        assert!(m.value.energy < 0.001);
    }
}
