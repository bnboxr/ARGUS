//! Query the filesystem that holds the open workspace without blocking Core on a slow mount.
use crate::hardware::{self as paths, DiskSpace};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};

struct Observation {
    path: PathBuf,
    started: Instant,
    observed_ms: u64,
    space: Option<DiskSpace>,
}
struct Worker {
    requests: SyncSender<PathBuf>,
    results: Receiver<Observation>,
}

#[derive(Default)]
pub(crate) struct WorkspaceDisk {
    worker: Option<Worker>,
    pending: bool,
    latest: Option<Observation>,
}

impl Worker {
    fn start() -> std::io::Result<Self> {
        let (requests, input) = mpsc::sync_channel::<PathBuf>(1);
        let (output, results) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("argus-workspace-disk".into())
            .spawn(move || {
                while let Ok(path) = input.recv() {
                    let started = Instant::now();
                    let space = paths::disk_space(&path).ok();
                    if output
                        .send(Observation {
                            path,
                            space,
                            started,
                            observed_ms: paths::now(),
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })?;
        Ok(Self { requests, results })
    }
}

impl WorkspaceDisk {
    pub fn poll(&mut self, path: &Path) -> Option<(DiskSpace, u64)> {
        if self.worker.is_none() {
            self.worker = Worker::start().ok();
        }
        let worker = self.worker.as_ref()?;
        if let Ok(observation) = worker.results.try_recv() {
            self.pending = false;
            self.latest = Some(observation);
        }
        let current = self.latest.as_ref().filter(|o| o.path == path);
        if !self.pending && current.is_none_or(|o| o.started.elapsed() >= Duration::from_secs(3)) {
            self.pending = worker.requests.try_send(path.to_owned()).is_ok();
        }
        current
            .filter(|o| o.started.elapsed() < Duration::from_secs(10))
            .and_then(|o| Some((o.space?, o.observed_ms)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_workspace_never_reports_a_previous_mount() {
        let (requests, inbox) = mpsc::sync_channel(1);
        let (out, results) = mpsc::sync_channel(1);
        let mut meter = WorkspaceDisk {
            worker: Some(Worker { requests, results }),
            ..Default::default()
        };
        let a = Path::new("/project/a");
        let b = Path::new("/project/b");
        assert!(meter.poll(a).is_none());
        assert_eq!(inbox.try_recv().unwrap(), a);
        assert!(meter.poll(b).is_none());
        let reading = |p: &Path| Observation {
            path: p.into(),
            started: Instant::now(),
            observed_ms: 12,
            space: Some(DiskSpace {
                total: 100,
                used: 20,
                available: 70,
            }),
        };
        out.send(reading(a)).unwrap();
        assert!(meter.poll(b).is_none());
        assert_eq!(inbox.try_recv().unwrap(), b);
        out.send(reading(b)).unwrap();
        assert_eq!(meter.poll(b).unwrap().0.used, 20);
        meter.latest.as_mut().unwrap().started = Instant::now() - Duration::from_secs(20);
        assert!(meter.poll(b).is_none());
        assert_eq!(inbox.try_recv().unwrap(), b);
        let mut failed = reading(b);
        failed.space = None;
        out.send(failed).unwrap();
        assert!(meter.poll(b).is_none());
    }
}
