//! Read-only Linux counters. Optional GPU queries run outside the Core actor.
use crate::hardware as paths;
use serde::Serialize;
use std::{
    fs,
    path::Path,
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};

const HISTORY_LIMIT: usize = 60;
const GPU_INTERVAL: Duration = Duration::from_secs(2);
const GPU_STALE_MS: u64 = 6_000;
type History = Vec<(u64, Option<f64>)>;

#[derive(Default, Serialize)]
pub struct Snapshot {
    pub observed_utc_ms: u64,
    pub cpu_percent: Option<f64>,
    pub memory_total_bytes: Option<u64>,
    pub memory_used_bytes: Option<u64>,
    pub disk_path: std::path::PathBuf,
    pub disk_observed_utc_ms: Option<u64>,
    pub disk_used_bytes: Option<u64>,
    pub disk_total_bytes: Option<u64>,
    pub disk_available_bytes: Option<u64>,
    pub network_interface: Option<String>,
    /// Bytes per second on one interface, measured using a monotonic clock.
    pub network_rx_bps: Option<f64>,
    pub network_tx_bps: Option<f64>,
    pub source: &'static str,
    pub gpu_percent: Option<f64>,
    pub gpu_memory_total_bytes: Option<u64>,
    pub gpu_memory_used_bytes: Option<u64>,
    pub gpu_name: Option<String>,
    pub gpu_source: Option<&'static str>,
    pub gpu_status: String,
    pub gpu_observed_utc_ms: Option<u64>,
    /// System-wide device telemetry, not the memory allocation of ARGUS alone.
    pub gpu_selection: &'static str,
    /// UTC milliseconds and percentage; null means unavailable, never zero.
    pub cpu_history: History,
    pub memory_history: History,
    pub gpu_history: History,
    pub gpu_memory_history: History,
}

#[derive(Default)]
pub struct Sampler {
    previous_cpu: Option<(u64, u64)>,
    network: crate::network_stats::NetworkSampler,
    disk: crate::workspace_disk::WorkspaceDisk,
    gpu_worker: Option<GpuWorker>,
    gpu_attempted: bool,
    last_gpu_request: Option<Instant>,
    gpu_pending: bool,
    gpu: Option<GpuObservation>,
    pub snapshot: Snapshot,
}
#[derive(Clone, Debug, Default)]
struct GpuReading {
    name: String,
    percent: Option<f64>,
    memory_total_bytes: Option<u64>,
    memory_used_bytes: Option<u64>,
    source: &'static str,
}
struct GpuObservation {
    observed_utc_ms: u64,
    reading: Option<GpuReading>,
    status: String,
}
struct GpuWorker {
    requests: SyncSender<()>,
    results: Receiver<GpuObservation>,
}
impl GpuWorker {
    fn start() -> std::io::Result<Self> {
        let (requests, receiver) = mpsc::sync_channel::<()>(1);
        let (sender, results) = mpsc::channel();
        std::thread::Builder::new()
            .name("argus-gpu-telemetry".into())
            .spawn(move || {
                while receiver.recv().is_ok() {
                    if sender.send(query_gpu()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self { requests, results })
    }
}
impl Sampler {
    pub fn sample(&mut self, workspace: &Path) {
        let now = paths::now();
        let cpu = fs::read_to_string("/proc/stat")
            .ok()
            .and_then(|t| cpu_counters(&t));
        self.snapshot.cpu_percent = self
            .previous_cpu
            .zip(cpu)
            .and_then(|(previous, current)| cpu_percent(previous, current));
        self.previous_cpu = cpu;
        let (interface, rates) = self.network.sample();
        self.snapshot.network_interface = interface;
        self.snapshot.network_rx_bps = rates.map(|r| r.0);
        self.snapshot.network_tx_bps = rates.map(|r| r.1);
        let space = self.disk.poll(workspace);
        self.snapshot.disk_path = workspace.to_owned();
        self.snapshot.disk_observed_utc_ms = space.map(|(_, t)| t);
        self.snapshot.disk_used_bytes = space.map(|(s, _)| s.used);
        self.snapshot.disk_total_bytes = space.map(|(s, _)| s.total);
        self.snapshot.disk_available_bytes = space.map(|(s, _)| s.available);
        let (total, available) = paths::memory();
        self.snapshot.observed_utc_ms = now;
        self.snapshot.memory_total_bytes = (total > 0).then_some(total);
        self.snapshot.memory_used_bytes =
            (total > 0 && available <= total).then_some(total.saturating_sub(available));
        self.snapshot.source = "Linux procfs (host), statvfs and AMD DRM sysfs";
        self.snapshot.gpu_selection =
            "Device with largest reported VRAM; system-wide, not ARGUS allocation";
        self.poll_gpu();
        self.apply_gpu(now);
        let s = &mut self.snapshot;
        push_history(&mut s.cpu_history, now, s.cpu_percent);
        push_history(
            &mut s.memory_history,
            now,
            memory_percent(s.memory_used_bytes, s.memory_total_bytes),
        );
        push_history(&mut s.gpu_history, now, s.gpu_percent);
        push_history(
            &mut s.gpu_memory_history,
            now,
            memory_percent(s.gpu_memory_used_bytes, s.gpu_memory_total_bytes),
        );
    }
    fn poll_gpu(&mut self) {
        // No receive/send waits and no driver calls on the Core actor.
        if !self.gpu_attempted {
            self.gpu_attempted = true;
            if let Ok(worker) = GpuWorker::start() {
                self.gpu_worker = Some(worker);
            }
        }
        if let Some(worker) = &self.gpu_worker {
            while let Ok(result) = worker.results.try_recv() {
                self.gpu_pending = false;
                let old = self
                    .gpu
                    .as_ref()
                    .and_then(|g| g.reading.as_ref())
                    .map(|g| &g.name);
                let new = result.reading.as_ref().map(|g| &g.name);
                if old.is_some() && new.is_some() && old != new {
                    self.snapshot.gpu_history.clear();
                    self.snapshot.gpu_memory_history.clear();
                }
                self.gpu = Some(result);
            }
            if !self.gpu_pending
                && self
                    .last_gpu_request
                    .is_none_or(|t| t.elapsed() >= GPU_INTERVAL)
                && worker.requests.try_send(()).is_ok()
            {
                self.last_gpu_request = Some(Instant::now());
                self.gpu_pending = true;
            }
        }
    }
    fn apply_gpu(&mut self, now: u64) {
        let observation = self.gpu.as_ref();
        let current = observation
            .filter(|g| now >= g.observed_utc_ms && now - g.observed_utc_ms <= GPU_STALE_MS);
        let reading = current.and_then(|g| g.reading.as_ref());
        self.snapshot.gpu_percent = reading.and_then(|g| g.percent);
        self.snapshot.gpu_memory_total_bytes = reading.and_then(|g| g.memory_total_bytes);
        self.snapshot.gpu_memory_used_bytes = reading.and_then(|g| g.memory_used_bytes);
        self.snapshot.gpu_name = reading.map(|g| g.name.clone());
        self.snapshot.gpu_source = reading.map(|g| g.source);
        self.snapshot.gpu_observed_utc_ms = current.map(|g| g.observed_utc_ms);
        self.snapshot.gpu_status = match (observation, current) {
            (_, Some(g)) => g.status.clone(),
            (Some(_), None) => "GPU sample is stale; waiting for driver".into(),
            _ if self.gpu_worker.is_some() => "Waiting for first GPU sample".into(),
            _ => "GPU telemetry worker unavailable".into(),
        };
    }
}
fn cpu_counters(text: &str) -> Option<(u64, u64)> {
    // Guest counters are already included in user/nice: don't count them twice.
    let values = text
        .lines()
        .next()?
        .strip_prefix("cpu ")?
        .split_whitespace()
        .take(8)
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if values.len() < 5 {
        return None;
    }
    Some((
        values.iter().try_fold(0u64, |sum, n| sum.checked_add(*n))?,
        values[3].checked_add(values[4])?,
    ))
}
fn cpu_percent(previous: (u64, u64), current: (u64, u64)) -> Option<f64> {
    let elapsed = current.0.checked_sub(previous.0)?;
    let idle = current.1.checked_sub(previous.1)?;
    if elapsed == 0 || idle > elapsed {
        return None;
    }
    Some(100.0 * (elapsed - idle) as f64 / elapsed as f64)
}
fn memory_percent(used: Option<u64>, total: Option<u64>) -> Option<f64> {
    used.zip(total)
        .filter(|(used, total)| *total > 0 && used <= total)
        .map(|(used, total)| 100.0 * used as f64 / total as f64)
}
fn push_history(history: &mut History, now: u64, value: Option<f64>) {
    let value = value.filter(|v| v.is_finite() && (0.0..=100.0).contains(v));
    if let Some(last) = history.last_mut().filter(|last| last.0 == now) {
        last.1 = value;
    } else {
        history.push((now, value));
        if history.len() > HISTORY_LIMIT {
            history.drain(..history.len() - HISTORY_LIMIT);
        }
    }
}
fn valid_percent(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && (0.0..=100.0).contains(v))
}
fn amd_readings(drm: &Path) -> Vec<GpuReading> {
    let Ok(entries) = fs::read_dir(drm) else {
        return vec![];
    };
    let mut entries: Vec<_> = entries.flatten().take(128).collect();
    entries.sort_by_key(|e| e.file_name());
    entries
        .into_iter()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let suffix = name.strip_prefix("card")?;
            if suffix.is_empty() || !suffix.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let device = entry.path().join("device");
            let read = |field| {
                fs::read_to_string(device.join(field))
                    .ok()
                    .map(|s| s.trim().to_owned())
            };
            if read("vendor").as_deref() != Some("0x1002") {
                return None;
            }
            let percent = read("gpu_busy_percent").as_deref().and_then(valid_percent);
            let total = read("mem_info_vram_total")
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| *n > 0);
            let used = read("mem_info_vram_used")
                .and_then(|s| s.parse::<u64>().ok())
                .filter(|n| total.is_some_and(|total| *n <= total));
            if percent.is_none() && total.is_none() {
                return None;
            }
            let id = read("device").unwrap_or_else(|| "unknown".into());
            let name = read("product_name")
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| format!("AMD {name} PCI 0x1002:{id}"));
            Some(GpuReading {
                name,
                percent,
                memory_total_bytes: total,
                memory_used_bytes: used,
                source: "AMD amdgpu sysfs",
            })
        })
        .collect()
}
fn query_gpu() -> GpuObservation {
    let readings = amd_readings(Path::new("/sys/class/drm"));
    let reason = "GPU counters unavailable in DRM sysfs";
    let reading = readings
        .into_iter()
        .max_by_key(|g| g.memory_total_bytes.unwrap_or(0));
    let status = match &reading {
        Some(g) if g.percent.is_some() && g.memory_used_bytes.is_some() => {
            "Observed system GPU and VRAM"
        }
        Some(_) => "Partial GPU metrics: this driver does not expose all counters",
        None => reason,
    }
    .to_owned();
    GpuObservation {
        observed_utc_ms: paths::now(),
        reading,
        status,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cpu_delta_rejects_resets_and_avoids_double_counting_guests() {
        assert_eq!(
            cpu_counters("cpu  10 2 8 70 10 1 1 3 8 2\ncpu0 0"),
            Some((105, 80))
        );
        assert_eq!(cpu_percent((100, 75), (200, 150)), Some(25.0));
        assert_eq!(cpu_percent((200, 150), (100, 75)), None);
        assert_eq!(cpu_percent((100, 75), (100, 75)), None);
        assert_eq!(cpu_percent((100, 75), (110, 90)), None);
        assert_eq!(cpu_counters("cpu 1 2 invalid 4 5"), None);
    }
    #[test]
    fn amd_sysfs_reads_only_real_supported_card_counters() {
        let dir = std::env::temp_dir().join(format!("argus-drm-{}", crate::editor::unique()));
        fs::create_dir(&dir).unwrap();
        for (card, vendor) in [
            ("card0", "0x8086"),
            ("card1", "0x1002"),
            ("card1-DP-1", "0x1002"),
        ] {
            let device = dir.join(card).join("device");
            fs::create_dir_all(&device).unwrap();
            for (field, value) in [
                ("vendor", vendor),
                ("device", "0x744c"),
                ("gpu_busy_percent", "34\n"),
                ("mem_info_vram_total", "8589934592\n"),
                ("mem_info_vram_used", "2147483648\n"),
            ] {
                fs::write(device.join(field), value).unwrap();
            }
        }
        let r = amd_readings(&dir);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r.len(), 1);
        assert!(r[0].name.contains("card1"));
        assert_eq!(r[0].percent, Some(34.0));
        assert_eq!(
            memory_percent(r[0].memory_used_bytes, r[0].memory_total_bytes),
            Some(25.0)
        );
    }
    #[test]
    fn histories_are_bounded_and_unavailable_is_a_gap_not_zero() {
        let mut history = vec![];
        for now in 0..80 {
            push_history(&mut history, now, Some(now as f64));
        }
        push_history(&mut history, 80, None);
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(history[0], (21, Some(21.0)));
        assert_eq!(history[59], (80, None));
        push_history(&mut history, 80, Some(f64::NAN));
        assert_eq!(history.len(), HISTORY_LIMIT);
        assert_eq!(history[59], (80, None));
        assert_eq!(memory_percent(Some(2), Some(1)), None);
        assert_eq!(memory_percent(Some(0), Some(1)), Some(0.0));
    }
    #[test]
    fn stale_or_unavailable_gpu_clears_previous_valid_values() {
        let mut s = Sampler::default();
        s.gpu = Some(GpuObservation {
            observed_utc_ms: 1000,
            reading: Some(GpuReading {
                name: "GPU".into(),
                percent: Some(80.0),
                memory_total_bytes: Some(100),
                memory_used_bytes: Some(50),
                source: "fixture",
            }),
            status: "Observed".into(),
        });
        s.apply_gpu(2000);
        assert_eq!(s.snapshot.gpu_percent, Some(80.0));
        s.apply_gpu(8000);
        assert_eq!(s.snapshot.gpu_percent, None);
        assert_eq!(s.snapshot.gpu_memory_used_bytes, None);
        assert!(s.snapshot.gpu_status.contains("stale"));
        s.gpu = Some(GpuObservation {
            observed_utc_ms: 9000,
            reading: None,
            status: "Driver disconnected".into(),
        });
        s.apply_gpu(9000);
        assert_eq!(s.snapshot.gpu_name, None);
        assert_eq!(s.snapshot.gpu_status, "Driver disconnected");
    }
}
