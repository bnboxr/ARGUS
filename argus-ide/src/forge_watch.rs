//! Native, read-only view of the Forge JSONL event stream. No training process is started.
use super::*;
use crate::forge_signal::{ForgeSignal, Snapshot};
use serde_json::Value;
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender};
use window::{label, line};
const LIMIT: u64 = 4 * 1024 * 1024;

#[derive(Default)]
struct Chart {
    last: Snapshot,
    series: std::collections::VecDeque<(u64, Option<f64>)>,
    checkpoint: Option<String>,
    skipped: usize,
}
fn filtered(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(140).collect()
}
fn parse(text: &str, now: Instant, wall: u64) -> Result<(Chart, ForgeSignal)> {
    let mut chart = Chart::default();
    let mut signal = ForgeSignal::default();
    let mut selected = None::<String>;
    let mut created = None;
    // Keep a single run: the most recent valid ID, never a mixture of jobs.
    for l in text.lines().rev() {
        if l.len() > 65536 {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            continue;
        };
        if v["kind"] == "forge" {
            if let Some(id) = v["id"].as_str().filter(|s| !s.is_empty() && s.len() <= 512) {
                selected = Some(id.into());
                break;
            }
        }
    }
    let id = selected.context("Nu există evenimente Forge valide în fișierul salvat")?;
    for l in text.lines().filter(|l| !l.trim().is_empty()) {
        if l.len() > 65536 {
            chart.skipped += 1;
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(l) else {
            chart.skipped += 1;
            continue;
        };
        if v["kind"] != "forge" || v["id"].as_str() != Some(id.as_str()) {
            continue;
        }
        let creation = v["created"].as_u64();
        let checkpoint = v["progress"]["checkpoint"]
            .as_str()
            .or_else(|| v["checkpoint"].as_str())
            .map(filtered);
        let snap = signal.observe(&Value::Array(vec![v]), Some(&id), now.elapsed(), wall);
        if created != creation || snap.step.zip(chart.last.step).is_some_and(|(x, y)| x < y) {
            chart.series.clear();
            chart.checkpoint = None;
        }
        if checkpoint.is_some() {
            chart.checkpoint = checkpoint;
        }
        created = creation;
        if let Some(step) = snap.step {
            if chart.series.back().is_some_and(|p| p.0 == step) {
                chart.series.pop_back();
            }
            chart.series.push_back((step, snap.loss));
            if chart.series.len() > 240 {
                chart.series.pop_front();
            }
        }
        chart.last = snap;
    }
    Ok((chart, signal))
}
fn log(
    root: &Path,
    rel: &str,
    prev: &mut Option<(u64, std::time::SystemTime, String)>,
) -> Result<Option<String>> {
    let p = safe(root, rel)?;
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&p)?;
    let m = f.metadata()?;
    ensure!(
        m.is_file() && m.len() <= LIMIT,
        "Jurnal Forge peste 4 MiB sau tip invalid"
    );
    if prev
        .as_ref()
        .is_some_and(|(len, t, _)| *len == m.len() && Some(*t) == m.modified().ok())
    {
        return Ok(None);
    }
    let mut text = String::new();
    f.take(LIMIT + 1).read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= LIMIT, "Jurnal peste limită");
    let digest = sha(text.as_bytes());
    let same = prev.as_ref().is_some_and(|(_, _, h)| *h == digest);
    *prev = Some((m.len(), m.modified()?, digest));
    Ok((!same).then_some(text))
}
pub struct Watch {
    _stop: SyncSender<()>,
    rx: Receiver<Result<Chart, String>>,
    chart: Result<Chart, String>,
}
impl Watch {
    pub fn start(root: &Path, name: &str) -> Result<Self> {
        ensure!(
            name.ends_with(".jsonl"),
            "Deschide un jurnal Forge cu extensia .jsonl"
        );
        let (root, name) = (root.to_owned(), name.to_owned());
        let (tx, rx) = sync_channel(1);
        let (hold, done) = sync_channel(1);
        std::thread::Builder::new()
            .name("forge-reader".into())
            .spawn(move || {
                let start = Instant::now();
                let mut state = None;
                let mut cached = None;
                loop {
                    let result = (|| -> Result<Chart> {
                        if let Some(text) = log(&root, &name, &mut cached)? {
                            state = Some(parse(&text, start, hardware::now())?);
                        }
                        let (chart, signal) = state.as_ref().context("Jurnal indisponibil")?;
                        Ok(Chart {
                            last: signal.frame(start.elapsed(), hardware::now()),
                            series: chart.series.clone(),
                            checkpoint: chart.checkpoint.clone(),
                            skipped: chart.skipped,
                        })
                    })();
                    if result.is_err() {
                        cached = None;
                        state = None;
                    }
                    if tx.send(result.map_err(|e| e.to_string())).is_err() {
                        break;
                    }
                    if !matches!(
                        done.recv_timeout(Duration::from_secs(1)),
                        Err(RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })?;
        Ok(Self {
            _stop: hold,
            rx,
            chart: Err("Citesc jurnalul salvat…".into()),
        })
    }
    pub fn poll(&mut self) -> bool {
        if let Ok(c) = self.rx.try_recv() {
            self.chart = c;
            true
        } else {
            false
        }
    }
    pub fn draw(&self, R(x, y, w, h): R) {
        let caption = |dy: f64, t: &str| label(x + 18., y + dy, t, 12., 1, 0xdddddd, w - 35.);
        let c = match &self.chart {
            Ok(v) => v,
            Err(e) => {
                caption(68., e);
                return;
            }
        };
        let m = &c.last;
        let number = |x: Option<u64>| x.map_or_else(|| "—".into(), |x| x.to_string());
        caption(
            62.,
            &format!(
                "Forge   {}   ·   {}   ·   pas {} / {}   ·   loss {}",
                filtered(m.run_id.as_deref().unwrap_or("—"))
                    .chars()
                    .take(24)
                    .collect::<String>(),
                m.state.as_str(),
                number(m.step),
                number(m.total_steps),
                m.loss.map_or_else(|| "—".into(), |x| format!("{x:.5}"))
            ),
        );
        let top = y + 76.;
        let bottom = y + h - 39.;
        let mut range = None::<(f64, f64)>;
        for z in c.series.iter().filter_map(|p| p.1) {
            range = Some(range.map_or((z, z), |(a, b)| (a.min(z), b.max(z))))
        }
        if let (Some((lo, hi)), Some((a, _)), Some((b, _))) =
            (range, c.series.front(), c.series.back())
        {
            let mut prev = None;
            for &(step, loss) in &c.series {
                let Some(z) = loss else {
                    prev = None;
                    continue;
                };
                let xx = x + 20. + (step - a) as f64 / (b - a).max(1) as f64 * (w - 42.);
                let frac = if hi > lo { (z - lo) / (hi - lo) } else { 0.5 };
                if !frac.is_finite() {
                    prev = None;
                    continue;
                }
                let yy = bottom - frac * (bottom - top);
                if let Some((px, py)) = prev {
                    line(px, py, xx, yy, 0xffffff, 0.64, 1.3);
                }
                R(xx - 1.6, yy - 1.6, 3.2, 3.2).fill(1.6, 0xffffff, 1.);
                prev = Some((xx, yy));
            }
        } else {
            caption(99., "Niciun loss raportat");
        }
        caption(
            h - 14.,
            &format!(
                "{} puncte  ·  {} rânduri invalide  ·  checkpoint  {}",
                c.series.len(),
                c.skipped,
                c.checkpoint.as_deref().unwrap_or("—")
            ),
        );
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn separate_runs_and_keep_gaps() {
        let text = r#"{"id":"a","kind":"forge","progress":{"step":2,"loss":0.2}}
{"id":"b","kind":"forge","progress":{"step":1,"loss":0.5}}
{"id":"a","kind":"forge","progress":{"step":3,"loss":0.1}}
{"id":"b","kind":"forge","progress":{"step":2}}
{"id":"b","kind":"forge","progress":{"step":3,"loss":0.4}}
{"incomplete"#;
        let (c, _) = super::parse(text, super::Instant::now(), 0).unwrap();
        assert_eq!(c.last.run_id.as_deref(), Some("b"));
        assert_eq!(c.skipped, 1);
        assert_eq!(c.series.len(), 3);
        assert_eq!(c.series[1].1, None);
    }
}
