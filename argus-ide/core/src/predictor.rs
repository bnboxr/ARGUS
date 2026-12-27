//! CPU predictor for one UTF-8 byte conditioned on its predecessor.
//! Both 256x32 matrices train with Adam. No external runtime.
use anyhow::{ensure, Result};
const WIDTH: usize = 32;
const OFFSET: usize = 256 * WIDTH;
pub const PARAMETERS: usize = OFFSET * 2;
pub const STEPS: u32 = 256;
const BATCH: usize = 32;
pub struct Model {
    pub step: u32,
    pub weights: Vec<f32>,
    first: Vec<f32>,
    second: Vec<f32>,
}
impl Model {
    pub fn seeded() -> Self {
        let mut x = 0x5a5a2468u32;
        let weights = (0..PARAMETERS)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x as f32 / u32::MAX as f32 - 0.5) * 0.16
            })
            .collect();
        Self {
            step: 0,
            weights,
            first: vec![0.; PARAMETERS],
            second: vec![0.; PARAMETERS],
        }
    }
    fn forward(w: &[f32], input: u8) -> ([f32; WIDTH], [f32; 256]) {
        let mut hidden = [0.; WIDTH];
        for (i, v) in hidden.iter_mut().enumerate() {
            *v = w[input as usize * WIDTH + i].tanh()
        }
        let mut prob = [0f32; 256];
        for (j, p) in prob.iter_mut().enumerate() {
            let row = &w[OFFSET + j * WIDTH..][..WIDTH];
            *p = hidden.iter().zip(row).map(|(x, y)| x * y).sum();
        }
        let max = prob.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut total = 0.;
        for p in &mut prob {
            *p = (*p - max).exp();
            total += *p
        }
        for p in &mut prob {
            *p /= total
        }
        (hidden, prob)
    }
    pub fn evaluate(w: &[f32], pairs: &[(u8, u8)]) -> Result<(f64, usize)> {
        ensure!(
            w.len() == PARAMETERS && w.iter().all(|v| v.is_finite()) && !pairs.is_empty(),
            "Parametri sau eșantioane invalide"
        );
        let mut cache = [None; 256];
        let mut sum = 0.;
        let mut correct = 0;
        for &(x, y) in pairs {
            let (probs, best) = cache[x as usize].get_or_insert_with(|| {
                let p = Self::forward(w, x).1;
                let id = (0..256).max_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap();
                (p, id)
            });
            sum -= (probs[y as usize] as f64).max(1e-30).ln();
            correct += usize::from(*best == y as usize);
        }
        Ok((sum / pairs.len() as f64, correct))
    }
    pub fn optimize(&mut self, train: &[(u8, u8)]) -> Result<()> {
        ensure!(
            !train.is_empty() && self.step < STEPS,
            "Date lipsă sau antrenare încheiată"
        );
        let mut gradient = vec![0f32; PARAMETERS];
        for k in 0..BATCH {
            let pos = (self.step as usize * BATCH + k) as u64;
            let (x, y) =
                train[((pos.wrapping_mul(11400714819323198485) >> 32) as usize) % train.len()];
            let (hidden, mut prob) = Self::forward(&self.weights, x);
            prob[y as usize] -= 1.;
            for (j, &error) in prob.iter().enumerate() {
                let a = OFFSET + j * WIDTH;
                for (i, &v) in hidden.iter().enumerate() {
                    gradient[a + i] += error * v;
                    gradient[x as usize * WIDTH + i] += error * self.weights[a + i] * (1. - v * v);
                }
            }
        }
        self.step += 1;
        let q1 = 1. - 0.9f32.powi(self.step as i32);
        let q2 = 1. - 0.999f32.powi(self.step as i32);
        for (i, &raw) in gradient.iter().enumerate() {
            let g = raw / BATCH as f32;
            self.first[i] = 0.9 * self.first[i] + 0.1 * g;
            self.second[i] = 0.999 * self.second[i] + 0.001 * g * g;
            self.weights[i] -= 0.018 * (self.first[i] / q1) / ((self.second[i] / q2).sqrt() + 1e-8);
        }
        Ok(())
    }
    pub fn checkpoint(&self, source: &str) -> Result<Vec<u8>> {
        ensure!(
            source.len() == 64 && source.bytes().all(|v| v.is_ascii_hexdigit()),
            "Identificator de date invalid"
        );
        let mut b = b"ARGUS-BYTE-1".to_vec();
        b.extend_from_slice(source.as_bytes());
        b.extend_from_slice(&self.step.to_le_bytes());
        for v in self.weights.iter().chain(&self.first).chain(&self.second) {
            b.extend_from_slice(&v.to_le_bytes())
        }
        b.extend_from_slice(crate::sha(&b).as_bytes());
        Ok(b)
    }
    pub fn resume(b: &[u8], source: &str) -> Result<Self> {
        ensure!(
            b.len() == 80 + PARAMETERS * 12 + 64
                && b.starts_with(b"ARGUS-BYTE-1")
                && &b[12..76] == source.as_bytes()
                && crate::sha(&b[..b.len() - 64]).as_bytes() == &b[b.len() - 64..],
            "Checkpoint incompatibil sau deteriorat"
        );
        let mut model = Self::seeded();
        model.step = u32::from_le_bytes(b[76..80].try_into()?);
        ensure!(model.step <= STEPS, "Pas incompatibil");
        for (v, w) in model
            .weights
            .iter_mut()
            .chain(&mut model.first)
            .chain(&mut model.second)
            .zip(b[80..].chunks_exact(4))
        {
            *v = f32::from_le_bytes(w.try_into()?);
            ensure!(v.is_finite(), "Parametru nevalid");
        }
        Ok(model)
    }
}
