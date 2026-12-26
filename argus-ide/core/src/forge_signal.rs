//! Training observations for the native Forge visualizer.
//!
//! Geometry may ease between these observations, but only an actually observed
//! increasing optimizer step can produce a training pulse. A render timer never
//! advances steps, loss, throughput, progress or the pulse sequence.
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, time::Duration};

pub const STALE_AFTER_MS: u64 = 15_000;
pub const PULSE_DURATION_MS: u64 = 1_200;
const MAX_TRACKED_RUNS: usize = 16;
const MAX_SCANNED_JOBS: usize = 1_024;
const MAX_ID_BYTES: usize = 512;
const FUTURE_CLOCK_TOLERANCE_MS: u64 = 2_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ForgeState {
    #[default]
    Idle,
    Preparing,
    Training,
    Evaluating,
    Exporting,
    Submitted,
    Paused,
    /// No fresh telemetry. This does not diagnose a hung training process.
    Stalled,
    Completed,
    Cancelled,
    Error,
    Unavailable,
}
impl ForgeState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Preparing => "preparing",
            Self::Training => "training",
            Self::Evaluating => "evaluating",
            Self::Exporting => "exporting",
            Self::Submitted => "submitted",
            Self::Paused => "paused",
            Self::Stalled => "stalled",
            Self::Completed => "completed",
            Self::Cancelled => "cancelled",
            Self::Error => "error",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LossTrend {
    #[default]
    Unknown,
    Improving,
    Flat,
    Worsening,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Snapshot {
    pub run_id: Option<String>,
    pub phase: String,
    pub state: ForgeState,
    pub detail: String,
    pub running: bool,
    pub step: Option<u64>,
    pub total_steps: Option<u64>,
    pub progress: Option<f32>,
    pub epoch: Option<f64>,
    pub loss: Option<f64>,
    pub loss_delta: Option<f64>,
    pub loss_trend: LossTrend,
    /// Optimizer steps per second from two strictly increasing trainer timestamps.
    /// Poll/render frequency is never used as a training throughput measurement.
    pub steps_per_second: Option<f64>,
    pub elapsed_ms: Option<u64>,
    /// Age of the latest valid trainer timestamp; None is unknown, never zero.
    pub metric_age_ms: Option<u64>,
    pub observation_age_ms: Option<u64>,
    pub metric_timestamp_known: bool,
    pub metrics_stale: bool,
    pub pulse_sequence: u64,
    pub metric_generation: u64,
    /// Last observed advance, paired with pulse_sequence; not a new event on
    /// every render or repeated snapshot.
    pub step_delta: Option<u64>,
    /// A normalized presentation envelope, not GPU usage or model progress.
    pub energy: f32,
    pub source_truncated: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Observation {
    id: String,
    phase: String,
    status: String,
    detail: String,
    error: Option<String>,
    created: Option<u64>,
    updated: Option<u64>,
    timestamp: Option<u64>,
    timestamp_invalid: bool,
    step: Option<u64>,
    total: Option<u64>,
    epoch: Option<f64>,
    loss: Option<f64>,
    cancelled: bool,
}

impl Observation {
    fn parse(job: &Value, wall_ms: u64) -> Option<Self> {
        if job["kind"] != "forge" {
            return None;
        }
        let id = job["id"]
            .as_str()
            .filter(|id| !id.is_empty() && id.len() <= MAX_ID_BYTES)?;
        let progress = &job["progress"];
        let timestamp_raw = progress["time"].as_f64();
        let timestamp = timestamp_raw.and_then(|seconds| {
            let millis = seconds * 1_000.;
            (millis.is_finite() && millis > 0. && millis <= u64::MAX as f64)
                .then_some(millis as u64)
                .filter(|millis| *millis <= wall_ms.saturating_add(FUTURE_CLOCK_TOLERANCE_MS))
        });
        Some(Self {
            id: id.into(),
            phase: bounded(progress["phase"].as_str().unwrap_or(""), 80),
            status: bounded(job["status"].as_str().unwrap_or("unknown"), 40),
            detail: bounded(progress["detail"].as_str().unwrap_or(""), 512),
            error: job["error"].as_str().map(|error| bounded(error, 512)),
            created: job["created"]
                .as_u64()
                .filter(|created| *created > 0 && *created <= wall_ms),
            updated: job["updated"]
                .as_u64()
                .filter(|updated| *updated > 0 && *updated <= wall_ms),
            timestamp,
            timestamp_invalid: timestamp_raw.is_some() && timestamp.is_none(),
            step: progress["step"]
                .as_u64()
                .or_else(|| progress["steps"].as_u64()),
            total: progress["total_steps"].as_u64().filter(|total| *total > 0),
            epoch: finite(&progress["epoch"]).filter(|epoch| *epoch >= 0.),
            loss: finite(&progress["loss"]),
            cancelled: progress["cancelled"] == true,
        })
    }

    fn state(&self) -> ForgeState {
        if self.cancelled
            || matches!(self.phase.as_str(), "cancelled" | "canceled" | "stopped")
            || matches!(self.status.as_str(), "cancelled" | "canceled" | "stopped")
        {
            return ForgeState::Cancelled;
        }
        if self.status == "failed"
            || self.error.is_some()
            || matches!(self.phase.as_str(), "error" | "failed")
        {
            return ForgeState::Error;
        }
        if self.status == "paused" || self.phase == "paused" {
            return ForgeState::Paused;
        }
        // A successful submission process is not completed cloud training.
        if matches!(self.phase.as_str(), "submitted" | "submitted_not_verified") {
            return ForgeState::Submitted;
        }
        if self.status == "completed" || matches!(self.phase.as_str(), "complete" | "completed") {
            return ForgeState::Completed;
        }
        if self.status != "running" {
            return ForgeState::Unavailable;
        }
        match self.phase.as_str() {
            "training" => ForgeState::Training,
            "evaluation" | "evaluating" => ForgeState::Evaluating,
            "export" | "exporting" | "quantization" => ForgeState::Exporting,
            _ => ForgeState::Preparing,
        }
    }
}

fn bounded(text: &str, characters: usize) -> String {
    text.chars().take(characters).collect()
}
fn finite(value: &Value) -> Option<f64> {
    value.as_f64().filter(|number| number.is_finite())
}
fn millis(duration: Duration) -> u64 {
    duration.as_millis().min(u64::MAX as u128) as u64
}

#[derive(Clone, Debug)]
struct Point {
    step: u64,
    timestamp: Option<u64>,
    loss: Option<f64>,
}

#[derive(Debug)]
struct Run {
    observation: Observation,
    last_changed: Duration,
    last_seen_order: u64,
    point: Option<Point>,
    previous: Option<Point>,
    last_pulse: Option<Duration>,
    pulse_sequence: u64,
    generation: u64,
    step_delta: Option<u64>,
    total: Option<u64>,
    epoch: Option<f64>,
}
impl Run {
    fn new(observation: Observation, now: Duration, order: u64) -> Self {
        let point = observation.step.map(|step| Point {
            step,
            timestamp: observation.timestamp,
            loss: observation.loss,
        });
        Self {
            total: observation.total,
            epoch: observation.epoch,
            observation,
            last_changed: now,
            last_seen_order: order,
            point,
            previous: None,
            last_pulse: None,
            pulse_sequence: 0,
            generation: 0,
            step_delta: None,
        }
    }

    fn observe(&mut self, next: Observation, now: Duration, wall_ms: u64, order: u64) {
        self.last_seen_order = order;
        if next.created != self.observation.created {
            *self = Self::new(next, now, order);
            return;
        }
        if next == self.observation {
            return;
        }
        self.last_changed = now;
        if next
            .step
            .zip(self.point.as_ref())
            .is_some_and(|(step, point)| {
                step < point.step
                    && next
                        .timestamp
                        .zip(point.timestamp)
                        .is_some_and(|(new, old)| new < old)
            })
        {
            // Retain the newer measurements when a delayed snapshot arrives;
            // a terminal job status is still authoritative and may stop motion.
            let mut preserved = next;
            let point = self.point.as_ref().expect("matched current point");
            preserved.step = Some(point.step);
            preserved.timestamp = self.observation.timestamp;
            preserved.loss = point.loss;
            preserved.total = self.total;
            preserved.epoch = self.epoch;
            if preserved.state() != ForgeState::Training {
                self.last_pulse = None;
            }
            self.observation = preserved;
            return;
        }
        if self.observation.state() == ForgeState::Paused && next.state() == ForgeState::Training {
            // Resume establishes an active-training baseline. Do not report
            // the pre-pause rate as new live throughput or replay its pulse.
            self.point = next
                .step
                .or_else(|| self.point.as_ref().map(|point| point.step))
                .map(|step| Point {
                    step,
                    timestamp: next.timestamp,
                    loss: next
                        .loss
                        .or_else(|| self.point.as_ref().and_then(|point| point.loss)),
                });
            self.previous = None;
            self.last_pulse = None;
            self.step_delta = None;
            self.generation = self.generation.saturating_add(1);
            self.total = next.total.or(self.total);
            self.epoch = next.epoch.or(self.epoch);
            self.observation = next;
            return;
        }
        self.total = next.total.or(self.total);
        self.epoch = next.epoch.or(self.epoch);
        if let Some(step) = next.step {
            if let Some(point) = &self.point {
                if step < point.step {
                    // A lower step with a new/unknown clock denotes a new
                    // metric segment and must not borrow the old slope.
                    self.generation = self.generation.saturating_add(1);
                    self.previous = None;
                    self.point = Some(Point {
                        step,
                        timestamp: next.timestamp,
                        loss: next.loss,
                    });
                    self.last_pulse = None;
                    self.step_delta = None;
                    self.total = next.total;
                    self.epoch = next.epoch;
                } else if step > point.step {
                    let delta = step - point.step;
                    let clock_regressed = next
                        .timestamp
                        .zip(point.timestamp)
                        .is_some_and(|(new, old)| new < old);
                    self.previous = self.point.take();
                    self.point = Some(Point {
                        step,
                        timestamp: if clock_regressed {
                            None
                        } else {
                            next.timestamp
                        },
                        loss: next.loss,
                    });
                    self.step_delta = Some(delta);
                    let fresh_on_arrival = !next.timestamp_invalid
                        && next
                            .timestamp
                            .is_none_or(|time| wall_ms.saturating_sub(time) <= STALE_AFTER_MS);
                    if next.state() == ForgeState::Training && fresh_on_arrival {
                        self.last_pulse = Some(now);
                        self.pulse_sequence = self.pulse_sequence.saturating_add(1);
                    } else {
                        self.last_pulse = None;
                    }
                } else if let Some(point) = &mut self.point {
                    // Same-step log details may fill a missing value. They do
                    // not create a new event or shift the optimizer-step clock.
                    point.loss = next.loss.or(point.loss);
                    point.timestamp = point.timestamp.or(next.timestamp);
                }
            } else {
                // Connecting midway through a run establishes a baseline; do
                // not synthesize a burst for all unseen historical steps.
                self.point = Some(Point {
                    step,
                    timestamp: next.timestamp,
                    loss: next.loss,
                });
                self.last_pulse = None;
                self.step_delta = None;
            }
        }
        if next.state() != ForgeState::Training {
            self.last_pulse = None;
        }
        self.observation = next;
    }

    fn frame(&self, now: Duration, wall_ms: u64) -> Snapshot {
        let observation = &self.observation;
        let age = millis(now.saturating_sub(self.last_changed));
        let metric_age = observation
            .timestamp
            .filter(|time| *time <= wall_ms.saturating_add(FUTURE_CLOCK_TOLERANCE_MS))
            .map(|time| wall_ms.saturating_sub(time));
        let clock_invalid_now = observation.timestamp.is_some() && metric_age.is_none();
        let stale = observation.timestamp_invalid
            || clock_invalid_now
            || metric_age.map_or(age > STALE_AFTER_MS, |age| age > STALE_AFTER_MS);
        let base_state = observation.state();
        let state = if stale
            && matches!(
                base_state,
                ForgeState::Training | ForgeState::Evaluating | ForgeState::Exporting
            ) {
            ForgeState::Stalled
        } else {
            base_state
        };
        let energy = if state == ForgeState::Training {
            self.last_pulse
                .filter(|pulse| now >= *pulse)
                .map(|pulse| {
                    let age = millis(now - pulse) as f32;
                    (1. - age / PULSE_DURATION_MS as f32).clamp(0., 1.).powi(2)
                })
                .unwrap_or(0.)
        } else {
            0.
        };
        let point = self.point.as_ref();
        let loss = point.and_then(|point| point.loss);
        let loss_delta = point
            .zip(self.previous.as_ref())
            .and_then(|(current, previous)| {
                current
                    .loss
                    .zip(previous.loss)
                    .map(|(current, previous)| current - previous)
                    .filter(|delta| delta.is_finite())
            });
        let loss_trend = loss_delta.map_or(LossTrend::Unknown, |delta| {
            if delta.abs() < 1e-9 {
                LossTrend::Flat
            } else if delta < 0. {
                LossTrend::Improving
            } else {
                LossTrend::Worsening
            }
        });
        let throughput = if state == ForgeState::Training {
            point
                .zip(self.previous.as_ref())
                .and_then(|(current, previous)| {
                    let (current_time, previous_time) =
                        current.timestamp.zip(previous.timestamp)?;
                    if current_time <= previous_time || current.step <= previous.step {
                        return None;
                    }
                    Some(
                        (current.step - previous.step) as f64 * 1_000.
                            / (current_time - previous_time) as f64,
                    )
                })
                .filter(|rate| rate.is_finite())
        } else {
            None
        };
        let running = observation.status == "running";
        let ended = if running {
            Some(wall_ms)
        } else {
            observation.updated
        };
        let elapsed = observation
            .created
            .zip(ended)
            .and_then(|(created, ended)| ended.checked_sub(created));
        let step = point.map(|point| point.step);
        let progress = step
            .zip(self.total)
            .filter(|(_, total)| *total > 0)
            .map(|(step, total)| (step as f64 / total as f64).clamp(0., 1.) as f32);
        Snapshot {
            run_id: Some(observation.id.clone()),
            phase: observation.phase.clone(),
            state,
            detail: if state == ForgeState::Stalled {
                "No fresh Forge metrics; process liveness is not determined by this visualizer"
                    .into()
            } else {
                observation
                    .error
                    .clone()
                    .unwrap_or_else(|| observation.detail.clone())
            },
            running,
            step,
            total_steps: self.total,
            progress,
            epoch: self.epoch,
            loss,
            loss_delta,
            loss_trend,
            steps_per_second: throughput,
            elapsed_ms: elapsed,
            metric_age_ms: metric_age,
            observation_age_ms: Some(age),
            metric_timestamp_known: metric_age.is_some(),
            metrics_stale: stale,
            pulse_sequence: self.pulse_sequence,
            metric_generation: self.generation,
            step_delta: self.step_delta,
            energy,
            source_truncated: false,
        }
    }
}

#[derive(Default, Debug)]
pub struct ForgeSignal {
    runs: BTreeMap<String, Run>,
    selected: Option<String>,
    unavailable: Option<String>,
    order: u64,
    source_truncated: bool,
}
impl ForgeSignal {
    /// Consume the Core snapshot's `jobs` array. `now` is a caller-owned
    /// monotonic duration; `wall_ms` is only for actual trainer UNIX timestamps.
    /// An explicit selection that is absent remains unavailable, rather than
    /// silently displaying a different model's measurements.
    pub fn observe(
        &mut self,
        jobs: &Value,
        selected_run: Option<&str>,
        now: Duration,
        wall_ms: u64,
    ) -> Snapshot {
        let jobs = jobs.as_array().or_else(|| jobs["jobs"].as_array());
        self.source_truncated = jobs.is_some_and(|jobs| jobs.len() > MAX_SCANNED_JOBS);
        let candidates = || {
            jobs.into_iter()
                .flatten()
                .rev()
                .take(MAX_SCANNED_JOBS)
                .filter(|job| {
                    job["kind"] == "forge"
                        && job["id"]
                            .as_str()
                            .is_some_and(|id| !id.is_empty() && id.len() <= MAX_ID_BYTES)
                })
        };
        let selected = if let Some(id) = selected_run {
            candidates().find(|job| job["id"] == id)
        } else {
            let key = |job: &Value| {
                let status = job["status"].as_str().unwrap_or("");
                let phase = job["progress"]["phase"].as_str().unwrap_or("");
                let active = matches!(status, "running" | "paused")
                    && !job["error"].is_string()
                    && job["progress"]["cancelled"] != true
                    && !matches!(
                        phase,
                        "complete"
                            | "completed"
                            | "cancelled"
                            | "canceled"
                            | "stopped"
                            | "failed"
                            | "error"
                            | "submitted"
                            | "submitted_not_verified"
                    );
                (active, job["created"].as_u64().unwrap_or(0))
            };
            candidates().max_by(|left, right| {
                key(left)
                    .cmp(&key(right))
                    .then_with(|| left["id"].as_str().cmp(&right["id"].as_str()))
            })
        };
        let Some(selected) = selected.and_then(|job| Observation::parse(job, wall_ms)) else {
            self.selected = None;
            self.unavailable = selected_run.map(|id| bounded(id, MAX_ID_BYTES));
            return self.frame(now, wall_ms);
        };
        self.unavailable = None;
        self.selected = Some(selected.id.clone());
        self.order = self.order.saturating_add(1);
        if let Some(run) = self.runs.get_mut(&selected.id) {
            run.observe(selected, now, wall_ms, self.order);
        } else {
            if self.runs.len() >= MAX_TRACKED_RUNS {
                if let Some(id) = self
                    .runs
                    .iter()
                    .min_by_key(|(_, run)| run.last_seen_order)
                    .map(|(id, _)| id.clone())
                {
                    self.runs.remove(&id);
                }
            }
            self.runs
                .insert(selected.id.clone(), Run::new(selected, now, self.order));
        }
        self.frame(now, wall_ms)
    }

    pub fn frame(&self, now: Duration, wall_ms: u64) -> Snapshot {
        let mut snapshot = self
            .selected
            .as_ref()
            .and_then(|id| self.runs.get(id))
            .map(|run| run.frame(now, wall_ms))
            .unwrap_or_else(|| Snapshot {
                run_id: self.unavailable.clone(),
                state: if self.unavailable.is_some() {
                    ForgeState::Unavailable
                } else {
                    ForgeState::Idle
                },
                ..Snapshot::default()
            });
        snapshot.source_truncated = self.source_truncated;
        snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const WALL: u64 = 1_800_000_000_000;
    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }
    fn job(id: &str, step: u64, time_ms: u64, loss: f64) -> Value {
        json!({"id":id,"kind":"forge","status":"running","created":WALL-1_000,"updated":WALL-1_000,
            "progress":{"phase":"training","time":time_ms as f64 / 1_000.,"step":step,"total_steps":20,"loss":loss}})
    }

    #[test]
    fn first_observation_is_baseline_and_only_new_training_steps_pulse() {
        let mut signal = ForgeSignal::default();
        let first = job("a", 7, WALL, 0.7);
        let initial = signal.observe(&json!([first.clone()]), None, ms(0), WALL);
        assert_eq!(initial.step, Some(7));
        assert_eq!(initial.energy, 0.);
        assert_eq!(initial.pulse_sequence, 0);
        let next = job("a", 8, WALL + 1_000, 0.6);
        let observed = signal.observe(&json!([next.clone()]), None, ms(1_000), WALL + 1_000);
        assert_eq!(observed.pulse_sequence, 1);
        assert_eq!(observed.step_delta, Some(1));
        assert_eq!(observed.energy, 1.);
        assert_eq!(observed.steps_per_second, Some(1.));
        assert_eq!(observed.loss_trend, LossTrend::Improving);
        let duplicate = signal.observe(&json!([next]), None, ms(1_500), WALL + 1_500);
        assert_eq!(duplicate.pulse_sequence, 1);
        assert!(duplicate.energy > 0. && duplicate.energy < observed.energy);
        assert_eq!(signal.frame(ms(3_000), WALL + 3_000).energy, 0.);
    }

    #[test]
    fn unknown_total_and_time_remain_unknown_even_when_step_is_zero() {
        let mut signal = ForgeSignal::default();
        let value = json!([{"id":"a","kind":"forge","status":"running","progress":{"phase":"training","step":0,"total_steps":0}}]);
        let first = signal.observe(&value, None, ms(0), WALL);
        assert_eq!(first.step, Some(0));
        assert_eq!(first.progress, None);
        assert_eq!(first.metric_age_ms, None);
        assert_eq!(first.steps_per_second, None);
        assert!(!first.metric_timestamp_known);
        let mut second = value;
        second[0]["progress"]["step"] = json!(1);
        let observed = signal.observe(&second, None, ms(1_000), WALL + 1_000);
        assert_eq!(observed.energy, 1.);
        assert_eq!(observed.steps_per_second, None);
        assert_eq!(observed.progress, None);
    }

    #[test]
    fn interleaved_runs_never_mix_steps_loss_or_rate_and_explicit_selection_is_stable() {
        let mut signal = ForgeSignal::default();
        let a = job("a", 10, WALL, 1.);
        let mut b = job("b", 2, WALL, 8.);
        b["created"] = json!(WALL - 500);
        let baseline = signal.observe(&json!([a.clone(), b.clone()]), Some("a"), ms(0), WALL);
        assert_eq!(baseline.run_id.as_deref(), Some("a"));
        let switched = signal.observe(
            &json!([a.clone(), b.clone()]),
            Some("b"),
            ms(100),
            WALL + 100,
        );
        assert_eq!(switched.loss, Some(8.));
        assert_eq!(switched.steps_per_second, None);
        assert_eq!(switched.energy, 0.);
        let mut next_a = job("a", 11, WALL + 1_000, 0.5);
        let resumed = signal.observe(
            &json!([next_a.clone(), b.clone()]),
            Some("a"),
            ms(1_000),
            WALL + 1_000,
        );
        assert_eq!(resumed.loss, Some(0.5));
        assert_eq!(resumed.steps_per_second, Some(1.));
        next_a["status"] = json!("completed");
        let default = signal.observe(&json!([next_a, b]), None, ms(1_100), WALL + 1_100);
        assert_eq!(default.run_id.as_deref(), Some("b"));
        assert_eq!(
            signal
                .observe(&json!([a]), Some("missing"), ms(2_000), WALL + 2_000)
                .state,
            ForgeState::Unavailable
        );
    }

    #[test]
    fn reset_and_same_step_correction_do_not_borrow_old_slopes_or_create_activity() {
        let mut signal = ForgeSignal::default();
        signal.observe(&json!([job("a", 10, WALL, 1.)]), None, ms(0), WALL);
        signal.observe(
            &json!([job("a", 11, WALL + 1_000, 0.8)]),
            None,
            ms(1_000),
            WALL + 1_000,
        );
        let reset = signal.observe(
            &json!([job("a", 0, WALL + 2_000, 5.)]),
            None,
            ms(2_000),
            WALL + 2_000,
        );
        assert_eq!(reset.metric_generation, 1);
        assert_eq!(reset.energy, 0.);
        assert_eq!(reset.steps_per_second, None);
        assert_eq!(reset.loss_delta, None);
        assert_eq!(reset.loss_trend, LossTrend::Unknown);
        let corrected = signal.observe(
            &json!([job("a", 0, WALL + 2_100, 4.)]),
            None,
            ms(2_100),
            WALL + 2_100,
        );
        assert_eq!(corrected.pulse_sequence, 1);
        assert_eq!(corrected.energy, 0.);
        assert_eq!(corrected.loss, Some(4.));
        assert_eq!(corrected.loss_delta, None);
    }

    #[test]
    fn duplicate_reports_do_not_refresh_stale_metrics_and_frames_never_create_steps() {
        let mut signal = ForgeSignal::default();
        let baseline = job("a", 1, WALL, 1.);
        signal.observe(&json!([baseline.clone()]), None, ms(0), WALL);
        let stale = signal.observe(
            &json!([baseline]),
            None,
            ms(STALE_AFTER_MS + 1),
            WALL + STALE_AFTER_MS + 1,
        );
        assert_eq!(stale.state, ForgeState::Stalled);
        assert!(stale.metrics_stale);
        assert_eq!(stale.step, Some(1));
        assert_eq!(stale.energy, 0.);
        assert_eq!(signal.frame(ms(90_000), WALL + 90_000).pulse_sequence, 0);
    }

    #[test]
    fn pause_cancel_failure_completion_and_cloud_submission_stop_training_pulses() {
        for (status, phase, state) in [
            ("running", "paused", ForgeState::Paused),
            ("running", "cancelled", ForgeState::Cancelled),
            ("failed", "training", ForgeState::Error),
            ("completed", "complete", ForgeState::Completed),
            ("completed", "submitted", ForgeState::Submitted),
        ] {
            let mut signal = ForgeSignal::default();
            signal.observe(&json!([job("a", 1, WALL, 1.)]), None, ms(0), WALL);
            signal.observe(
                &json!([job("a", 2, WALL + 1_000, 0.8)]),
                None,
                ms(1_000),
                WALL + 1_000,
            );
            let mut final_job = job("a", 3, WALL + 1_100, 0.7);
            final_job["status"] = json!(status);
            final_job["progress"]["phase"] = json!(phase);
            let final_state = signal.observe(&json!([final_job]), None, ms(1_100), WALL + 1_100);
            assert_eq!(final_state.state, state);
            assert_eq!(final_state.energy, 0.);
            assert_eq!(final_state.steps_per_second, None);
            assert_eq!(final_state.pulse_sequence, 1);
        }
    }

    #[test]
    fn source_clock_regression_and_future_timestamp_do_not_invent_throughput() {
        let mut signal = ForgeSignal::default();
        signal.observe(&json!([job("a", 1, WALL, 1.)]), None, ms(0), WALL);
        let regressed = signal.observe(
            &json!([job("a", 2, WALL - 1_000, 0.8)]),
            None,
            ms(1_000),
            WALL + 1_000,
        );
        assert_eq!(regressed.steps_per_second, None);
        let recovered = signal.observe(
            &json!([job("a", 3, WALL + 2_000, 0.7)]),
            None,
            ms(2_000),
            WALL + 2_000,
        );
        assert_eq!(recovered.steps_per_second, None);
        let future = signal.observe(
            &json!([job("a", 4, WALL + 60_000, 0.6)]),
            None,
            ms(3_000),
            WALL + 3_000,
        );
        assert!(future.metrics_stale);
        assert_eq!(future.metric_age_ms, None);
        assert_eq!(future.energy, 0.);
        assert_eq!(future.steps_per_second, None);
    }

    #[test]
    fn cache_is_bounded_and_job_id_reuse_establishes_a_new_baseline() {
        let mut signal = ForgeSignal::default();
        for n in 0..40 {
            signal.observe(
                &json!([job(&format!("run-{n}"), 9, WALL, 1.)]),
                None,
                ms(n),
                WALL,
            );
        }
        assert_eq!(signal.runs.len(), MAX_TRACKED_RUNS);
        let mut reused = job("run-39", 100, WALL, 10.);
        reused["created"] = json!(WALL - 100);
        let baseline = signal.observe(&json!([reused]), None, ms(100), WALL);
        assert_eq!(baseline.energy, 0.);
        assert_eq!(baseline.loss_delta, None);
        assert_eq!(baseline.steps_per_second, None);
        assert_eq!(baseline.pulse_sequence, 0);
    }

    #[test]
    fn delayed_old_snapshot_cannot_roll_back_newer_loss_or_total() {
        let mut signal = ForgeSignal::default();
        signal.observe(&json!([job("a", 10, WALL, 1.)]), None, ms(0), WALL);
        let fresh = signal.observe(
            &json!([job("a", 11, WALL + 1_000, 0.8)]),
            None,
            ms(1_000),
            WALL + 1_000,
        );
        let mut late = job("a", 3, WALL - 1_000, 9.);
        late["progress"]["total_steps"] = json!(100);
        let observed = signal.observe(&json!([late]), None, ms(1_100), WALL + 1_100);
        assert_eq!(observed.step, Some(11));
        assert_eq!(observed.total_steps, Some(20));
        assert_eq!(observed.loss, Some(0.8));
        assert_eq!(observed.pulse_sequence, fresh.pulse_sequence);
    }

    #[test]
    fn resuming_does_not_replay_a_pre_pause_pulse_or_report_pre_pause_throughput() {
        let mut signal = ForgeSignal::default();
        signal.observe(&json!([job("a", 1, WALL, 1.)]), None, ms(0), WALL);
        signal.observe(
            &json!([job("a", 2, WALL + 1_000, 0.9)]),
            None,
            ms(1_000),
            WALL + 1_000,
        );
        let mut paused = job("a", 2, WALL + 1_100, 0.9);
        paused["progress"]["phase"] = json!("paused");
        signal.observe(&json!([paused]), None, ms(1_100), WALL + 1_100);
        let resumed = signal.observe(
            &json!([job("a", 2, WALL + 10_000, 0.9)]),
            None,
            ms(10_000),
            WALL + 10_000,
        );
        assert_eq!(resumed.state, ForgeState::Training);
        assert_eq!(resumed.energy, 0.);
        assert_eq!(resumed.pulse_sequence, 1);
        assert_eq!(resumed.steps_per_second, None);
        let advanced = signal.observe(
            &json!([job("a", 3, WALL + 11_000, 0.8)]),
            None,
            ms(11_000),
            WALL + 11_000,
        );
        assert_eq!(advanced.steps_per_second, Some(1.));
        assert_eq!(advanced.pulse_sequence, 2);
    }

    #[test]
    fn stale_history_never_replays_a_pulse_when_a_later_heartbeat_arrives() {
        let mut signal = ForgeSignal::default();
        signal.observe(&json!([job("a", 1, WALL, 1.)]), None, ms(0), WALL);
        let stale = signal.observe(
            &json!([job("a", 2, WALL + 1_000, 0.8)]),
            None,
            ms(20_000),
            WALL + 20_000,
        );
        assert_eq!(stale.state, ForgeState::Stalled);
        assert_eq!(stale.energy, 0.);
        assert_eq!(stale.pulse_sequence, 0);
        let heartbeat = signal.observe(
            &json!([job("a", 2, WALL + 20_100, 0.8)]),
            None,
            ms(20_100),
            WALL + 20_100,
        );
        assert_eq!(heartbeat.state, ForgeState::Training);
        assert_eq!(heartbeat.energy, 0.);
        assert_eq!(heartbeat.pulse_sequence, 0);
    }
}
