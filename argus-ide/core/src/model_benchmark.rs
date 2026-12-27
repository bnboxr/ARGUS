//! A bounded, offline preflight before an automatic GGUF transfer.
//! This measures CPU read throughput, never an inferred token rate.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{hint::black_box, thread, time::Instant};

#[derive(Debug, Copy, Clone, Serialize, Deserialize)]
pub struct Benchmark {
    pub workers: usize,
    pub sample_bytes: u64,
    pub samples_mib_s: [u64; 3],
    pub median_mib_s: u64,
    pub weight_budget_bytes: u64,
}

impl Benchmark {
    pub fn run(
        available_ram: u64,
        cpus: usize,
        stop: &std::sync::atomic::AtomicBool,
    ) -> Result<Self> {
        ensure!(
            available_ram >= 256 << 20,
            "RAM insuficient pentru măsurarea locală"
        );
        let workers = cpus.clamp(1, 8);
        let len = (32 << 20) / size_of::<u64>();
        let mut words = Vec::new();
        words
            .try_reserve_exact(len)
            .context("Memorie indisponibilă pentru benchmark")?;
        words.extend((0..len).map(|i| (i as u64).wrapping_mul(0x9e3779b97f4a7c15)));
        let sample_bytes = (len * size_of::<u64>()) as u64;
        let mut samples_mib_s = [0; 3];
        for rate in &mut samples_mib_s {
            ensure!(
                !stop.load(std::sync::atomic::Ordering::Acquire),
                "Măsurare oprită"
            );
            let start = Instant::now();
            thread::scope(|scope| -> Result<()> {
                let mut handles = Vec::with_capacity(workers);
                for part in words.chunks(len.div_ceil(workers)) {
                    handles.push(thread::Builder::new().spawn_scoped(scope, move || {
                        let mut sums = [0u64; 8];
                        let mut chunks = black_box(part).chunks_exact(8);
                        for chunk in &mut chunks {
                            for (acc, word) in sums.iter_mut().zip(chunk) {
                                *acc = acc.wrapping_add(*word);
                            }
                        }
                        for word in chunks.remainder() {
                            sums[0] = sums[0].wrapping_add(*word);
                        }
                        black_box(sums);
                    })?);
                }
                for h in handles {
                    h.join()
                        .map_err(|_| anyhow::anyhow!("Benchmark întrerupt"))?;
                }
                Ok(())
            })?;
            *rate = ((sample_bytes as u128 * 1_000_000_000)
                / start.elapsed().as_nanos().max(1)
                / (1 << 20)) as u64;
        }
        let mut sorted = samples_mib_s;
        sorted.sort_unstable();
        let median_mib_s = sorted[1];
        ensure!(median_mib_s > 0, "Măsurare CPU/RAM insuficientă");
        // Heuristic: at most half a second of streaming reads per weight
        // sweep. The compact fallback still has to fit RAM, context & disk.
        let weight_budget_bytes = median_mib_s.saturating_mul(1 << 19);
        Ok(Self {
            workers,
            sample_bytes,
            samples_mib_s,
            median_mib_s,
            weight_budget_bytes,
        })
    }
}
