//! Linux resource accounting and UI pacing. Never runs a model.
use super::*;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
pub const MIB: u64 = 1 << 20;
pub const RESERVE: u64 = 704 * MIB;
#[derive(Clone, Copy, serde::Serialize)]
pub struct Resources {
    pub host_available: u64,
    pub ram_available: u64,
    pub disk_available: u64,
    pub threads: usize,
    pub inference_threads: i32,
    pub cgroup_remaining: Option<u64>,
    /// Memory of a separate video card.
    pub video: Option<u64>,
    pub cpu_dot_million_pairs_s: Option<u64>,
    pub read_probe: Option<crate::model_benchmark::Benchmark>,
}
fn value(p: &Path) -> Option<u64> {
    fs::read_to_string(p).ok()?.trim().parse().ok()
}
fn memory_limit() -> Option<u64> {
    let mut lowest = None;
    let desc = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    for (base, ctrl, limit, used) in [
        ("/sys/fs/cgroup", "", "memory.max", "memory.current"),
        (
            "/sys/fs/cgroup/memory",
            "memory",
            "memory.limit_in_bytes",
            "memory.usage_in_bytes",
        ),
    ] {
        let root = Path::new(base);
        let rel = desc
            .lines()
            .find_map(|s| {
                let mut p = s.splitn(3, ':');
                p.next()?;
                if !p.next()?.split(',').any(|v| v == ctrl) {
                    return None;
                }
                p.next()
            })
            .unwrap_or_default()
            .trim_start_matches('/');
        let start = if Path::new(rel)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
        {
            root.join(rel)
        } else {
            root.to_owned()
        };
        for dir in start.ancestors().take_while(|d| d.starts_with(root)) {
            let (Some(cap), Some(active)) = (value(&dir.join(limit)), value(&dir.join(used)))
            else {
                continue;
            };
            if cap >= 1 << 60 {
                continue;
            }
            let reclaim = fs::read_to_string(dir.join("memory.stat"))
                .ok()
                .and_then(|s| {
                    s.lines().find_map(|v| {
                        v.strip_prefix(if ctrl.is_empty() {
                            "inactive_file "
                        } else {
                            "total_inactive_file "
                        })?
                        .parse::<u64>()
                        .ok()
                    })
                })
                .unwrap_or(0);
            let left = cap.saturating_sub(active.saturating_sub(reclaim));
            lowest = Some(lowest.map_or(left, |n: u64| n.min(left)));
        }
    }
    lowest
}
pub fn available() -> (u64, u64, Option<u64>) {
    let host = fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("MemAvailable:")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        })
        .unwrap_or_default()
        .saturating_mul(1024);
    let remaining = memory_limit();
    (host, remaining.unwrap_or(host).min(host), remaining)
}
pub fn weak() -> bool {
    available().1 < 5 * 1024 * MIB
        || std::thread::available_parallelism().map_or(1, |v| v.get()) <= 2
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Processor {
    pub name: String,
    pub threads: usize,
    pub cores: usize,
    /// Cores of the fast kind. The same as `cores` when there is one kind.
    pub fast: usize,
}
fn span(s: &str) -> Vec<usize> {
    s.trim()
        .split(',')
        .filter_map(|p| {
            let (a, b) = p.split_once('-').unwrap_or((p, p));
            Some(a.parse::<usize>().ok()?..=b.parse::<usize>().ok()?)
        })
        .flatten()
        .collect()
}
/// Processors that this program may use, their cores and their kinds.
pub fn processor(at: &Path) -> Processor {
    let read = |p: String| fs::read_to_string(at.join(p)).unwrap_or_default().trim().to_owned();
    let name = read("proc/cpuinfo".into()).lines().find_map(|l| l.strip_prefix("model name")?.split_once(':').map(|v| v.1.trim().to_owned())).unwrap_or_else(|| "necunoscut".into());
    let allowed = read("proc/self/status".into()).lines().find_map(|l| l.strip_prefix("Cpus_allowed_list:").map(span)).unwrap_or_default();
    let mut cores = BTreeMap::<(String, String), u64>::new();
    for c in &allowed {
        let base = format!("sys/devices/system/cpu/cpu{c}");
        let id = read(format!("{base}/topology/core_id"));
        if id.is_empty() {
            continue;
        }
        let speed = read(format!("{base}/cpufreq/cpuinfo_max_freq")).parse().unwrap_or(0);
        let e = cores.entry((read(format!("{base}/topology/physical_package_id")), id)).or_default();
        *e = speed.max(*e);
    }
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(allowed.len().max(1));
    let top = cores.values().copied().max().unwrap_or(0);
    let slow = span(&read("sys/devices/cpu_atom/cpus".into()));
    let fast = if slow.is_empty() {
        // Small cores are much slower. A few percent between equal ones is normal.
        cores.values().filter(|&&f| f * 4 >= top * 3).count()
    } else {
        let mut v = allowed.iter().filter(|c| !slow.contains(c)).map(|c| (read(format!("sys/devices/system/cpu/cpu{c}/topology/physical_package_id")), read(format!("sys/devices/system/cpu/cpu{c}/topology/core_id")))).collect::<Vec<_>>();
        v.sort();
        v.dedup();
        v.len()
    };
    let n = cores.len().max(1);
    Processor { name, threads, cores: if cores.is_empty() { threads } else { n }, fast: if cores.is_empty() || fast == 0 { n.max(threads) } else { fast } }
}
/// Threads for the model. Two threads of one core share its arithmetic, and a
/// slow core makes the fast ones wait, so big computers count only fast cores.
fn share(p: &Processor) -> i32 {
    let n = if p.fast >= 4 { p.fast.min(p.threads) } else { p.threads };
    n.saturating_sub(if n >= 8 { 2 } else { 1 }).clamp(1, 16) as i32
}
pub fn workers() -> i32 {
    static ONCE: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *ONCE.get_or_init(|| share(&processor(Path::new("/"))))
}
extern "C" {
    fn arg_kernels() -> *const std::ffi::c_char;
}
/// The instruction set that the engine picked for this processor.
pub fn kernel() -> String {
    unsafe { std::ffi::CStr::from_ptr(arg_kernels()) }.to_string_lossy().into_owned()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DiskSpace {
    pub total: u64,
    pub used: u64,
    pub available: u64,
}

fn space_from_blocks(total: u64, free: u64, available: u64, block_size: u64) -> Option<DiskSpace> {
    if total == 0 || block_size == 0 || available > free {
        return None;
    }
    Some(DiskSpace {
        total: total.checked_mul(block_size)?,
        used: total.checked_sub(free)?.checked_mul(block_size)?,
        available: available.checked_mul(block_size)?,
    })
}

pub(crate) fn disk_space(path: &Path) -> Result<DiskSpace> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut raw = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // statvfs writes the whole structure on success. The path stays live until it returns.
    if unsafe { libc::statvfs(name.as_ptr(), raw.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let info = unsafe { raw.assume_init() };
    space_from_blocks(
        info.f_blocks as u64,
        info.f_bfree as u64,
        info.f_bavail as u64,
        info.f_frsize as u64,
    )
    .context("Invalid filesystem capacity counters")
}

pub fn disk(dir: &Path) -> Result<u64> {
    let path = dir
        .ancestors()
        .find(|p| p.is_dir())
        .context("Nu există un director pentru măsurarea discului")?;
    Ok(disk_space(path)?.available)
}
pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn memory() -> (u64, u64) {
    // The graphs show host figures. The admission decision uses the smaller cgroup allowance.
    let m = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kib = |prefix: &str| {
        m.lines().find_map(|s| {
            s.strip_prefix(prefix)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
    };
    match (kib("MemTotal:"), kib("MemAvailable:")) {
        (Some(t), Some(a)) if t >= a => (t.saturating_mul(1024), a.saturating_mul(1024)),
        _ => (0, 0),
    }
}
fn measure(stop: &AtomicBool) -> Result<u64> {
    // Timed integer dot products are a proxy, not a tokens/s prediction.
    let a: Vec<_> = (0..1_048_576).map(|i| (i % 251 - 125) as i8).collect();
    let b: Vec<_> = (0..a.len()).map(|i| (i % 237) as i8).collect();
    let start = Instant::now();
    let mut pairs = 0u64;
    loop {
        ensure!(!stop.load(Ordering::Acquire), "Măsurare oprită");
        let aa = std::hint::black_box(&a);
        let bb = std::hint::black_box(&b);
        let sum = aa.iter().zip(bb).fold(0i32, |n, (&a, &b)| {
            n.wrapping_add(i32::from(a) * i32::from(b))
        });
        std::hint::black_box(sum);
        pairs += a.len() as u64;
        if start.elapsed() >= Duration::from_millis(220) {
            break;
        }
    }
    Ok((pairs as f64 / start.elapsed().as_secs_f64() / 1e6) as u64)
}
pub fn detect(dir: &Path, probe: bool, stop: &AtomicBool) -> Result<Resources> {
    let speed = if probe { Some(measure(stop)?) } else { None };
    let read_probe = if probe && available().1 >= 256 * MIB {
        Some(crate::model_benchmark::Benchmark::run(
            available().1,
            workers() as usize,
            stop,
        )?)
    } else {
        None
    };
    ensure!(!stop.load(Ordering::Acquire), "Măsurare oprită");
    let (host, available, limit) = available();
    Ok(Resources {
        host_available: host,
        ram_available: available,
        disk_available: disk(dir)?,
        threads: std::thread::available_parallelism().map_or(1, |v| v.get()),
        inference_threads: workers(),
        cgroup_remaining: limit,
        video: gpu::dedicated(dir),
        cpu_dot_million_pairs_s: speed,
        read_probe,
    })
}
// 8 KV heads of width 128 per layer, both K and V. Q4_0 and Q8_0
// store 18/34 bytes per block of 32 values. Reserve includes the UI.
pub fn requirement(weights: u64, layers: u64, tokens: u64, bits: u8) -> u64 {
    let block = if bits == 4 { 18 } else { 34 };
    weights
        .saturating_add(RESERVE)
        .saturating_add(tokens * layers * 2 * 8 * 128 / 32 * block)
}
pub struct Pace {
    slow: u8,
    fast: u8,
    pub eco: bool,
    pub forced: bool,
    pub render_ms: u64,
}
impl Pace {
    pub fn new(eco: bool) -> Self {
        Self {
            slow: 0,
            fast: 0,
            eco,
            forced: eco,
            render_ms: 0,
        }
    }
    pub fn update(&mut self, ms: u64) {
        self.render_ms = ms;
        if self.forced {
            return;
        }
        if ms >= 36 {
            self.slow = self.slow.saturating_add(1);
            self.fast = 0
        } else if ms < 13 {
            self.fast = self.fast.saturating_add(1);
            self.slow = 0
        } else {
            self.slow = 0;
            self.fast = 0
        }
        if self.slow >= 4 {
            self.eco = true
        }
        if self.fast >= 100 {
            self.eco = false
        }
    }
    pub fn period(&self, live: bool, ai: bool, quiet: bool) -> u64 {
        if live {
            if self.eco {
                42
            } else {
                17
            }
        } else if self.eco {
            if ai {
                180
            } else if quiet {
                300
            } else {
                100
            }
        } else if ai {
            85
        } else if quiet {
            130
        } else {
            48
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slow_frames_switch_down() {
        let mut p = Pace::new(false);
        for _ in 0..4 {
            p.update(54)
        }
        assert!(p.eco);
        assert!(p.period(false, true, false) > p.period(true, true, false));
        for _ in 0..100 {
            p.update(9)
        }
        assert!(!p.eco)
    }
    #[test]
    fn pressure() {
        assert!(requirement(396705472, 28, 40960, 4) < 2600 * MIB);
        assert!(requirement(396705472, 28, 40960, 8) > 3200 * MIB);
    }
    #[test]
    fn threads_follow_the_kind_of_processor() -> Result<()> {
        assert_eq!(span("0-3,8,10-11"), [0, 1, 2, 3, 8, 10, 11]);
        let p = |threads, cores, fast| Processor { name: String::new(), threads, cores, fast };
        // Two old cores, a laptop, one with small cores, a workstation, a server.
        assert_eq!([p(2, 2, 2), p(8, 4, 4), p(20, 14, 6), p(32, 16, 16), p(128, 64, 64)].map(|p| share(&p)), [1, 3, 5, 14, 16]);
        let at = std::env::temp_dir().join(format!("argus-procesor-{}", unique()));
        let put = |p: &str, t: &str| -> Result<()> {
            fs::create_dir_all(at.join(p).parent().unwrap())?;
            Ok(fs::write(at.join(p), t)?)
        };
        put("proc/cpuinfo", "processor\t: 0\nmodel name\t: Procesor de probă\n")?;
        put("proc/self/status", "Cpus_allowed_list:\t0-7\n")?;
        for c in 0..8 {
            // Two fast cores with two threads each and four small ones.
            let (core, speed) = if c < 4 { (c / 2, 4_800_000) } else { (c, 2_000_000) };
            put(&format!("sys/devices/system/cpu/cpu{c}/topology/core_id"), &core.to_string())?;
            put(&format!("sys/devices/system/cpu/cpu{c}/topology/physical_package_id"), "0")?;
            put(&format!("sys/devices/system/cpu/cpu{c}/cpufreq/cpuinfo_max_freq"), &speed.to_string())?;
        }
        let r = processor(&at);
        assert_eq!((r.name.as_str(), r.cores, r.fast), ("Procesor de probă", 6, 2));
        put("sys/devices/cpu_atom/cpus", "4-7")?;
        assert_eq!(processor(&at).fast, 2);
        fs::remove_dir_all(at)?;
        Ok(())
    }
}
