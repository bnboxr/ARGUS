//! Only measured values are recorded. No source, question, generated text or file paths.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
#[derive(Clone, Serialize, Deserialize)]
pub struct Trace {
    pub model_sha256: String,
    pub timestamp: u64,
    pub request: String,
    pub input_tokens: i32,
    pub output_tokens: i32,
    pub ttft_ms: Option<u64>,
    pub total_ms: u64,
    pub gap_ms: Option<u64>,
    pub cpu_process_ms: Option<u64>,
    pub rss_end_kib: Option<u64>,
    pub context: i32,
    #[serde(default)]
    pub cache_bits: i32,
    pub cached_tokens: i32,
}
fn cpu_ms() -> Option<u64> {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    if unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut t) } != 0 {
        return None;
    }
    Some(t.tv_sec as u64 * 1000 + t.tv_nsec as u64 / 1_000_000)
}
fn proc_kib(path: &str, name: &str) -> Option<u64> {
    let s = fs::read_to_string(path).ok()?;
    s.lines()
        .find_map(|s| s.strip_prefix(name))?
        .split_whitespace()
        .next()?
        .parse()
        .ok()
}
pub fn machine() -> Value {
    let cpu = fs::read_to_string("/proc/cpuinfo").ok().and_then(|s| {
        s.lines()
            .find(|line| line.starts_with("model name"))
            .map(|v| sha(v.trim()))
    });
    json!({"arch":std::env::consts::ARCH,"os":std::env::consts::OS,"cpu_model_sha256":cpu,
 "memory_total_kib":proc_kib("/proc/meminfo","MemTotal:"),"parallelism":std::thread::available_parallelism().ok().map(|n|n.get()),
 "backend":"CPU","cost":null,"vram":null})
}
pub struct Timer {
    pub start: Instant,
    pub first: Option<u64>,
    prev: Option<u64>,
    gap: Option<u64>,
    cpu: Option<u64>,
}
impl Timer {
    pub fn start() -> Self {
        Self {
            cpu: cpu_ms(),
            start: Instant::now(),
            first: None,
            prev: None,
            gap: None,
        }
    }
    pub fn piece(&mut self) {
        let ms = self.start.elapsed().as_millis() as u64;
        if self.first.is_none() {
            self.first = Some(ms)
        }
        if let Some(last) = self.prev.replace(ms) {
            self.gap = Some(self.gap.unwrap_or_default().max(ms.saturating_sub(last)))
        }
    }
    pub fn finish(&self, hash: &str, prompt: i32, n: i32, context: i32, reused: i32) -> Trace {
        let total = self.start.elapsed().as_millis() as u64;
        Trace {
            model_sha256: hash.to_owned(),
            timestamp: now(),
            request: String::new(),
            input_tokens: prompt,
            output_tokens: n,
            ttft_ms: self.first,
            total_ms: total,
            gap_ms: self.gap,
            cpu_process_ms: self.cpu.zip(cpu_ms()).map(|(a, b)| b.saturating_sub(a)),
            rss_end_kib: proc_kib("/proc/self/status", "VmRSS:"),
            context,
            cache_bits: 0,
            cached_tokens: reused,
        }
    }
}
fn rank(v: &[u64], p: usize) -> Option<u64> {
    if v.is_empty() {
        return None;
    }
    v.get((p * v.len()).div_ceil(100).saturating_sub(1))
        .copied()
}
fn dist(iter: impl Iterator<Item = Option<u64>>) -> Value {
    let mut v = iter.flatten().collect::<Vec<_>>();
    v.sort_unstable();
    json!({"n":v.len(),"p50":rank(&v,50),"p95":rank(&v,95),"max":v.last()})
}
pub fn distribution(t: &[Trace]) -> Value {
    json!({"ttft_ms":dist(t.iter().map(|v|v.ttft_ms)),"ms":dist(t.iter().map(|v|Some(v.total_ms))),
 "max_inter_token_ms":dist(t.iter().map(|v|v.gap_ms)),
 "cpu_process_ms":dist(t.iter().map(|v|v.cpu_process_ms)),
 "rss_end_kib":dist(t.iter().map(|v|v.rss_end_kib)),"cost":null})
}
pub fn display(t: &[Trace]) -> String {
    let Some(last) = t.last() else {
        return "Nu există încă măsurători detaliate.".into();
    };
    let recent = t
        .iter()
        .filter(|v| v.model_sha256 == last.model_sha256)
        .cloned()
        .collect::<Vec<_>>();
    let d = distribution(&recent);
    let mut s=format!("Ultimul model · {} · {} răspunsuri finalizate\nIndicator                       p50       p95       maxim",last.model_sha256.chars().take(12).collect::<String>(),recent.len());
    for (k, name) in [
        ("ttft_ms", "Primul token (ms)"),
        ("ms", "Durată (ms)"),
        ("max_inter_token_ms", "Pauză maximă (ms)"),
        ("cpu_process_ms", "CPU proces (ms)"),
        ("rss_end_kib", "RSS final (KiB)"),
    ] {
        let val = |p: &str| {
            d[k][p]
                .as_u64()
                .map(|v| v.to_string())
                .unwrap_or("—".into())
        };
        s.push_str(&format!(
            "\n{name:<25} {:>9} {:>9} {:>9}",
            val("p50"),
            val("p95"),
            val("max")
        ));
    }
    s.push_str(&format!(
        "\nUltima cerere · {} tokeni reutilizați · context {} · cache {} biți · cost indisponibil",
        last.cached_tokens, last.context, last.cache_bits
    ));
    s
}
pub fn budget(input: &str) -> Result<[u64; 2]> {
    let v = input
        .split_whitespace()
        .map(str::parse::<u64>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        v.len() == 2 && v.iter().all(|x| *x <= 86_400_000),
        "Scrie două limite în milisecunde. 0 dezactivează o limită."
    );
    Ok([v[0], v[1]])
}
pub fn fits(report: &Value, limits: [u64; 2]) -> bool {
    ["ttft_ms", "ms"].iter().zip(limits).all(|(k, cap)| {
        cap == 0
            || report["distribution"][*k]["p95"]
                .as_u64()
                .is_some_and(|v| v <= cap)
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentiles() {
        assert_eq!(rank(&[], 95), None);
        let xs = (1..=20).collect::<Vec<_>>();
        assert_eq!(rank(&xs, 95), Some(19));
        assert_eq!(rank(&xs, 50), Some(10));
        assert!(dist([None, None].into_iter())["p50"].is_null())
    }
    #[test]
    fn explicit_limits() {
        assert_eq!(budget("0 10").unwrap(), [0, 10]);
        assert!(budget("-2 1").is_err());
        assert!(!fits(&json!({}), [1, 0]));
        assert!(fits(&json!({}), [0, 0]))
    }
}
