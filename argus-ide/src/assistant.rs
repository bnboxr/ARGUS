//! Native GGUF lifecycle. The worker is a Rust thread inside the editor process.
use crate::editor::{atomic, sha};
use crate::gpu;
use crate::hardware::{self, Resources, MIB};
use crate::measure::{self, Timer, Trace};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::{
    ffi::{c_char, c_void, CString},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
unsafe extern "C" {
    fn arg_cancel(v: i32);
    fn arg_model_load(
        p: *const c_char,
        master: *const c_char,
        snapshot: *const c_char,
        adapter: *const c_char,
        status: *mut i32,
        train: *mut i32,
    ) -> *mut c_void;
    fn arg_model_free(m: *mut c_void);
    fn arg_reset_kv(m: *mut c_void);
    fn arg_release_kv(m: *mut c_void);
    fn arg_progress(m: *const c_void, ready: *mut i32, total: *mut i32, restored: *mut i32) -> u64;
    fn arg_reused(m: *const c_void) -> i32;
    fn arg_context_len(m: *const c_void) -> i32;
    fn arg_kv_bits(m: *const c_void) -> i32;
    fn arg_generate(
        m: *mut c_void,
        sys: *const c_char,
        user: *const c_char,
        grammar: *const c_char,
        think: i32,
        threads: i32,
        limit: i32,
        room: u64,
        cb: unsafe extern "C" fn(*const c_char, i32, *mut c_void),
        s: *mut c_void,
        n: *mut i32,
    ) -> i32;
}
/// The handle, tokens in the master template, trained context and file size.
/// The handle is bound to the stop flag of one worker thread.
struct Weights(*mut c_void, i32, i32, u64, #[allow(dead_code)] Arc<AtomicBool>);
impl Weights {
    fn room(&self) -> u64 {
        hardware::available()
            .1
            .saturating_sub(hardware::RESERVE + self.3)
    }
}
impl Drop for Weights {
    fn drop(&mut self) {
        unsafe { arg_model_free(self.0) }
    }
}
struct Model {
    url: &'static str,
    file: &'static str,
    size: u64,
    hash: &'static str,
}
const MODELS:[Model;3]=[
 Model{url:"https://huggingface.co/unsloth/Qwen3-0.6B-GGUF/resolve/50968a4468ef4233ed78cd7c3de230dd1d61a56b/Qwen3-0.6B-Q4_K_M.gguf",file:"Qwen3-0.6B-Q4.gguf",size:396705472,hash:"ac2d97712095a558e31573f62f466a3f9d93990898b0ec79d7c974c1780d524a"},
 Model{url:"https://huggingface.co/mradermacher/Huihui-Qwen3-1.7B-abliterated-v2-GGUF/resolve/27ea49c85612d597fc20b5ce7d2bdeb039b71163/Huihui-Qwen3-1.7B-abliterated-v2.Q4_K_M.gguf",file:"Qwen3-1.7B-Q4.gguf",size:1107405408,hash:"7adf2422ea65686ad6a5c604d109d6886207e181b012392b400be44bcb0e5f8b"},
 Model{url:"https://huggingface.co/mradermacher/Huihui-Qwen3-4B-Instruct-2507-abliterated-GGUF/resolve/c9e90669eeb205d5af35c28a3e9983fc9293c2ec/Huihui-Qwen3-4B-Instruct-2507-abliterated.Q4_K_M.gguf",file:"Qwen3-4B-Q4.gguf",size:2497281312,hash:"b1324e2f1bd2e0610d591f54f93e38d90b187f69d1f215f4cace349eade678d7"},
];
/// Used when the first source does not answer. These are the same Qwen3 models
/// in the edition published by Docker, so their digests differ.
const MIRRORS: [Model; 2] = [
    Model{url:"https://registry-1.docker.io/v2/ai/qwen3/blobs/sha256:ebfd42b196c529c3b692c549585e62cc6e817b5a5aff8375b3724cdfbafa651a",file:"Qwen3-0.6B-Q4-docker.gguf",size:484220000,hash:"ebfd42b196c529c3b692c549585e62cc6e817b5a5aff8375b3724cdfbafa651a"},
    Model{url:"https://registry-1.docker.io/v2/ai/qwen3/blobs/sha256:3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",file:"Qwen3-4B-2507-Q4-docker.gguf",size:2497281120,hash:"3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597"},
];
/// A public, anonymous pass for reading. It names no account.
const SENSE: Model = Model{url:"https://registry-1.docker.io/v2/ai/qwen3-embedding/blobs/sha256:06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439",file:"cautare.gguf",size:SENSE_SIZE,hash:"06507c7b42688469c4e7298b0a1e16deff06caf291cf0a5b278c308249c3e439"};
pub const SENSE_SIZE: u64 = 639150592;
/// The model for search by meaning, downloaded once.
pub fn obtain_sense(folder: &Path, say: &dyn Fn(&str), stop: &AtomicBool) -> Result<PathBuf> {
    if let Some(near) = crate::install::supply(SENSE.file, SENSE.size) {
        verify(&near, Some(SENSE.hash), stop)?;
        return Ok(near);
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        let work = s.spawn(|| fetch(folder, &SENSE, &tx, stop));
        while !work.is_finished() {
            if let Ok(Reply::Status(t)) = rx.recv_timeout(Duration::from_millis(200)) {
                say(&t);
            }
        }
        work.join().map_err(|_| anyhow::anyhow!("Descărcare oprită"))?.map(|f| f.0)
    })
}
fn pass(client: &reqwest::blocking::Client, url: &str) -> Result<String> {
    let name = url.split("/v2/").nth(1).and_then(|s| s.split("/blobs/").next()).context("Sursă invalidă")?;
    let v: serde_json::Value = client
        .get(format!("https://auth.docker.io/token?service=registry.docker.io&scope=repository:{name}:pull"))
        .send()?
        .error_for_status()?
        .json()?;
    Ok(v["token"].as_str().context("Sursa de rezervă nu a răspuns")?.into())
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Registry {
    #[serde(default)]
    pub automatic: Option<bool>,
    #[serde(default)]
    pub candidate: Option<(PathBuf, String)>,
    pub active: Option<(PathBuf, String)>,
    pub previous: Option<(PathBuf, String)>,
}
/// What an experiment may change around the same model.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// Lines added to the instructions.
    pub lines: Vec<String>,
    pub think: bool,
}
#[derive(Clone)]
pub enum Request {
    Evaluate {
        cases: String,
        dest: PathBuf,
        compare: bool,
        limits: [u64; 2],
    },
    /// The same questions with the settings of now and with changed ones.
    Trial {
        cases: String,
        dest: PathBuf,
        now: Setup,
        changed: Setup,
        /// Another model for the second round.
        other: Option<PathBuf>,
    },
    Stage(PathBuf),
    Promote([u64; 2]),
    Auto,
    Recommend,
    Inspect,
    Unload,
    ResumeLocal,
    /// The prompt mode changed: the same model needs another prefix.
    Reload,
    Open(PathBuf),
    Revert,
    Generate {
        system: String,
        question: String,
        max: i32,
        grammar: String,
        /// Lets a reasoning model write its thoughts before the answer.
        think: bool,
    },
    /// Evaluates the shared master prompt ahead of the first question.
    Warm,
    Stop,
}
/// The models kept by ARGUS and the ones the owner opened from elsewhere.
pub fn local_models(home: &Path) -> Vec<PathBuf> {
    let mut out = fs::read_dir(home)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "gguf"))
        .collect::<Vec<_>>();
    out.sort();
    let known: Registry = fs::read(home.join("registry.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for (p, _) in [known.active, known.previous, known.candidate].into_iter().flatten() {
        if p.is_file() && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}
pub enum Reply {
    Report(String),
    Status(String),
    Ready(String, i32, i32, TeamEngine),
    Unloaded,
    Text(Vec<u8>),
    Done(Trace),
    Warmed(bool),
    Failure(String),
}
pub struct Assistant {
    pub rx: Receiver<Reply>,
    tx: Sender<Request>,
    stop: Arc<AtomicBool>,
    pub busy: bool,
    pub active: String,
    pub status: String,
    /// A read-only handle on the shared context, used to observe progress.
    pub gauge: Option<TeamEngine>,
    pub warming: bool,
    home: PathBuf,
    pulse: (u64, Instant),
    began: Instant,
    from: i32,
    cancelled: Option<Instant>,
    pub replaced: u8,
}
/// What the supervisor observed during one check.
#[derive(Debug, PartialEq, Eq)]
pub enum Health {
    Fine,
    Preparing { done: i32, total: i32, eta_s: Option<u64> },
    Stalled(u64),
    Replaced,
    Exhausted,
}
pub const STALL: Duration = Duration::from_secs(120);
pub const GRACE: Duration = Duration::from_secs(25);
pub const REPLACEMENTS: u8 = 2;
fn spawn(home: &Path) -> (Sender<Request>, Receiver<Reply>, Arc<AtomicBool>) {
    let (tx, requests) = mpsc::channel();
    let (events, rx) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let home = home.to_path_buf();
    thread::spawn(move || worker(home, requests, events, flag));
    (tx, rx, stop)
}
impl Assistant {
    pub fn new(home: PathBuf) -> Self {
        let (tx, rx, stop) = spawn(&home);
        Self {
            tx,
            rx,
            stop,
            busy: false,
            active: String::new(),
            status: "Model oprit".into(),
            gauge: None,
            warming: false,
            home,
            pulse: (0, Instant::now()),
            began: Instant::now(),
            from: 0,
            cancelled: None,
            replaced: 0,
        }
    }
    /// Observes a running generation. A native call that neither advances nor
    /// answers a stop request cannot be killed inside the process, so its
    /// thread is abandoned and a fresh worker takes over.
    pub fn supervise(&mut self) -> Health {
        if !self.busy {
            return Health::Fine;
        }
        let Some(gauge) = &self.gauge else {
            return Health::Fine;
        };
        let (pulse, done, total) = gauge.progress();
        self.judge(pulse, done, total, Instant::now())
    }
    fn judge(&mut self, pulse: u64, done: i32, total: i32, at: Instant) -> Health {
        if pulse != self.pulse.0 {
            self.pulse = (pulse, at);
        }
        let quiet = at.saturating_duration_since(self.pulse.1);
        if let Some(t) = self.cancelled {
            if at.saturating_duration_since(t) >= GRACE && quiet >= GRACE {
                if self.replaced >= REPLACEMENTS {
                    return Health::Exhausted;
                }
                self.replaced += 1;
                let (tx, rx, stop) = spawn(&self.home);
                self.stop.store(true, Ordering::Release);
                let _ = self.tx.send(Request::Stop);
                (self.tx, self.rx, self.stop) = (tx, rx, stop);
                self.gauge = None;
                self.busy = false;
                self.warming = false;
                self.cancelled = None;
                self.active.clear();
                return Health::Replaced;
            }
        } else if quiet >= STALL {
            return Health::Stalled(quiet.as_secs());
        }
        if done < total {
            let gained = (done - self.from).max(0) as u64;
            let spent = at.saturating_duration_since(self.began).as_secs();
            let eta_s =
                (gained >= 256 && spent > 1).then(|| (total - done) as u64 * spent / gained);
            return Health::Preparing { done, total, eta_s };
        }
        Health::Fine
    }
    pub fn begin(&mut self, req: Request) -> Result<()> {
        ensure!(!self.busy, "Motorul lucrează. Esc pentru oprire.");
        self.stop.store(false, Ordering::Release);
        unsafe { arg_cancel(0) };
        self.warming = matches!(req, Request::Warm);
        if matches!(req, Request::Reload) {
            self.gauge = None;
            self.active.clear();
        }
        self.cancelled = None;
        self.began = Instant::now();
        let (pulse, done, _) = self
            .gauge
            .as_ref()
            .map_or((0, 0, 0), TeamEngine::progress);
        self.pulse = (pulse, self.began);
        self.from = done;
        self.tx
            .send(req)
            .map_err(|_| anyhow::anyhow!("Motor indisponibil"))?;
        self.busy = true;
        self.status = "În pregătire…".into();
        Ok(())
    }
    pub fn cancel(&mut self) {
        self.stop.store(true, Ordering::Release);
        unsafe { arg_cancel(1) }
        self.cancelled.get_or_insert_with(Instant::now);
        self.status = "Oprire…".into()
    }
}
impl Drop for Assistant {
    fn drop(&mut self) {
        self.cancel();
        gpu::closed(&self.home);
        let _ = self.tx.send(Request::Stop);
    }
}
fn verify(file: &Path, expected: Option<&str>, stop: &AtomicBool) -> Result<String> {
    ensure!(
        file.is_file() && file.extension().is_some_and(|x| x == "gguf"),
        "Alege un GGUF local"
    );
    verify_bytes(file, expected, stop)
}
fn verify_bytes(file: &Path, expected: Option<&str>, stop: &AtomicBool) -> Result<String> {
    let mut f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(file)?;
    ensure!(f.metadata()?.is_file(), "Fișier GGUF invalid");
    let mut hasher = Sha256::new();
    let mut buf = vec![0; 1024 * 1024];
    let mut first = true;
    loop {
        ensure!(!stop.load(Ordering::Acquire), "Oprit");
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if first {
            ensure!(buf[..n].starts_with(b"GGUF"), "Antet GGUF invalid");
            first = false;
        }
        hasher.update(&buf[..n]);
    }
    let h = format!("{:x}", hasher.finalize());
    ensure!(
        !first && expected.is_none_or(|v| v == h),
        "Amprenta SHA-256 nu corespunde"
    );
    Ok(h)
}
fn minimum(i: usize) -> u64 {
    hardware::requirement(
        MODELS[i].size,
        if i == 2 { 36 } else { 28 },
        crate::master::planning(),
        if i == 0 { 4 } else { 8 },
    )
}
fn bandwidth_ok(r: &Resources, i: usize) -> bool {
    // The smallest model is the fallback, subject to all hard RAM/disk limits.
    i == 0
        || r.read_probe
            .is_none_or(|p| MODELS[i].size <= p.weight_budget_bytes)
}
fn select(r: &Resources, remaining: &[u64; 3], blocked: &[bool; 3]) -> Option<usize> {
    (0..3).rev().find(|&i| {
        // A separate card with room for the whole model does the hard work.
        let card = r.video.is_some_and(|v| v >= MODELS[i].size + 2048 * MIB);
        let capable = card || match i {
            2 => r.threads >= 6 && r.cpu_dot_million_pairs_s.is_none_or(|x| x >= 900),
            1 => r.threads >= 3 && r.cpu_dot_million_pairs_s.is_none_or(|x| x >= 350),
            _ => true,
        };
        !blocked[i]
            && capable
            && (card || bandwidth_ok(r, i))
            && r.ram_available >= minimum(i)
            && (remaining[i] == 0 || r.disk_available >= remaining[i] + 384 * MIB)
    })
}
fn inspect(
    home: &Path,
    r: &Resources,
    candidate: Option<&str>,
) -> (Option<usize>, serde_json::Value) {
    let mut blocked = [false; 3];
    let mut remaining = [0; 3];
    let mut entries = vec![];
    for (i, m) in MODELS.iter().enumerate() {
        let path = home.join(m.file);
        let part = path.with_extension("gguf.part");
        let installed = path
            .symlink_metadata()
            .ok()
            .is_some_and(|s| s.is_file() && s.len() == m.size)
            || crate::install::supply(m.file, m.size).is_some()
            || i != 1 && {
                let other = &MIRRORS[usize::from(i == 2)];
                crate::install::supply(other.file, other.size).is_some()
                    || home.join(other.file).metadata().is_ok_and(|f| f.len() == other.size)
            };
        let partial = part
            .symlink_metadata()
            .ok()
            .filter(|s| s.is_file() && s.nlink() == 1 && s.len() <= m.size)
            .map_or(0, |s| s.len());
        remaining[i] = if installed { 0 } else { m.size - partial };
        blocked[i] = candidate == Some(m.hash);
        entries.push(serde_json::json!({"file":m.file,"expected_size":m.size,"sha256":m.hash,"url":m.url,"read_budget_ok":bandwidth_ok(r,i),"ram_budget":minimum(i),"cached_size_match":installed,"remaining_bytes":remaining[i],"excluded_candidate":blocked[i]}));
    }
    let index = select(r, &remaining, &blocked);
    let chosen = index.map(|i| MODELS[i].file);
    let plan = serde_json::json!({"version":3,"resources":r,"selected":chosen,"models":entries,"editor_only":chosen.is_none(),"probe":"integer dot product and median of three memory reads","probed":r.cpu_dot_million_pairs_s.is_some(),"reserve_bytes":hardware::RESERVE,"planning_context":crate::master::planning()});
    (index, plan)
}
pub fn diagnostic(home: &Path, probe: bool, stop: &AtomicBool) -> Result<String> {
    let resources = hardware::detect(home, probe, stop)?;
    let reg = if home.join("registry.json").is_file() {
        serde_json::from_slice::<Registry>(&fs::read(home.join("registry.json"))?)?
    } else {
        Registry::default()
    };
    let (_, mut plan) = inspect(
        home,
        &resources,
        reg.candidate.as_ref().map(|(_, h)| h.as_str()),
    );
    plan["registered_sha256"] = serde_json::json!(reg.active.as_ref().map(|(_, h)| h));
    plan["registered_manual"] = serde_json::json!(reg.automatic == Some(false));
    Ok(serde_json::to_string_pretty(&plan)?)
}
fn preserve(path: &Path) -> Result<()> {
    let meta = path.symlink_metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1,
        "Fișier de model cu legături. Verifică directorul de modele."
    );
    fs::rename(
        path,
        path.with_extension(format!("invalid-{}", crate::editor::unique())),
    )?;
    Ok(())
}
fn install(part: &Path, file: &Path, m: &Model, stop: &AtomicBool) -> Result<String> {
    ensure!(part.metadata()?.len() == m.size, "Dimensiune incompletă");
    let checked = verify_bytes(part, Some(m.hash), stop);
    if checked.is_err() && !stop.load(Ordering::Acquire) {
        preserve(part)?
    }
    let hash = checked?;
    ensure!(!stop.load(Ordering::Acquire), "Instalare oprită");
    fs::hard_link(part, file).context("Instalare GGUF fără suprascriere")?;
    fs::remove_file(part)?;
    fs::File::open(file.parent().context("Director de model absent")?)?.sync_all()?;
    Ok(hash)
}
fn transfer(
    home: &Path,
    m: &Model,
    events: &Sender<Reply>,
    stop: &AtomicBool,
) -> Result<(PathBuf, String)> {
    let file = home.join(m.file);
    let partial = file.with_extension("gguf.part");
    if file.try_exists()? {
        if file.metadata()?.len() == m.size {
            match verify(&file, Some(m.hash), stop) {
                Ok(h) => return Ok((file, h)),
                Err(e) if stop.load(Ordering::Acquire) => return Err(e),
                _ => {}
            }
        }
        preserve(&file)?;
    }
    if partial.try_exists()? {
        let meta = partial.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.nlink() == 1,
            "Fișier parțial cu legături"
        );
        if meta.len() > m.size {
            preserve(&partial)?
        } else if meta.len() == m.size {
            match install(&partial, &file, m, stop) {
                Ok(hash) => return Ok((file, hash)),
                Err(e) if partial.try_exists()? || stop.load(Ordering::Acquire) => return Err(e),
                _ => {}
            }
        }
    }
    let mut start = partial.metadata().map_or(0, |s| s.len());
    ensure!(
        hardware::disk(home)? >= m.size.saturating_sub(start) + 384 * MIB,
        "Spațiu insuficient pentru descărcarea GGUF"
    );
    ensure!(!stop.load(Ordering::Acquire), "Oprit");
    let _ = events.send(Reply::Status(format!("Conectare · {}", m.file)));
    let client = reqwest::blocking::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(5400))
        .build()?;
    let mut req = client.get(m.url).header("Accept-Encoding", "identity");
    if m.url.starts_with("https://registry-1.docker.io/") {
        req = req.bearer_auth(pass(&client, m.url)?);
    }
    if start > 0 {
        req = req.header("Range", format!("bytes={start}-"))
    }
    let mut reply = req
        .send()
        .context("Descărcare indisponibilă")?
        .error_for_status()?;
    match reply.status().as_u16() {
        206 => {
            let expected = format!("bytes {start}-{}/{}", m.size - 1, m.size);
            ensure!(
                reply
                    .headers()
                    .get("Content-Range")
                    .and_then(|s| s.to_str().ok())
                    == Some(expected.as_str()),
                "Interval de reluare greșit"
            )
        }
        200 => {
            ensure!(
                hardware::disk(home)?.saturating_add(start) >= m.size + 384 * MIB,
                "Disc insuficient pentru reluarea integrală"
            );
            start = 0
        }
        _ => bail!("Răspuns de descărcare neacceptat"),
    }
    ensure!(
        reply.content_length().is_none_or(|n| n == m.size - start),
        "Dimensiunea declarată de server diferă"
    );
    let mut out = fs::OpenOptions::new()
        .create(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .write(true)
        .truncate(false)
        .open(&partial)?;
    ensure!(
        out.metadata()?.is_file() && out.metadata()?.nlink() == 1,
        "Țintă de descărcare invalidă"
    );
    if start == 0 {
        out.set_len(0)?
    } else {
        ensure!(out.metadata()?.len() == start, "Fișier parțial modificat");
        std::io::Seek::seek(&mut out, std::io::SeekFrom::Start(start))?;
    }
    let mut buf = vec![0; 262144];
    let mut last = Instant::now();
    loop {
        ensure!(
            !stop.load(Ordering::Acquire),
            "Descărcare întreruptă. Reluare disponibilă."
        );
        let n = reply.read(&mut buf)?;
        if n == 0 {
            break;
        }
        start += n as u64;
        ensure!(start <= m.size, "Dimensiune GGUF incorectă");
        out.write_all(&buf[..n])?;
        if last.elapsed().as_millis() > 250 {
            let _ = events.send(Reply::Status(format!(
                "{} · {}%",
                m.file,
                start * 100 / m.size
            )));
            last = Instant::now();
        }
    }
    out.sync_all()?;
    drop(out);
    ensure!(start == m.size, "Descărcare incompletă. Reia din Modele.");
    let _ = events.send(Reply::Status("Verificare SHA-256".into()));
    let hash = install(&partial, &file, m, stop)?;
    Ok((file, hash))
}
fn setup(
    home: &Path,
    events: &Sender<Reply>,
    stop: &AtomicBool,
    registry: &Registry,
) -> Result<(PathBuf, String)> {
    let _ = events.send(Reply::Status(
        "Măsurare CPU, memorie și spațiu liber".into(),
    ));
    let r = hardware::detect(home, true, stop)?;
    let (id, plan) = inspect(
        home,
        &r,
        registry.candidate.as_ref().map(|(_, h)| h.as_str()),
    );
    atomic(
        &home.join("hardware-model-plan.json"),
        &serde_json::to_vec_pretty(&plan)?,
    )?;
    let i=id.with_context(||format!("Mod editor · {} MiB RAM disponibili · {} MiB pe disc. Niciun model eligibil pentru resursele disponibile.",r.ram_available/MIB,r.disk_available/MIB))?;
    let _ = events.send(Reply::Status(format!(
        "{} · {} fire AI",
        MODELS[i].file, r.inference_threads
    )));
    obtain(home, i, events, stop)
}
/// From the first source, then from the second when the first is unreachable.
fn obtain(home: &Path, i: usize, events: &Sender<Reply>, stop: &AtomicBool) -> Result<(PathBuf, String)> {
    let m = &MODELS[i];
    // What the second source brought earlier is used without the network.
    let other = &MIRRORS[usize::from(i == 2)];
    for m in [Some(m), Some(other).filter(|_| i != 1)].into_iter().flatten() {
        if let Some(near) = crate::install::supply(m.file, m.size) {
            let hash = verify(&near, Some(m.hash), stop)?;
            return Ok((near, hash));
        }
    }
    if !home.join(m.file).exists() && home.join(other.file).metadata().is_ok_and(|f| f.len() == other.size) {
        return transfer(home, other, events, stop);
    }
    match fetch(home, m, events, stop) {
        Err(e) if !stop.load(Ordering::Acquire) && e.downcast_ref::<reqwest::Error>().is_some() => {
            let _ = events.send(Reply::Status(format!("Prima sursă nu răspunde · încerc {}", other.file)));
            fetch(home, other, events, stop).with_context(|| format!("Nicio sursă nu răspunde. Poți alege un fișier GGUF de pe disc · {e}"))
        }
        r => r,
    }
}
fn fetch(home: &Path, m: &Model, events: &Sender<Reply>, stop: &AtomicBool) -> Result<(PathBuf, String)> {
    for attempt in 0..3 {
        match transfer(home, m, events, stop) {
            Ok(found) => return Ok(found),
            Err(e) => {
                let transient = e.downcast_ref::<reqwest::Error>().is_some_and(|e| {
                    e.is_connect()
                        || e.is_timeout()
                        || e.is_body()
                        || e.status().is_some_and(|s| s.is_server_error())
                }) || e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                    matches!(
                        e.kind(),
                        std::io::ErrorKind::ConnectionReset
                            | std::io::ErrorKind::ConnectionAborted
                            | std::io::ErrorKind::UnexpectedEof
                            | std::io::ErrorKind::TimedOut
                    )
                });
                if !transient || attempt == 2 || stop.load(Ordering::Acquire) {
                    return Err(e);
                }
                let _ = events.send(Reply::Status(format!(
                    "Conexiune întreruptă · reluare {}/2",
                    attempt + 1
                )));
                for _ in 0..(10 << attempt) {
                    ensure!(!stop.load(Ordering::Acquire), "Oprit");
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    bail!("Descărcare oprită")
}

struct Stream<'a> {
    events: &'a Sender<Reply>,
    clock: Timer,
}
unsafe extern "C" fn ignore(_: *const c_char, _: i32, _: *mut c_void) {}
unsafe extern "C" fn push(p: *const c_char, n: i32, s: *mut c_void) {
    let st = &mut *s.cast::<Stream<'_>>();
    st.clock.piece();
    let _ = st.events.send(Reply::Text(
        std::slice::from_raw_parts(p.cast::<u8>(), n as usize).to_vec(),
    ));
}
fn worker(home: PathBuf, rx: Receiver<Request>, events: Sender<Reply>, stop: Arc<AtomicBool>) {
    let mut model: Option<Weights> = None;
    let mut loaded = String::new();
    let file = home.join("registry.json");
    let mut registry: Registry = fs::read(&file)
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    let status = events.clone();
    let say = move |s: &str| {
        let _ = status.send(Reply::Status(s.to_owned()));
    };
    while let Ok(req) = rx.recv() {
        if matches!(req, Request::Stop) {
            break;
        }
        let result = (|| -> Result<()> {
            if let Request::Unload = req {
                drop(model.take());
                gpu::closed(&home);
                loaded.clear();
                let _ = events.send(Reply::Unloaded);
                return Ok(());
            }
            if let Request::Inspect = req {
                let desc = diagnostic(&home, true, &stop)?;
                let _ = events.send(Reply::Report(desc));
                return Ok(());
            }
            if let Request::Trial { cases, dest, now, changed, other } = req {
                let weights = model.as_ref().context("Deschide un model local pentru referință")?;
                let threads = hardware::workers();
                let before = evaluate(weights, &loaded, &cases, &events, &stop, threads, &now)?;
                learned(&home, &loaded, &before)?;
                let after = match other {
                    None => evaluate(weights, &loaded, &cases, &events, &stop, threads, &changed)?,
                    Some(p) => {
                        let _ = events.send(Reply::Status("Verific al doilea model".into()));
                        let hash = verify(&p, None, &stop)?;
                        unsafe { arg_release_kv(weights.0) };
                        let second = load_candidate(&home, &p, &hash, &stop, &say)?;
                        let mut r = evaluate(&second, &hash, &cases, &events, &stop, threads, &changed)?;
                        r["file"] = serde_json::json!(p);
                        r
                    }
                };
                let out = serde_json::json!({"version":3,"fixture_sha256":sha(&cases),"build":env!("CARGO_PKG_VERSION"),"now":now,"changed":changed,
                    "hardware":measure::machine(),"baseline":before,"candidate":after,"auto_promotion":false});
                atomic(&dest, &serde_json::to_vec_pretty(&out)?)?;
                let _ = events.send(Reply::Report(format!("Experiment măsurat · {}", dest.display())));
                return Ok(());
            }
            if let Request::Evaluate {
                cases,
                dest,
                compare,
                limits,
            } = req
            {
                let weights = model
                    .as_ref()
                    .context("Deschide un model local pentru referință")?;
                let pair = if compare {
                    let (p, h) = registry
                        .candidate
                        .clone()
                        .context("Pregătește un candidat GGUF mai întâi")?;
                    ensure!(h != loaded, "Candidatul coincide cu modelul activ");
                    verify(&p, Some(&h), &stop)?;
                    Some((p, h))
                } else {
                    None
                };
                let threads = hardware::workers();
                let plan = serde_json::json!({"version":2,"baseline":loaded,"candidate":pair.as_ref().map(|(_,h)|h),
                  "fixture_sha256":sha(&cases),"master_sha256":crate::master::id(),"hardware":measure::machine(),
                  "max_new_tokens":512,"threads":threads,"cache":"reset before each model, reuse within ordered cases",
                  "p95_limits_ms":limits,"rules":["exact","contains","json"],"sampler":"greedy",
                  "quality":"no case lost and at least one correct answer","build":env!("CARGO_PKG_VERSION")});
                let plan_bytes = serde_json::to_vec_pretty(&plan)?;
                let plan_file = dest.with_extension("plan.json");
                atomic(&plan_file, &plan_bytes)?;
                if compare {
                    atomic(
                        &home.join("comparison.json"),
                        &serde_json::to_vec(
                            &serde_json::json!({"eligible":false,"state":"started","plan_sha256":sha(&plan_bytes)}),
                        )?,
                    )?
                }
                let baseline = evaluate(weights, &loaded, &cases, &events, &stop, threads, &Setup::default())?;
                let mut out = serde_json::json!({"baseline":baseline,"fixture_sha256":sha(&cases),"version":2,"auto_promotion":false,"plan":plan,"plan_sha256":sha(&plan_bytes)});
                let mut text = format!(
                    "Referință · {} din {} · {} ms\n{}",
                    baseline["passed"], baseline["count"], baseline["ms"], abilities(&baseline["skills"])
                );
                learned(&home, &loaded, &baseline)?;
                text.push_str(&format!(
                    "\nReferință p95 · primul token {} ms · durată {} ms",
                    baseline["distribution"]["ttft_ms"]["p95"],
                    baseline["distribution"]["ms"]["p95"]
                ));
                if let Some((p, h)) = pair {
                    verify(&p, Some(&h), &stop)?;
                    unsafe { arg_release_kv(weights.0) };
                    let candidate = load_candidate(&home, &p, &h, &stop, &say)?;
                    let report = evaluate(&candidate, &h, &cases, &events, &stop, threads, &Setup::default())?;
                    let mut losses = vec![];
                    let mut gains = vec![];
                    for (a, b) in baseline["rows"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .zip(report["rows"].as_array().unwrap())
                    {
                        if a["ok"] == true && b["ok"] == false {
                            losses.push(a["id"].clone())
                        }
                        if a["ok"] == false && b["ok"] == true {
                            gains.push(a["id"].clone())
                        }
                    }
                    text.push_str(&format!("\nCandidat · {} din {} · {} ms\nProgrese {} · regresii {} · fără activare automată",report["passed"],report["count"],report["ms"],gains.len(),losses.len()));
                    let within = measure::fits(&report, limits);
                    let qualified =
                        losses.is_empty() && report["passed"].as_u64().unwrap_or(0) > 0 && within;
                    out["within_budget"] = serde_json::json!(within);
                    out["eligible"] = serde_json::json!(qualified);
                    text.push_str(&format!(
                        "\nCandidat p95 · primul token {} ms · durată {} ms · {}",
                        report["distribution"]["ttft_ms"]["p95"],
                        report["distribution"]["ms"]["p95"],
                        if qualified {
                            "eligibil pentru decizie manuală"
                        } else {
                            "respins la calitate sau timp"
                        }
                    ));
                    out["candidate"] = report;
                    out["regressions"] = serde_json::json!(losses);
                    out["gains"] = serde_json::json!(gains);
                    out["recommendation"] = serde_json::json!(if !qualified {
                        "reject"
                    } else {
                        "manual review"
                    });
                }
                let report_bytes = serde_json::to_vec_pretty(&out)?;
                atomic(&dest, &report_bytes)?;
                if compare {
                    let verdict = serde_json::json!({"master_sha256":crate::master::id(),"baseline":loaded,"candidate":out["candidate"]["model_sha256"],"fixture":out["fixture_sha256"],"report":dest,"sha256":sha(&report_bytes),"eligible":out["eligible"],"limits":limits,"plan_file":plan_file,"plan_sha256":sha(&plan_bytes)});
                    atomic(
                        &home.join("comparison.json"),
                        &serde_json::to_vec_pretty(&verdict)?,
                    )?;
                }
                text.push_str(&format!("\n{}", dest.display()));
                let _ = events.send(Reply::Report(text));
                return Ok(());
            }
            if let Request::Generate {
                system,
                question,
                max,
                grammar,
                think,
            } = req
            {
                let Some(weights) = model.as_ref() else {
                    bail!("Activează un model local")
                };
                let grammar = CString::new(grammar)?;
                let sys = crate::master::local(&system)?;
                let q = CString::new(question)?;
                let mut stream = Stream {
                    events: &events,
                    clock: Timer::start(),
                };
                let mut tokens = 0;
                let _ = events.send(Reply::Status("Generare locală…".into()));
                let n = unsafe {
                    arg_generate(
                        weights.0,
                        sys.as_ptr(),
                        q.as_ptr(),
                        grammar.as_ptr(),
                        i32::from(think),
                        hardware::workers(),
                        max,
                        weights.room(),
                        push,
                        (&mut stream as *mut Stream).cast(),
                        &mut tokens,
                    )
                };
                gpu::fault(weights.0, n);
                ensure!(!stop.load(Ordering::Acquire), "Generare oprită");
                if n == -13 {
                    bail!("RAM insuficientă pentru contextul de {tokens} tokeni și răspuns. Închide aplicațiile care consumă memorie sau alege un model mai mic.")
                }
                if n == -4 {
                    bail!("Promptul master plus cererea au {tokens} tokeni. Redu selecția sau folosește un model cu o fereastră mai mare.")
                }
                ensure!(
                    n != -14,
                    "Modelul a repetat același fragment și a fost oprit. Reformulează cererea sau alege un model mai mare."
                );
                ensure!(n > 0, "Modelul nu a produs text · cod {n}");
                let mut trace = stream.clock.finish(
                    &loaded,
                    tokens,
                    n,
                    unsafe { arg_context_len(weights.0) },
                    unsafe { arg_reused(weights.0) },
                );
                trace.cache_bits = unsafe { arg_kv_bits(weights.0) };
                let _ = events.send(Reply::Done(trace));
                return Ok(());
            }
            if let Request::Warm = req {
                let weights = model.as_ref().context("Activează un model local")?;
                let sys = crate::master::local("")?;
                let q = CString::new("ARGUS")?;
                let mut tokens = 0;
                let n = unsafe {
                    arg_generate(
                        weights.0,
                        sys.as_ptr(),
                        q.as_ptr(),
                        std::ptr::null(),
                        0,
                        (hardware::workers() - 1).max(1),
                        1,
                        weights.room(),
                        ignore,
                        std::ptr::null_mut(),
                        &mut tokens,
                    )
                };
                let _ = events.send(Reply::Warmed(n > 0));
                return Ok(());
            }
            let _ = events.send(Reply::Status("Verificare GGUF și SHA-256".into()));
            let lock = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(home.join("models.lock"))?;
            lock.try_lock()
                .map_err(|_| anyhow::anyhow!("Altă fereastră actualizează modelele"))?;
            if file.is_file() {
                registry = serde_json::from_slice(&fs::read(&file)?)
                    .context("Registrul de modele nu se poate citi")?;
            }
            if matches!(req, Request::Reload) {
                model = None;
                loaded.clear();
            }
            let resume = matches!(req, Request::ResumeLocal | Request::Reload);
            if resume {
                ensure!(
                    registry.active.is_some(),
                    "Nu există un GGUF înregistrat. Alege un fișier local."
                );
            }
            let automatic = matches!(req, Request::Auto | Request::Recommend);
            let stock = registry.active.as_ref().is_none_or(|(p, h)| {
                MODELS
                    .iter()
                    .any(|m| p == &home.join(m.file) && h == m.hash)
            });
            let select_auto = matches!(req, Request::Recommend)
                || automatic && registry.automatic.unwrap_or(stock);
            if automatic && !select_auto {
                let _ = events.send(Reply::Status("Resurse pentru modelul înregistrat".into()));
                let r = hardware::detect(&home, true, &stop)?;
                let (_, mut plan) = inspect(
                    &home,
                    &r,
                    registry.candidate.as_ref().map(|(_, h)| h.as_str()),
                );
                plan["mode"] = serde_json::json!("registered");
                plan["registered_sha256"] =
                    serde_json::json!(registry.active.as_ref().map(|(_, h)| h));
                atomic(
                    &home.join("hardware-model-plan.json"),
                    &serde_json::to_vec_pretty(&plan)?,
                )?;
            }
            let register_auto = if resume {
                registry.automatic.unwrap_or(stock)
            } else {
                select_auto
            };
            let mut prepared = None;
            let (path, hash) = match req {
                Request::Auto | Request::Recommend if select_auto => {
                    setup(&home, &events, &stop, &registry)?
                }
                Request::Stage(p) => {
                    let p = p.canonicalize()?;
                    let h = verify(&p, None, &stop)?;
                    ensure!(h != loaded, "Model deja activ");
                    let _checked = load_candidate(&home, &p, &h, &stop, &say)?;
                    let mut next = registry.clone();
                    next.candidate = Some((p, h.clone()));
                    atomic(&file, &serde_json::to_vec_pretty(&next)?)?;
                    registry = next;
                    let _ = events.send(Reply::Report(format!(
                        "Candidat GGUF încărcat pentru verificare și eliberat · {h}"
                    )));
                    return Ok(());
                }
                Request::Promote(limits) => {
                    let (p, h) = registry
                        .candidate
                        .clone()
                        .context("Nu există candidat GGUF")?;
                    let check: serde_json::Value = serde_json::from_slice(
                        &fs::read(home.join("comparison.json"))
                            .context("Compară activul și candidatul înainte de promovare")?,
                    )?;
                    ensure!(
                        registry
                            .active
                            .as_ref()
                            .is_some_and(|(_, id)| id == &loaded)
                            && check["master_sha256"] == crate::master::id()
                            && check["baseline"] == loaded
                            && check["candidate"] == h
                            && check["eligible"] == true
                            && check["limits"] == serde_json::json!(limits),
                        "Comparație absentă, neactuală sau cu regresii"
                    );
                    let plan = PathBuf::from(
                        check["plan_file"]
                            .as_str()
                            .context("Repetă comparația pentru ediția curentă")?,
                    );
                    ensure!(
                        check["plan_sha256"] == sha(fs::read(plan)?),
                        "Planul evaluării s-a schimbat"
                    );
                    let report = PathBuf::from(check["report"].as_str().context("Raport lipsă")?);
                    ensure!(
                        check["sha256"] == sha(fs::read(report)?),
                        "Raportul s-a schimbat"
                    );
                    verify(&p, Some(&h), &stop)?;
                    (p, h)
                }
                Request::Open(p) => {
                    let p = p.canonicalize()?;
                    let h = verify(&p, None, &stop)?;
                    ensure!(
                        !registry.candidate.as_ref().is_some_and(|(_, v)| v == &h),
                        "Folosește promovarea pentru candidatul în evaluare"
                    );
                    (p, h)
                }
                Request::Revert => {
                    let (p, h) = registry
                        .previous
                        .clone()
                        .context("Nu există model anterior")?;
                    verify(&p, Some(&h), &stop)?;
                    (p, h)
                }
                _ => match registry.active.clone() {
                    Some((p, h)) => {
                        if h == loaded {
                            verify(&p, Some(&h), &stop)?;
                            (p, h)
                        } else {
                            let check =
                                verify(&p, Some(&h), &stop).and_then(|_| load_candidate(&home, &p, &h, &stop, &say));
                            match check {
                                Ok(weights) => {
                                    prepared = Some(weights);
                                    (p, h)
                                }
                                Err(e)
                                    if automatic
                                        && !stop.load(Ordering::Acquire)
                                        && registry.previous.is_some() =>
                                {
                                    let (old, hash) = registry.previous.clone().unwrap();
                                    let _ = events.send(Reply::Status(format!(
                                        "Revenire la modelul anterior · {e}"
                                    )));
                                    verify(&old, Some(&hash), &stop)?;
                                    prepared = Some(load_candidate(&home, &old, &hash, &stop, &say)?);
                                    (old, hash)
                                }
                                Err(e) => return Err(e),
                            }
                        }
                    }
                    _ => setup(&home, &events, &stop, &registry)?,
                },
            };
            let name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            if hash != loaded {
                let _ = events.send(Reply::Status("Încărcare · ".to_owned() + &name));
                let weights = match prepared {
                    Some(model) => model,
                    None => load_candidate(&home, &path, &hash, &stop, &say)?,
                };
                ensure!(!stop.load(Ordering::Acquire), "Încărcare anulată");
                let mut next = registry.clone();
                next.automatic = Some(register_auto);
                if next.active.as_ref().map(|x| &x.1) != Some(&hash) {
                    if next.candidate.as_ref().is_some_and(|(_, h)| *h == hash) {
                        next.candidate = None
                    }
                    next.previous = next.active;
                }
                next.active = Some((path.clone(), hash.clone()));
                atomic(&file, &serde_json::to_vec_pretty(&next)?)?;
                registry = next;
                model = Some(weights);
                loaded = hash;
            } else if registry.automatic != Some(register_auto)
                || registry.active.as_ref() != Some(&(path.clone(), hash.clone()))
            {
                registry.automatic = Some(register_auto);
                registry.active = Some((path, hash));
                atomic(&file, &serde_json::to_vec_pretty(&registry)?)?;
            }
            let w = model.as_ref().context("Încărcare incompletă")?;
            let _ = events.send(Reply::Ready(
                format!("{name} · {}", &loaded[..12]),
                w.1,
                w.2,
                TeamEngine::fork(w.0, w.3)?,
            ));
            Ok(())
        })();
        if let Err(e) = result {
            let _ = events.send(Reply::Failure(format!("{e:#}")));
        }
    }
}
/// The snapshot belongs to one model file and one version of the prompt.
fn snapshot(home: &Path, hash: &str) -> Result<PathBuf> {
    let dir = home.join("prefix");
    fs::create_dir_all(&dir)?;
    ensure!(!dir.is_symlink(), "Director de cache invalid");
    let prompt = sha(crate::master::prefix()?.as_bytes());
    let id = format!("{}-{}", &hash[..16], &prompt[..16]);
    // One generation per prompt mode is kept. Texts of older editions never
    // match again, and other models may be reactivated.
    let mut old = fs::read_dir(&dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            (name.starts_with(&hash[..16]) && !name.starts_with(&id)).then(|| {
                let time = e.metadata().and_then(|m| m.modified()).ok();
                (time, name.chars().take(id.len()).collect::<String>(), e.path())
            })
        })
        .collect::<Vec<_>>();
    old.sort();
    if let Some(keep) = old.last().map(|o| o.1.clone()) {
        for (_, name, path) in old {
            if name != keep {
                let _ = fs::remove_file(path);
            }
        }
    }
    Ok(dir.join(id))
}
fn load_candidate(
    home: &Path,
    path: &Path,
    hash: &str,
    stop: &Arc<AtomicBool>,
    say: &dyn Fn(&str),
) -> Result<Weights> {
    let size = path.metadata()?.len();
    let ram = hardware::available().1;
    let part = gpu::prepare(home, path, hash, say, stop)?;
    // What goes to the memory of the card needs no room here.
    let size = (size as f64 * part) as u64;
    ensure!(ram>=size.saturating_add(hardware::RESERVE),"RAM liberă insuficientă pentru încărcarea modelului și rezerva editorului. Editorul rămâne disponibil.");
    let p = CString::new(path.as_os_str().as_encoded_bytes())?;
    let prefix = crate::master::prefix()?;
    let adapter = crate::lora::active(home, hash)?;
    let id = adapter.as_ref().map_or(hash.to_owned(), |a| sha(&format!("{hash}{}", a.1)));
    let adapter = CString::new(adapter.map(|a| a.0.as_os_str().as_encoded_bytes().to_vec()).unwrap_or_default())?;
    let snapshot = CString::new(snapshot(home, &id)?.as_os_str().as_encoded_bytes())?;
    let (mut preview, mut train) = (0, 0);
    let mut open = || unsafe { arg_model_load(p.as_ptr(), prefix.as_ptr(), snapshot.as_ptr(), adapter.as_ptr(), &mut preview, &mut train) };
    let mut m = open();
    if m.is_null() && part < 1. && !stop.load(Ordering::Acquire) {
        // The memory of the card may be taken by another program.
        gpu::processor_only();
        ensure!(ram >= path.metadata()?.len().saturating_add(hardware::RESERVE), "Placa video nu are loc acum, iar memoria nu ajunge pentru procesor");
        say("Placa video nu are loc acum. Folosesc procesorul");
        m = open();
    }
    if m.is_null() {
        if preview > 0 && preview + 32 > train {
            bail!("Promptul ARGUS cere cel puțin {} tokeni, modelul are {train}. Alege un GGUF cu o fereastră mai mare.",preview+32)
        }
        if preview == -14 {
            bail!("Adaptorul antrenat nu se potrivește cu acest model. Dezactivează-l din Forge")
        }
        if matches!(preview, -12 | -3) {
            bail!("Șablonul GGUF nu poate păstra integral rolul system. Activare oprită.")
        }
    }
    ensure!(!m.is_null(), "Model incompatibil sau operație anulată");
    // The chat uses the same per-worker flag as the agents, so a replaced
    // worker stays stopped when the next one clears the global load flag.
    unsafe { arg_bind(m, aborted, Arc::as_ptr(stop).cast_mut().cast()) };
    Ok(Weights(m, preview, train, size, stop.clone()))
}
struct Sample {
    data: Vec<u8>,
    clock: Timer,
}
unsafe extern "C" fn collect_piece(p: *const c_char, n: i32, s: *mut c_void) {
    let v = &mut *s.cast::<Sample>();
    v.clock.piece();
    v.data
        .extend_from_slice(std::slice::from_raw_parts(p.cast::<u8>(), n as usize))
}
#[derive(Deserialize)]
struct Case {
    id: String,
    skill: String,
    prompt: String,
    expected: String,
    score: String,
}
fn abilities(v: &serde_json::Value) -> String {
    v.as_object()
        .into_iter()
        .flatten()
        .map(|(k, n)| format!("{k} · {} din {}", n[0], n[1]))
        .collect::<Vec<_>>()
        .join("\n")
}
/// What each model proved on this computer. Nothing is claimed without a run.
fn learned(home: &Path, hash: &str, result: &serde_json::Value) -> Result<()> {
    let file = home.join("capabilitati.json");
    let mut all: serde_json::Value = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(serde_json::json!({}));
    let known: Registry = fs::read(home.join("registry.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let path = known.active.filter(|m| m.1 == hash).map(|m| m.0);
    all[hash] = serde_json::json!({"file": path, "skills": result["skills"], "passed": result["passed"], "count": result["count"], "time": crate::editor::now()});
    atomic(&file, &serde_json::to_vec_pretty(&all)?)
}
pub fn capabilities(home: &Path) -> String {
    let all: serde_json::Value = fs::read(home.join("capabilitati.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let name = |hash: &str| -> String {
        let r: Registry = fs::read(home.join("registry.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        [r.active, r.previous, r.candidate]
            .into_iter()
            .flatten()
            .find(|m| m.1 == hash)
            .and_then(|m| Some(m.0.file_name()?.to_string_lossy().into_owned()))
            .unwrap_or_else(|| format!("model {}", &hash[..12.min(hash.len())]))
    };
    let text = all
        .as_object()
        .into_iter()
        .flatten()
        .map(|(h, v)| format!("{} · {} din {} întrebări\n{}", name(h), v["passed"], v["count"], abilities(&v["skills"])))
        .collect::<Vec<_>>()
        .join("\n\n");
    if text.is_empty() {
        "Niciun model nu a fost evaluat încă. Alege „Evaluează modelul” și scrie „inclus”".into()
    } else {
        text
    }
}
fn evaluate(
    weights: &Weights,
    hash: &str,
    text: &str,
    events: &Sender<Reply>,
    cancel: &AtomicBool,
    threads: i32,
    setup: &Setup,
) -> Result<serde_json::Value> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut seen = BTreeSet::new();
    let mut prompts = BTreeSet::new();
    let cases = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(serde_json::from_str::<Case>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        (1..=128).contains(&cases.len()),
        "Alege între 1 și 128 de cazuri"
    );
    for item in &cases {
        ensure!(
            !item.id.trim().is_empty()
                && !item.skill.trim().is_empty()
                && !item.expected.trim().is_empty()
                && !item.prompt.trim().is_empty()
                && item.prompt.len() <= 16_384
                && seen.insert(&item.id)
                && prompts.insert(&item.prompt),
            "Caz gol, prea lung sau duplicat"
        );
        ensure!(
            matches!(item.score.as_str(), "exact" | "contains" | "json"),
            "Scorul trebuie să fie exact, contains sau json"
        );
        if item.score == "json" {
            let _: serde_json::Value = serde_json::from_str(&item.expected)?;
        }
    }
    unsafe { arg_reset_kv(weights.0) };
    let mut measurements = vec![];
    let mut rows = vec![];
    let mut passed = 0;
    let mut skills = BTreeMap::<String, [usize; 2]>::new();
    let sys = crate::master::local(&crate::research::instructed(
        "Follow the task. Produce only the requested answer. Never actually run any tools.",
        &setup.lines,
    ))?;
    let start = Instant::now();
    for (i, item) in cases.iter().enumerate() {
        ensure!(!cancel.load(Ordering::Acquire), "Evaluare oprită");
        let _ = events.send(Reply::Status(format!("Evaluare {}/{}", i + 1, cases.len())));
        let question = CString::new(item.prompt.as_str())?;
        let mut tokens = 0;
        let mut v = Sample {
            data: vec![],
            clock: Timer::start(),
        };
        let n = unsafe {
            arg_generate(
                weights.0,
                sys.as_ptr(),
                question.as_ptr(),
                std::ptr::null(),
                i32::from(setup.think),
                threads,
                if setup.think { 2048 } else { 512 },
                weights.room(),
                collect_piece,
                (&mut v as *mut Sample).cast(),
                &mut tokens,
            )
        };
        ensure!(
            // An empty answer is a wrong answer, not a broken evaluation.
            n >= 0 && !cancel.load(Ordering::Acquire),
            "Evaluare incompletă la {} · cod {}",
            item.id,
            n
        );
        let mut sample = v.clock.finish(
            hash,
            tokens,
            n,
            unsafe { arg_context_len(weights.0) },
            unsafe { arg_reused(weights.0) },
        );
        sample.cache_bits = unsafe { arg_kv_bits(weights.0) };
        sample.request = sha(&item.id);
        let raw = String::from_utf8_lossy(&v.data);
        let answer = spoken(&raw).trim();
        let ok = match item.score.as_str() {
            "exact" => answer.trim() == item.expected.trim(),
            "json" => {
                serde_json::from_str::<serde_json::Value>(answer).ok()
                    == serde_json::from_str(&item.expected).ok()
            }
            _ => answer.contains(&item.expected),
        };
        let bucket = skills.entry(item.skill.clone()).or_default();
        bucket[1] += 1;
        bucket[0] += usize::from(ok);
        passed += usize::from(ok);
        rows.push(serde_json::json!({"id":item.id,"ok":ok,"answer":answer.chars().take(300).collect::<String>(),"skill":item.skill,"rule":item.score,"input_tokens":tokens,"output_tokens":n,"ttft_ms":sample.ttft_ms,"ms":sample.total_ms,"trace":sample,"answer_sha256":sha(&v.data)}));
        measurements.push(sample);
    }
    Ok(
        serde_json::json!({"master_sha256":crate::master::id(),"model_sha256":hash,"count":cases.len(),"passed":passed,"ms":start.elapsed().as_millis(),"skills":skills,"rows":rows,"distribution":measure::distribution(&measurements),"trained_context":weights.2,"master_template_tokens":weights.1}),
    )
}

#[cfg(test)]
mod admission {
    use super::*;
    /// Run where the first source is blocked and the second is reachable.
    #[test]
    #[ignore = "descarcă 484 MB"]
    fn second_source_brings_a_verified_model() -> Result<()> {
        let home = std::env::temp_dir().join(format!("argus-sursa-{}", crate::editor::unique()));
        fs::create_dir_all(&home)?;
        let (tx, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let (file, hash) = obtain(&home, 0, &tx, &stop)?;
        assert_eq!(hash, MIRRORS[0].hash);
        assert_eq!(fs::read(&file)?[..4], *b"GGUF");
        assert!(rx.try_iter().any(|r| matches!(r, Reply::Status(s) if s.starts_with("Prima sursă"))));
        assert_eq!(obtain(&home, 0, &tx, &stop)?.0, file);
        Ok(fs::remove_dir_all(home)?)
    }
    fn machine(mb: u64, n: usize) -> Resources {
        Resources {
            ram_available: mb * MIB,
            host_available: mb * MIB,
            disk_available: 6 * 1024 * MIB,
            threads: n,
            inference_threads: 1,
            cgroup_remaining: None,
            video: None,
            cpu_dot_million_pairs_s: Some(1500),
            read_probe: None,
        }
    }
    #[test]
    fn resource_boundaries() {
        let all = MODELS.each_ref().map(|m| m.size);
        let free = [false; 3];
        // The boundaries follow the planned context, not a fixed amount.
        let need = [0, 1, 2].map(|i| minimum(i) / MIB + 1);
        println!("{need:?} MiB");
        assert_eq!(select(&machine(need[0] - 2, 8), &all, &free), None);
        assert_eq!(select(&machine(need[0], 2), &all, &free), Some(0));
        assert_eq!(select(&machine(need[1] - 2, 4), &all, &free), Some(0));
        assert_eq!(select(&machine(need[1], 4), &all, &free), Some(1));
        assert_eq!(select(&machine(need[2] - 2, 8), &all, &free), Some(1));
        assert_eq!(select(&machine(8192, 8), &all, &free), Some(2));
        assert_eq!(
            select(&machine(8192, 8), &all, &[false, false, true]),
            Some(1)
        );
        let mut low = machine(8192, 8);
        low.disk_available = 64 * MIB;
        assert_eq!(select(&low, &all, &free), None);
        assert_eq!(select(&low, &[0, all[1], all[2]], &free), Some(0));
        let mut slow_read = machine(8192, 8);
        let mut probe = crate::model_benchmark::Benchmark {
            workers: 1,
            sample_bytes: 32 * MIB,
            samples_mib_s: [100, 100, 100],
            median_mib_s: 100,
            weight_budget_bytes: 50 * MIB,
        };
        slow_read.read_probe = Some(probe);
        assert_eq!(select(&slow_read, &all, &free), Some(0));
        probe.weight_budget_bytes = all[1];
        slow_read.read_probe = Some(probe);
        assert_eq!(select(&slow_read, &all, &free), Some(1));
        low.cpu_dot_million_pairs_s = Some(240);
        low.disk_available = 9000 * MIB;
        assert_eq!(select(&low, &all, &free), Some(0));
    }
    #[test]
    fn hashes_and_cancellation() -> Result<()> {
        let path = std::env::temp_dir().join(format!("argus-{}.gguf", crate::editor::unique()));
        let bytes = b"GGUF local fixture, no weights";
        let mut f = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&path)?;
        f.write_all(bytes)?;
        drop(f);
        let stop = AtomicBool::new(false);
        let expected = sha(bytes);
        let valid = verify(&path, Some(&expected), &stop);
        let bad = verify(&path, Some("incorrect"), &stop);
        stop.store(true, Ordering::Release);
        let cancelled = verify(&path, None, &stop);
        fs::remove_file(&path)?;
        assert_eq!(valid?, expected);
        assert!(bad.is_err() && cancelled.is_err());
        Ok(())
    }
}

// Thread-confined llama_context. The non-Sync wrapper is transferred by ownership.
// The abort callback only reads a stable Arc allocation until the C++ handle is freed.
#[cfg(test)]
pub(crate) type Script = Arc<dyn Fn(&str, &AtomicBool) -> Result<String> + Send + Sync>;
pub struct TeamEngine {
    pub screen: crate::team::live::Monitor,
    #[cfg(test)]
    script: Option<Script>,
    handle: *mut c_void,
    size: u64,
    pub cancel: Arc<AtomicBool>,
    pub tokens: Arc<std::sync::atomic::AtomicUsize>,
}
unsafe impl Send for TeamEngine {}
impl Drop for TeamEngine {
    fn drop(&mut self) {
        unsafe { arg_model_free(self.handle) }
    }
}
unsafe extern "C" {
    fn arg_bind(
        raw: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void) -> bool,
        token: *mut c_void,
    );
    fn arg_team_fork(
        raw: *mut c_void,
        cb: unsafe extern "C" fn(*mut c_void) -> bool,
        token: *mut c_void,
    ) -> *mut c_void;
}
unsafe extern "C" fn aborted(p: *mut c_void) -> bool {
    (&*p.cast::<AtomicBool>()).load(Ordering::Acquire)
}
struct Collector<'a> {
    screen: &'a crate::team::live::Monitor,
    last: Option<Instant>,
    bytes: Vec<u8>,
    n: &'a std::sync::atomic::AtomicUsize,
}
unsafe extern "C" fn team_piece(p: *const c_char, n: i32, raw: *mut c_void) {
    let out = &mut *raw.cast::<Collector>();
    if n > 0 && out.bytes.len() < 131072 {
        let n = (n as usize).min(131072 - out.bytes.len());
        out.bytes
            .extend_from_slice(std::slice::from_raw_parts(p.cast::<u8>(), n));
        out.screen.push(&out.bytes, &mut out.last);
    }
    out.n.fetch_add(1, Ordering::Relaxed);
}
impl TeamEngine {
    #[cfg(test)]
    pub(crate) fn scripted(script: Script) -> Self {
        Self {
            script: Some(script),
            handle: std::ptr::null_mut(),
            size: 0,
            cancel: Default::default(),
            tokens: Default::default(),
            screen: Default::default(),
        }
    }
    fn fork(source: *mut c_void, size: u64) -> Result<Self> {
        let cancel = Arc::new(AtomicBool::new(false));
        let handle =
            unsafe { arg_team_fork(source, aborted, Arc::as_ptr(&cancel).cast_mut().cast()) };
        ensure!(!handle.is_null(), "Nu pot crea contextul separat");
        Ok(Self {
            #[cfg(test)]
            script: None,
            handle,
            size,
            cancel,
            tokens: Default::default(),
            screen: Default::default(),
        })
    }
    /// Another model for the critic, stopped and watched like this worker.
    pub(crate) fn other(&self, home: &Path, path: &Path) -> Result<Self> {
        let hash = verify(path, None, &self.cancel)?;
        let weights = load_candidate(home, path, &hash, &self.cancel, &|_| ())?;
        let handle = unsafe { arg_team_fork(weights.0, aborted, Arc::as_ptr(&self.cancel).cast_mut().cast()) };
        ensure!(!handle.is_null(), "Nu pot crea contextul criticului");
        // The fork shares the loaded model, so it outlives these weights.
        Ok(Self {
            #[cfg(test)]
            script: None,
            handle,
            size: weights.3,
            cancel: self.cancel.clone(),
            tokens: self.tokens.clone(),
            screen: self.screen.clone(),
        })
    }
    pub fn size(&self) -> u64 {
        self.size
    }
    pub fn branch(&self) -> Result<Self> {
        #[cfg(test)]
        if let Some(script) = &self.script {
            return Ok(Self::scripted(script.clone()));
        }
        Self::fork(self.handle, self.size)
    }
    /// Pulse of the decoding thread, evaluated and total master tokens.
    pub fn progress(&self) -> (u64, i32, i32) {
        #[cfg(test)]
        if self.script.is_some() {
            return (0, 0, 0);
        }
        let (mut ready, mut total, mut restored) = (0, 0, 0);
        let pulse = unsafe { arg_progress(self.handle, &mut ready, &mut total, &mut restored) };
        (pulse, ready, total)
    }
    pub fn generate(
        &mut self,
        sys: &str,
        request: &str,
        grammar: &str,
        workers: i32,
        budget: u64,
    ) -> Result<String> {
        #[cfg(test)]
        if let Some(script) = &self.script {
            return script(request, &self.cancel);
        }
        let sys = crate::master::local(sys)?;
        let prompt = CString::new(request)?;
        let grammar = CString::new(grammar)?;
        let mut count = 0;
        let mut out = Collector {
            bytes: vec![],
            n: &self.tokens,
            screen: &self.screen,
            last: None,
        };
        let room = hardware::available()
            .1
            .saturating_sub(hardware::RESERVE + self.size)
            .min(budget);
        let n = unsafe {
            arg_generate(
                self.handle,
                sys.as_ptr(),
                prompt.as_ptr(),
                grammar.as_ptr(),
                        0,
                workers,
                2304,
                room,
                team_piece,
                (&mut out as *mut Collector).cast(),
                &mut count,
            )
        };
        gpu::fault(self.handle, n);
        ensure!(!self.cancel.load(Ordering::Acquire), "Oprit");
        match n {
            -13 => {
                bail!("RAM insuficientă pentru contextul agentului. Eliberează memoria și reia.")
            }
            -4 => bail!("Context insuficient pentru cei {count} tokeni și răspuns"),
            1..=2303 => Ok(String::from_utf8(out.bytes)?),
            2304 => bail!("Răspuns trunchiat. Folosește o editare mai mică."),
            -14 => bail!("Modelul a repetat același fragment. Reformulează sarcina."),
            _ => bail!("Eroare de inferență {n}"),
        }
    }
}

/// The answer without the reasoning of a thinking model. A block that never
/// closed is returned as text, so nothing the model wrote disappears.
pub fn spoken(raw: &str) -> &str {
    let text = raw.rsplit_once("</think>").map_or(raw, |p| p.1);
    text.trim_start().trim_start_matches("<think>").trim_start()
}

#[cfg(test)]
mod supervision {
    use super::*;
    use crate::unique;
    #[test]
    fn a_silent_model_is_stopped_then_replaced_at_most_twice() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-judge-{}", unique()));
        fs::create_dir_all(&dir)?;
        let mut ai = Assistant::new(dir.clone());
        let t = Instant::now();
        let after = |s: u64| t + Duration::from_secs(s);
        ai.busy = true;
        ai.began = t;
        ai.pulse = (1, t);
        assert_eq!(ai.judge(1, 5, 5, after(119)), Health::Fine);
        // Slow progress is not a stall.
        assert_eq!(ai.judge(2, 5, 5, after(130)), Health::Fine);
        assert_eq!(ai.judge(2, 5, 5, after(250)), Health::Stalled(120));
        let eta = ai.judge(3, 1024, 2048, after(260));
        assert_eq!(eta, Health::Preparing { done: 1024, total: 2048, eta_s: Some(260) });
        for n in 1..=2 {
            ai.busy = true;
            ai.active = "model".into();
            ai.pulse = (9, t);
            ai.cancelled = Some(t);
            assert_eq!(ai.judge(9, 5, 5, after(24)), Health::Fine);
            assert_eq!(ai.judge(9, 5, 5, after(25)), Health::Replaced);
            assert!(!ai.busy && ai.active.is_empty() && ai.replaced == n);
            // The new worker answers although the old one never returned.
            ai.begin(Request::Unload)?;
            assert!(ai.rx.recv_timeout(Duration::from_secs(5)).is_ok());
        }
        ai.busy = true;
        ai.pulse = (9, t);
        ai.cancelled = Some(t);
        assert_eq!(ai.judge(9, 5, 5, after(60)), Health::Exhausted);
        drop(ai);
        let _ = fs::remove_dir_all(dir);
        Ok(())
    }
}
