//! Speech lives on two cancellable workers. The UI owns session changes.
//! Microphone samples stay in memory and never enter the download client.
use crate::{
    avatar::{self, Cue},
    diction::{breath, spoken},
    ear,
    sound::{Device, Meter},
    App,
};
use anyhow::{bail, ensure, Context, Result};
use argus_particles::Voice;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    ffi::{c_char, c_void, CString},
    fs::{self, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicU8, AtomicUsize, Ordering::SeqCst},
        mpsc::{self, Receiver, Sender, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
type TextFn = unsafe extern "C" fn(*const c_char, usize, *mut c_void);
type WaveFn = unsafe extern "C" fn(*const i16, usize, i32, *mut c_void);
extern "C" {
    fn arg_stt(
        file: *const c_char,
        signal: *const f32,
        n: i32,
        threads: i32,
        preliminary: bool,
        stop: unsafe extern "C" fn(*mut c_void) -> bool,
        state: *mut c_void,
        result: TextFn,
    ) -> i32;
    fn arg_ipa(text: *const c_char, receiver: TextFn, ctx: *mut c_void) -> i32;
    fn arg_spoken(text: *const c_char, send: WaveFn, ctx: *mut c_void) -> i32;
    fn arg_mihai(
        file: *const c_char,
        ids: *const i64,
        n: i64,
        rate: i32,
        speed: f32,
        send: WaveFn,
        ctx: *mut c_void,
    ) -> i32;
    fn arg_natural(
        folder: *const c_char,
        ids: *const i64,
        n: i64,
        style: *const f32,
        steps: i32,
        speed: f32,
        seed: u32,
        threads: i32,
        stop: unsafe extern "C" fn(*mut c_void) -> bool,
        send: WaveFn,
        ctx: *mut c_void,
    ) -> i32;
    fn arg_has_ort(pinned: *const c_char) -> bool;
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Idle,
    Setup,
    Hearing,
    Decoding,
    Waiting,
    Speaking,
}
enum Event {
    State(Phase, String),
    Level(Voice),
    /// A new sentence starts, with the lips for it.
    Line(Arc<[Cue]>, String),
    /// Seconds of the sentence that were really heard.
    At(f32),
    Draft(String),
    Text(String),
    /// "Hey ARGUS" was heard.
    Wake,
    /// Someone spoke over the reply.
    Over,
    Done,
    Error(String),
}
#[derive(Clone)]
struct Turn {
    id: u64,
    epoch: Arc<AtomicU64>,
    finish: Arc<AtomicU64>,
    pause: Arc<AtomicBool>,
    events: Sender<(u64, Event)>,
    expires: Instant,
}
impl Turn {
    fn valid(&self) -> bool {
        self.epoch.load(SeqCst) == self.id
    }
    fn check(&self) -> Result<()> {
        ensure!(self.valid(), "Oprit");
        ensure!(
            Instant::now() < self.expires,
            "Intervalul de voce a expirat"
        );
        Ok(())
    }
    fn send(&self, event: Event) {
        if self.valid() {
            let _ = self.events.send((self.id, event));
        }
    }
    fn state(&self, phase: Phase, msg: impl Into<String>) {
        self.send(Event::State(phase, msg.into()))
    }
}
#[derive(Deserialize)]
struct Pack {
    id: String,
    archive: Option<Archive>,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Archive {
    url: String,
    size: u64,
    sha256: String,
}
#[derive(Deserialize)]
struct Asset {
    #[serde(default)]
    repo: String,
    #[serde(default)]
    revision: String,
    file: String,
    size: u64,
    sha256: String,
}
struct Models {
    folder: PathBuf,
    offline: bool,
    seen: HashMap<PathBuf, std::time::SystemTime>,
}
impl Models {
    fn get(&mut self, turn: &Turn, name: &str) -> Result<Vec<PathBuf>> {
        let packs: Vec<Pack> = serde_json::from_str(include_str!("../engine/speech-models.json"))?;
        let pack = packs
            .into_iter()
            .find(|p| p.id == name)
            .context("Pachet de voce necunoscut")?;
        if !self.folder.exists() {
            crate::directory(&self.folder)?;
        }
        ensure!(
            self.folder.is_dir() && !self.folder.is_symlink(),
            "Directorul vocii nu este valid"
        );
        let Some(archive) = &pack.archive else {
            return pack.assets.iter().map(|a| self.asset(turn, a)).collect();
        };
        // Packs with generic file names get their own directory.
        let dir = self.folder.join(&pack.id);
        if !dir.exists() {
            crate::directory(&dir)?;
        }
        ensure!(
            dir.is_dir() && !dir.is_symlink(),
            "Directorul vocii nu este valid"
        );
        let paths: Vec<_> = pack
            .assets
            .iter()
            .map(|a| dir.join(leaf(&a.file)))
            .collect();
        if !paths.iter().all(|p| p.is_file()) {
            let name = leaf(&archive.url);
            let packed = self.folder.join(name);
            if packed.is_file() {
                ensure!(
                    verified(turn, &packed, archive.size, &archive.sha256)?,
                    "SHA-256 diferit · {name}"
                );
            } else {
                let near = crate::install::supply(name, archive.size).is_some();
                ensure!(near || !self.offline, "Lipsește {name} în modul offline");
                download(turn, &archive.url, &packed, archive.size, &archive.sha256)?;
            }
            turn.state(Phase::Setup, format!("Despachetez {name}"));
            unpack(turn, &packed, &dir, &pack.assets)?;
            fs::remove_file(&packed)?;
        }
        for (file, a) in paths.iter().zip(&pack.assets) {
            self.known(turn, file, a)?;
        }
        Ok(paths)
    }
    /// Hash a file once for every modification time.
    fn known(&mut self, turn: &Turn, file: &Path, a: &Asset) -> Result<()> {
        let name = leaf(&a.file);
        ensure!(!file.is_symlink(), "Legătură refuzată pentru {name}");
        let meta = fs::metadata(file)?;
        if self.seen.get(file) != Some(&meta.modified()?) || meta.len() != a.size {
            turn.state(Phase::Setup, format!("Verific {name}"));
            ensure!(
                verified(turn, file, a.size, &a.sha256)?,
                "SHA-256 diferit · {name}"
            );
            self.seen.insert(file.to_owned(), meta.modified()?);
        }
        Ok(())
    }
    fn asset(&mut self, turn: &Turn, a: &Asset) -> Result<PathBuf> {
        let name = leaf(&a.file);
        let file = self.folder.join(name);
        turn.check()?;
        ensure!(!file.is_symlink(), "Legătură refuzată pentru {name}");
        if !file.is_file() {
            let near = crate::install::supply(name, a.size).is_some();
            ensure!(near || !self.offline, "Lipsește {name} în modul offline");
            let url = format!(
                "https://huggingface.co/{}/resolve/{}/{}",
                a.repo, a.revision, a.file
            );
            download(turn, &url, &file, a.size, &a.sha256)?;
        }
        self.known(turn, &file, a)?;
        Ok(file)
    }
}
fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
fn verified(turn: &Turn, path: &Path, size: u64, sha256: &str) -> Result<bool> {
    let mut input = fs::File::open(path)?;
    if input.metadata()?.len() != size {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    let mut buf = vec![0; 262144];
    loop {
        turn.check()?;
        let count = input.read(&mut buf)?;
        if count == 0 {
            break;
        }
        hash.update(&buf[..count]);
    }
    Ok(format!("{:x}", hash.finalize()) == sha256)
}
/// Resumable transfer. The final name appears only after the hash matches.
fn download(turn: &Turn, url: &str, file: &Path, size: u64, sha256: &str) -> Result<()> {
    let name = leaf(url);
    let part = file.with_file_name(format!("{name}.part"));
    let mut output = OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&part)?;
    ensure!(
        unsafe {
            libc::flock(
                std::os::fd::AsRawFd::as_raw_fd(&output),
                libc::LOCK_EX | libc::LOCK_NB,
            )
        } == 0,
        "Descărcare deja activă"
    );
    let mut n = output.metadata()?.len();
    if n > size {
        output.set_len(0)?;
        n = 0;
    }
    if let Some(near) = crate::install::supply(name, size).filter(|_| n < size) {
        turn.state(Phase::Setup, format!("Copiez {name}"));
        output.set_len(0)?;
        n = std::io::copy(&mut fs::File::open(near)?, &mut output)?;
    }
    if n < size {
        turn.state(Phase::Setup, format!("Descarc {name}"));
        let client = reqwest::blocking::Client::builder()
            .https_only(true)
            .connect_timeout(Duration::from_secs(12))
            .timeout(Duration::from_secs(900))
            .build()?;
        let mut req = client.get(url);
        if n > 0 {
            req = req.header("Range", format!("bytes={n}-"))
        }
        let mut r = req
            .send()
            .context("Conexiune indisponibilă pentru voce")?
            .error_for_status()?;
        if r.status() == 206 {
            let range = r
                .headers()
                .get("Content-Range")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default();
            ensure!(
                range.starts_with(&format!("bytes {n}-")),
                "Reluare invalidă"
            );
        } else {
            ensure!(r.status() == 200, "Răspuns de descărcare invalid");
            output.set_len(0)?;
            n = 0
        }
        let mut buf = vec![0u8; 131072];
        let mut prev = 101;
        while n < size {
            turn.check()?;
            let bytes = r.read(&mut buf)?;
            ensure!(
                bytes > 0 && n + bytes as u64 <= size,
                "Transfer incomplet · {name}"
            );
            output.write_all(&buf[..bytes])?;
            n += bytes as u64;
            let pc = 100 * n / size;
            if pc != prev {
                turn.state(Phase::Setup, format!("Descarc vocea · {pc}%"));
                prev = pc;
            }
        }
    }
    output.sync_all()?;
    if !verified(turn, &part, size, sha256)? {
        output.set_len(0)?;
        bail!("Pachet invalid · {name}")
    }
    turn.check()?;
    fs::rename(&part, file)?;
    Ok(())
}
/// Extract only the listed regular files. Archive paths never choose a destination.
fn unpack(turn: &Turn, packed: &Path, dir: &Path, assets: &[Asset]) -> Result<()> {
    let input = std::io::BufReader::new(fs::File::open(packed)?);
    let mut tar: Box<dyn Read> = if packed.extension().is_some_and(|e| e == "bz2") {
        Box::new(bzip2::read::BzDecoder::new(input))
    } else {
        Box::new(flate2::read::GzDecoder::new(input))
    };
    let mut head = [0u8; 512];
    let mut found = 0;
    let mut long: Option<String> = None;
    let mut buf = vec![0; 262144];
    while found < assets.len() {
        turn.check()?;
        tar.read_exact(&mut head)
            .context("Arhivă vocală incompletă")?;
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let field = |a: usize, b: usize| {
            String::from_utf8_lossy(&head[a..b])
                .trim_matches(['\0', ' '])
                .to_owned()
        };
        let mut name = field(0, 100);
        // Long names: a ustar prefix or a GNU record before the file.
        if &head[257..263] == b"ustar\0" && head[345] != 0 {
            name = format!("{}/{name}", field(345, 500));
        }
        if let Some(full) = long.take() {
            name = full;
        }
        let size = u64::from_str_radix(&field(124, 136), 8).context("Arhivă vocală invalidă")?;
        if head[156] == b'L' {
            ensure!(size <= 4096, "Arhivă vocală invalidă");
            let mut text = vec![0; size.div_ceil(512) as usize * 512];
            tar.read_exact(&mut text)?;
            text.truncate(size as usize);
            long = Some(
                String::from_utf8_lossy(&text)
                    .trim_end_matches('\0')
                    .to_owned(),
            );
            continue;
        }
        let wanted = assets
            .iter()
            .find(|a| a.file == name && matches!(head[156], b'0' | 0));
        let target = wanted.map(|a| dir.join(leaf(&a.file)));
        let part = target.as_ref().map(|t| t.with_extension("part"));
        let mut hash = Sha256::new();
        let mut output = match (&part, wanted) {
            (Some(p), Some(a)) => {
                ensure!(size == a.size, "Dimensiune diferită · {name}");
                if p.exists() {
                    fs::remove_file(p)?;
                }
                Some(
                    OpenOptions::new()
                        .create_new(true)
                        .write(true)
                        .mode(0o600)
                        .open(p)?,
                )
            }
            _ => None,
        };
        let mut left = size.div_ceil(512) * 512;
        let mut body = size;
        while left > 0 {
            turn.check()?;
            let n = (left as usize).min(buf.len());
            tar.read_exact(&mut buf[..n])?;
            let data = &buf[..(body as usize).min(n)];
            if let Some(f) = &mut output {
                f.write_all(data)?;
                hash.update(data);
            }
            body -= data.len() as u64;
            left -= n as u64;
        }
        if let (Some(f), Some(p), Some(t), Some(a)) = (output, part, target, wanted) {
            f.sync_all()?;
            ensure!(
                format!("{:x}", hash.finalize()) == a.sha256,
                "SHA-256 diferit · {name}"
            );
            fs::rename(p, t)?;
            found += 1;
        }
    }
    ensure!(
        found == assets.len(),
        "Arhiva vocii nu conține toate fișierele"
    );
    Ok(())
}
struct Decode {
    turn: Turn,
    file: CString,
    samples: Vec<f32>,
    out: Vec<u8>,
    busy: Arc<AtomicBool>,
    end: Arc<AtomicBool>,
    early: bool,
}
unsafe extern "C" fn abort_decode(ctx: *mut c_void) -> bool {
    let d = &*(ctx as *const Decode);
    !d.turn.valid() || Instant::now() >= d.turn.expires || (d.early && d.end.load(SeqCst))
}
unsafe extern "C" fn decoded(ptr: *const c_char, n: usize, ctx: *mut c_void) {
    let d = &mut *(ctx as *mut Decode);
    if !ptr.is_null() && n < 131072 {
        d.out
            .extend_from_slice(std::slice::from_raw_parts(ptr.cast(), n));
    }
}
fn decoder(rx: Receiver<Decode>) {
    let nt = crate::hardware::workers().min(6);
    for mut task in rx {
        let ctx = std::ptr::addr_of_mut!(task).cast();
        let code = unsafe {
            if abort_decode(ctx) {
                -3
            } else {
                arg_stt(
                    task.file.as_ptr(),
                    task.samples.as_ptr(),
                    task.samples.len() as i32,
                    nt,
                    task.early,
                    abort_decode,
                    ctx,
                    decoded,
                )
            }
        };
        let text = String::from_utf8_lossy(&task.out).trim().to_owned();
        if task.early {
            if code == 0 && !task.end.load(SeqCst) && !text.is_empty() {
                task.turn.send(Event::Draft(text));
            }
        } else if code != 0 {
            task.turn
                .send(Event::Error(format!("Whisper · eroare {code}")));
        } else if text.is_empty() {
            task.turn
                .send(Event::Error("N-am distins cuvintele. Reîncearcă.".into()));
        } else {
            task.turn.send(Event::Text(text));
        }
        task.busy.store(false, SeqCst);
    }
}
fn record(turn: &Turn, models: &mut Models, tx: &Sender<Decode>, stage: &Stage) -> Result<()> {
    let which = match std::env::var("ARGUS_WHISPER").as_deref() {
        Ok("tiny") => "whisper-tiny",
        Ok("base") => "whisper-base",
        _ => "whisper-small-q5",
    };
    let path = models.get(turn, which)?;
    let file = CString::new(path[0].as_os_str().as_encoded_bytes())?;
    turn.check()?;
    let _microphone = stage.microphone.lock().unwrap_or_else(|e| e.into_inner());
    let mic = Device::open(true, 16000)?;
    turn.state(Phase::Hearing, "Te ascult");
    let mut meter = Meter::default();
    let mut ring = VecDeque::with_capacity(16);
    let mut samples = Vec::with_capacity(30 * 16000);
    let (mut active, mut gap, mut run, mut voiced) = (false, 0, 0, 0);
    let mut floor = 0.0025f32;
    let mut block = [0i16; 320];
    let mut fill = 0;
    let start = Instant::now();
    let mut last = start;
    let mut preview = 16000 * 2;
    let busy = Arc::new(AtomicBool::new(false));
    let end = Arc::new(AtomicBool::new(false));
    let dispatch = |pcm, early| {
        tx.send(Decode {
            turn: turn.clone(),
            file: file.clone(),
            samples: pcm,
            out: vec![],
            busy: busy.clone(),
            end: end.clone(),
            early,
        })
        .map_err(|_| anyhow::anyhow!("Whisper oprit"))
    };
    let mut dc = 0.;
    // Words spoken before this microphone opened, kept by the listening thread.
    let early = stage.early.lock().unwrap().take();
    if let Some(e) = early.filter(|e| e.at.elapsed() < Duration::from_millis(1500)) {
        if e.speaking {
            active = true;
            voiced = 7;
            samples.extend(e.samples);
        } else {
            for f in e.samples.rchunks_exact(320).take(14) {
                ring.push_front(<[f32; 320]>::try_from(f).unwrap());
            }
        }
    }
    loop {
        turn.check()?;
        if turn.finish.load(SeqCst) == turn.id {
            break;
        }
        ensure!(last.elapsed().as_secs() < 4, "Microfonul nu livrează sunet");
        ensure!(
            active || start.elapsed().as_secs() < 20,
            "Microfon oprit după 20 s de liniște"
        );
        if start.elapsed().as_secs() >= 48 {
            break;
        }
        fill += mic.read(&mut block[fill..])?;
        if fill < block.len() {
            continue;
        }
        fill = 0;
        last = Instant::now();
        let power = meter.push(&block, 16000, false);
        turn.send(Event::Level(meter.value));
        let high = power > (floor * if active { 2.1 } else { 3.1 }).max(0.006);
        if !active && !high {
            floor += (power.min(0.02) - floor) * 0.035
        }
        if high {
            run += 1;
            gap = 0;
            voiced += 1;
        } else {
            gap += 1;
            run = 0;
        }
        let frame = block.map(|v| {
            let v = v as f32 / 32768.;
            dc += (v - dc) * 0.011;
            v - dc
        });
        if !active {
            ring.push_back(frame);
            if ring.len() > 14 {
                ring.pop_front();
            }
            if run < 3 {
                continue;
            }
            active = true;
            voiced = run;
            for x in ring.drain(..) {
                samples.extend_from_slice(&x);
            }
        } else {
            samples.extend_from_slice(&frame);
        }
        if gap >= 46 || samples.len() >= 16000 * 27 {
            break;
        }
        if samples.len() >= preview && !busy.swap(true, SeqCst) {
            dispatch(samples.clone(), true)?;
            preview = samples.len() + 32000;
        }
    }
    drop(mic);
    end.store(true, SeqCst);
    ensure!(
        voiced >= 7 && samples.len() >= 2400,
        "Voce prea scurtă · mai încearcă"
    );
    let peak = samples.iter().copied().map(f32::abs).fold(0.01, f32::max);
    let gain = (0.84 / peak).clamp(0.5, 8.);
    for s in &mut samples {
        *s = (*s * gain).clamp(-1., 1.);
    }
    turn.state(Phase::Decoding, "Transcriu local");
    dispatch(samples, false)
}

#[derive(Default)]
struct Wave {
    rate: u32,
    data: Vec<i16>,
}
#[derive(Deserialize)]
struct Phonemes {
    phoneme_id_map: HashMap<String, Vec<i64>>,
    audio: Audio,
}
#[derive(Deserialize)]
struct Audio {
    sample_rate: i32,
}
struct Mihai {
    path: CString,
    config: Phonemes,
}
unsafe extern "C" fn waveform(ptr: *const i16, n: usize, rate: i32, ctx: *mut c_void) {
    let w = &mut *(ctx as *mut Wave);
    if !ptr.is_null() && (8000..=48000).contains(&rate) && n <= rate as usize * 90 {
        w.rate = rate as u32;
        w.data.extend_from_slice(std::slice::from_raw_parts(ptr, n));
    }
}
unsafe extern "C" fn ipa_text(ptr: *const c_char, n: usize, ctx: *mut c_void) {
    let v = &mut *(ctx as *mut Vec<u8>);
    if !ptr.is_null() && n < 16384 {
        v.extend_from_slice(std::slice::from_raw_parts(ptr.cast(), n));
    }
}
// Approximate fallback when libespeak-ng isn't installed.
fn spelling(text: &str) -> String {
    let mut result = String::new();
    for word in text.to_lowercase().split_whitespace() {
        let chars: Vec<_> = word.chars().collect();
        let vowels: Vec<_> = chars
            .iter()
            .enumerate()
            .filter(|(_, c)| "aeiouăîâ".contains(**c))
            .map(|(i, _)| i)
            .collect();
        let stress = vowels.get(vowels.len().saturating_sub(2));
        if !result.is_empty() {
            result.push(' ');
        }
        for (i, &c) in chars.iter().enumerate() {
            let soft = matches!(chars.get(i + 1), Some('e' | 'i'));
            if Some(&i) == stress {
                result.push('ˈ');
            }
            match c {
                'ă' => result.push('ə'),
                'î' | 'â' => result.push('ɨ'),
                'ș' | 'ş' => result.push('ʃ'),
                'ț' | 'ţ' => result.push_str("ts"),
                'x' => result.push_str("ks"),
                'j' => result.push('ʒ'),
                'c' if soft => result.push_str("tʃ"),
                'g' if soft => result.push_str("dʒ"),
                'c' | 'q' => result.push('k'),
                'g' => result.push('ɡ'),
                'h' if soft && i > 0 && matches!(chars[i - 1], 'c' | 'g') => (),
                'y' => result.push('i'),
                'w' => result.push('v'),
                other => result.push(other),
            }
        }
    }
    result
}
/// Prefer the pinned runtime. A system copy is enough when the download fails.
fn runtime(turn: &Turn, models: &mut Models) -> Result<()> {
    let result = models.get(turn, "onnxruntime").and_then(|p| {
        let file = CString::new(p[0].as_os_str().as_encoded_bytes())?;
        ensure!(
            unsafe { arg_has_ort(file.as_ptr()) },
            "ONNX Runtime incompatibil"
        );
        Ok(())
    });
    if result.is_err() {
        turn.check()?;
        ensure!(
            unsafe { arg_has_ort(std::ptr::null()) },
            "Lipsește libonnxruntime · {}",
            result.unwrap_err()
        );
    }
    Ok(())
}
/// Every file of the first pack with this name start is on the disk.
pub fn installed(kind: &str) -> bool {
    let folder = std::env::var_os("ARGUS_VOICE_DIR").map_or_else(|| crate::recovery::base().join("models/voice"), PathBuf::from);
    let packs: Vec<Pack> = serde_json::from_str(include_str!("../engine/speech-models.json")).unwrap_or_default();
    packs.iter().filter(|p| p.id.starts_with(kind)).any(|p| {
        let dir = if p.archive.is_some() { folder.join(&p.id) } else { folder.clone() };
        p.assets.iter().all(|a| dir.join(leaf(&a.file)).is_file())
    })
}
/// Preset voices in the order used by voice.bin. They belong to no named person.
pub const VOICES: [(&str, &str); 11] = [
    ("F1", "Feminină 1"),
    ("F2", "Feminină 2"),
    ("F3", "Feminină 3"),
    ("F4", "Feminină 4"),
    ("F5", "Feminină 5"),
    ("M1", "Masculină 1"),
    ("M2", "Masculină 2"),
    ("M3", "Masculină 3"),
    ("M4", "Masculină 4"),
    ("M5", "Masculină 5"),
    ("mihai", "Mihai · vocea clasică"),
];
pub const DEFAULT_VOICE: &str = "M1";
pub fn voice_label(id: &str) -> &'static str {
    let find = |id: &str| VOICES.iter().find(|v| v.0 == id).map(|v| v.1);
    find(id).or_else(|| find(DEFAULT_VOICE)).unwrap_or_default()
}
struct Natural {
    folder: CString,
    index: Vec<i32>,
    styles: Vec<f32>,
}
struct Render<'a> {
    turn: &'a Turn,
    wave: Wave,
}
unsafe extern "C" fn halt(ctx: *mut c_void) -> bool {
    let r = &*(ctx as *const Render);
    r.turn.check().is_err()
}
unsafe extern "C" fn collect(ptr: *const i16, n: usize, rate: i32, ctx: *mut c_void) {
    let r = &mut *(ctx as *mut Render);
    waveform(ptr, n, rate, std::ptr::addr_of_mut!(r.wave).cast());
}
/// Compatibility decomposition for the letters Romanian text can contain.
fn decompose(c: char, out: &mut Vec<u32>) {
    let (base, mark) = match c {
        'ă' => ('a', 0x306),
        'Ă' => ('A', 0x306),
        'â' => ('a', 0x302),
        'Â' => ('A', 0x302),
        'î' => ('i', 0x302),
        'Î' => ('I', 0x302),
        'ș' => ('s', 0x326),
        'Ș' => ('S', 0x326),
        'ț' => ('t', 0x326),
        'Ț' => ('T', 0x326),
        'á' => ('a', 0x301),
        'é' => ('e', 0x301),
        'í' => ('i', 0x301),
        'ó' => ('o', 0x301),
        'ú' => ('u', 0x301),
        'à' => ('a', 0x300),
        'è' => ('e', 0x300),
        'ê' => ('e', 0x302),
        'ô' => ('o', 0x302),
        'ö' => ('o', 0x308),
        'ü' => ('u', 0x308),
        'ä' => ('a', 0x308),
        'ë' => ('e', 0x308),
        'ç' => ('c', 0x327),
        'ñ' => ('n', 0x303),
        _ => {
            out.push(c as u32);
            return;
        }
    };
    out.extend([base as u32, mark]);
}
impl Natural {
    const STYLE: usize = 50 * 256 + 8 * 16;
    fn load(turn: &Turn, models: &mut Models) -> Result<Self> {
        runtime(turn, models)?;
        let p = models.get(turn, "natural-ro")?;
        let index = fs::read(&p[4])?
            .chunks_exact(4)
            .map(|b| i32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        // Header: two shapes of three i64. Then every text style, then every pace style.
        let data = fs::read(&p[5])?;
        let count = 10;
        ensure!(data.len() == 48 + count * Self::STYLE * 4, "Voci invalide");
        let f: Vec<f32> = data[48..]
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect();
        let (text, pace) = f.split_at(count * 12800);
        let mut styles = Vec::with_capacity(f.len());
        for i in 0..count {
            styles.extend_from_slice(&text[i * 12800..(i + 1) * 12800]);
            styles.extend_from_slice(&pace[i * 128..(i + 1) * 128]);
        }
        Ok(Self {
            folder: CString::new(p[0].parent().unwrap().as_os_str().as_encoded_bytes())?,
            index,
            styles,
        })
    }
    fn ids(&self, text: &str) -> Vec<i64> {
        let mut units = vec![];
        for c in "<ro>".chars().chain(text.chars()).chain("</ro>".chars()) {
            decompose(c, &mut units);
        }
        units
            .into_iter()
            .filter_map(|u| self.index.get(u as usize))
            .filter(|i| **i >= 0)
            .map(|i| *i as i64)
            .collect()
    }
    fn render(&self, turn: &Turn, text: &str, voice: usize) -> Result<Wave> {
        let ids = self.ids(text);
        let style = &self.styles[voice * Self::STYLE..(voice + 1) * Self::STYLE];
        // Same sentence, same delivery. Different sentences vary naturally.
        let seed = text.bytes().fold(0x811c9dc5u32, |h, b| {
            (h ^ b as u32).wrapping_mul(0x01000193)
        });
        let cores = thread::available_parallelism().map_or(2, |n| n.get());
        let mut out = Render {
            turn,
            wave: Wave::default(),
        };
        let code = unsafe {
            arg_natural(
                self.folder.as_ptr(),
                ids.as_ptr(),
                ids.len() as i64,
                style.as_ptr(),
                if cores <= 2 { 5 } else { 8 },
                1.03,
                seed,
                (cores as i32 / 2).clamp(1, 4),
                halt,
                collect,
                std::ptr::addr_of_mut!(out).cast(),
            )
        };
        turn.check()?;
        ensure!(
            code == 0 && !out.wave.data.is_empty(),
            "Sinteză naturală · eroare {code}"
        );
        Ok(out.wave)
    }
}
impl Mihai {
    fn load(turn: &Turn, models: &mut Models) -> Result<Self> {
        runtime(turn, models)?;
        let p = models.get(turn, "piper-ro-mihai")?;
        Ok(Self {
            path: CString::new(p[0].as_os_str().as_encoded_bytes())?,
            config: serde_json::from_slice(&fs::read(&p[1])?)?,
        })
    }
    fn phonemes(chunk: &str) -> Result<String> {
        // eSpeak NG drops commas, and the voice needs them for its pauses.
        let mut phon = String::new();
        for part in chunk.split_inclusive([',', ';', ':']) {
            let text = CString::new(part)?;
            let mut bytes = Vec::<u8>::new();
            let code = unsafe {
                arg_ipa(
                    text.as_ptr(),
                    ipa_text,
                    std::ptr::addr_of_mut!(bytes).cast(),
                )
            };
            let raw = if code == 0 && !bytes.is_empty() {
                String::from_utf8_lossy(&bytes).into_owned()
            } else {
                spelling(part)
            };
            if !phon.is_empty() {
                phon.push(' ');
            }
            let mut flag = false;
            for c in raw.trim().chars() {
                match c {
                    '(' => flag = true,
                    ')' => flag = false,
                    _ if !flag => phon.push(c),
                    _ => (),
                }
            }
            if let Some(c) = part.trim().chars().last().filter(|c| ".!?,;:".contains(*c)) {
                if !phon.ends_with(c) {
                    phon.push(c);
                }
            }
        }
        Ok(phon)
    }
    fn render(&self, chunk: &str) -> Result<Wave> {
        let phon = Self::phonemes(chunk)?;
        let map = &self.config.phoneme_id_map;
        let mut ids = map.get("^").context("Lipsește începutul frazei")?.clone();
        let pad = map.get("_").context("Marcaj fonetic lipsă")?;
        ids.extend(pad);
        for c in phon.chars() {
            if let Some(units) = map.get(&c.to_string()) {
                ids.extend(units);
                ids.extend(pad);
            }
        }
        ensure!(ids.len() > 2, "Text fără foneme");
        ids.extend(map.get("$").context("Lipsește finalul frazei")?);
        let mut audio = Wave::default();
        let code = unsafe {
            arg_mihai(
                self.path.as_ptr(),
                ids.as_ptr(),
                ids.len() as i64,
                self.config.audio.sample_rate,
                1.,
                waveform,
                std::ptr::addr_of_mut!(audio).cast(),
            )
        };
        ensure!(
            code == 0 && !audio.data.is_empty(),
            "Sinteză Mihai · eroare {code}"
        );
        Ok(audio)
    }
}
/// A period after a list number or an abbreviation does not end the sentence.
fn continues(line: &str) -> bool {
    let line = line.trim().trim_end_matches('.');
    let last = line.split_whitespace().last().unwrap_or_default();
    line.len() <= 3 && line.chars().all(|c| c.is_ascii_digit())
        || [
            "ex", "nr", "dl", "dna", "dvs", "pag", "art", "min", "max", "vs",
        ]
        .contains(&last)
}
/// Emit only stable boundaries in unfinished text. Keep code visible but silent.
fn sentences(text: &str, done: bool) -> Vec<String> {
    let visible = text
        .rsplit_once("</think>")
        .map_or(text, |(_, answer)| answer);
    let visible = visible.split("<think>").next().unwrap_or_default();
    let mut chunks = vec![];
    let mut line = String::new();
    let mut fenced = false;
    for s in visible.split_inclusive('\n') {
        let trimmed = s.trim_start();
        if trimmed.starts_with("\x60\x60\x60") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced || trimmed.is_empty() {
            continue;
        }
        let mut chars = trimmed.chars().peekable();
        while let Some(c) = chars.next() {
            if matches!(c, '*' | '\x60' | '#' | '\0') {
                continue;
            }
            if c != '\n' {
                line.push(c);
            }
            let full = ".?!".contains(c)
                && chars.peek().is_some_and(|x| x.is_whitespace())
                && !(c == '.' && continues(&line));
            // Long sentences break where a speaker would breathe.
            let long = line.len() > 170 && ",;:".contains(c)
                || line.len() > 300 && c.is_whitespace()
                || line.len() > 380;
            if full || c == '\n' || long {
                if line.chars().any(|c| c.is_alphanumeric()) {
                    chunks.push(line.trim().to_owned());
                }
                line.clear();
            }
        }
    }
    if done && line.chars().any(|c| c.is_alphanumeric()) {
        chunks.push(line.trim().to_owned());
    }
    chunks
}
#[derive(Default)]
struct Speaker {
    natural: Option<Natural>,
    mihai: Option<Mihai>,
    /// The natural voice failed once. Do not repeat a download for every sentence.
    skipped: Option<(String, u64)>,
}
impl Speaker {
    /// Natural voice, then Mihai, then eSpeak NG. Every step runs on this computer.
    fn render(
        &mut self,
        turn: &Turn,
        models: &mut Models,
        text: &str,
        choice: &str,
    ) -> Result<(Wave, &'static str)> {
        let forced = std::env::var("ARGUS_TTS").unwrap_or_default();
        let mut reason = String::new();
        if forced != "espeak" {
            let voice = VOICES
                .iter()
                .position(|v| v.0 == choice)
                .or_else(|| VOICES.iter().position(|v| v.0 == DEFAULT_VOICE))
                .unwrap();
            if voice < 10 && forced != "mihai" {
                match self.natural(turn, models, text, voice) {
                    Ok(w) => return Ok((w, VOICES[voice].1)),
                    Err(e) => reason = e.to_string(),
                }
                turn.check()?;
            }
            match self.mihai(turn, models, text) {
                Ok(w) => return Ok((w, "Mihai")),
                Err(e) => reason = format!("{reason} {e}").trim().to_owned(),
            }
            turn.check()?;
        }
        let sentence = CString::new(text)?;
        let mut other = Wave::default();
        let code = unsafe {
            arg_spoken(
                sentence.as_ptr(),
                waveform,
                std::ptr::addr_of_mut!(other).cast(),
            )
        };
        ensure!(
            code == 0 && !other.data.is_empty(),
            "{reason} · eSpeak NG indisponibil"
        );
        Ok((other, "eSpeak NG"))
    }
    fn natural(
        &mut self,
        turn: &Turn,
        models: &mut Models,
        text: &str,
        voice: usize,
    ) -> Result<Wave> {
        if let Some((why, id)) = &self.skipped {
            ensure!(*id != turn.id, "{why}");
        }
        let mut run = || {
            if self.natural.is_none() {
                self.natural = Some(Natural::load(turn, models)?);
            }
            self.natural.as_ref().unwrap().render(turn, text, voice)
        };
        let result = run();
        if let Err(e) = &result {
            self.skipped = Some((e.to_string(), turn.id));
        }
        result
    }
    fn mihai(&mut self, turn: &Turn, models: &mut Models, text: &str) -> Result<Wave> {
        if self.mihai.is_none() {
            self.mihai = Some(Mihai::load(turn, models)?);
        }
        self.mihai.as_ref().unwrap().render(text)
    }
}
enum Sound {
    /// The voice, its name, the sounds of the lips and the sentence.
    Play(Wave, &'static str, Arc<[Cue]>, String),
    End(bool),
    Fail(String),
}
/// Shared by synthesis, playback and the microphone. One ALSA device stays open.
#[derive(Clone, Default)]
struct Stage {
    queued: Arc<AtomicUsize>,
    device: Arc<Mutex<()>>,
    microphone: Arc<Mutex<()>>,
    /// What the listening thread should do: WAKE, OVER and OPEN bits.
    want: Arc<AtomicU8>,
    /// The listening thread holds an open microphone.
    open: Arc<AtomicBool>,
    quit: Arc<AtomicBool>,
    played: Arc<Mutex<VecDeque<f32>>>,
    early: Arc<Mutex<Option<Early>>>,
}
struct Early {
    at: Instant,
    speaking: bool,
    samples: Vec<f32>,
}
const WAKE: u8 = 1;
const OVER: u8 = 2;
const OPEN: u8 = 4;
/// Runs only while it is wanted. Samples are analysed in memory, never stored or sent.
fn listen(stage: Stage, mut models: Models, events: Sender<(u64, Event)>) {
    let turn = Turn {
        id: 1,
        epoch: Arc::new(AtomicU64::new(1)),
        finish: Default::default(),
        pause: Default::default(),
        events,
        expires: Instant::now() + Duration::from_secs(86400 * 365),
    };
    let mut overlap = ear::Overlap::new();
    let mut folder: Option<CString> = None;
    while !stage.quit.load(SeqCst) {
        if stage.want.load(SeqCst) & (WAKE | OVER) == 0 {
            thread::sleep(Duration::from_millis(30));
            continue;
        }
        let result = hear(&stage, &mut models, &turn, &mut overlap, &mut folder);
        stage.open.store(false, SeqCst);
        if let Err(e) = result {
            turn.send(Event::Error(format!("Ascultare · {e}")));
            // Do not reopen a missing microphone or repeat a failed download at once.
            let pause = Instant::now();
            while pause.elapsed().as_secs() < 60
                && stage.want.load(SeqCst) != 0
                && !stage.quit.load(SeqCst)
            {
                thread::sleep(Duration::from_millis(100));
            }
        }
    }
}
fn hear(
    stage: &Stage,
    models: &mut Models,
    turn: &Turn,
    overlap: &mut ear::Overlap,
    folder: &mut Option<CString>,
) -> Result<()> {
    if stage.want.load(SeqCst) & WAKE != 0 && folder.is_none() {
        runtime(turn, models)?;
        let p = models.get(turn, "wake-argus")?;
        *folder = Some(CString::new(
            p[0].parent().unwrap().as_os_str().as_encoded_bytes(),
        )?);
        turn.state(Phase::Idle, "");
    }
    let Ok(_microphone) = stage.microphone.try_lock() else {
        thread::sleep(Duration::from_millis(20));
        return Ok(());
    };
    let mic = Device::open(true, 16000)?;
    stage.open.store(true, SeqCst);
    stage.played.lock().unwrap().clear();
    overlap.clear();
    let mut wake = folder.clone().map(ear::Wake::new);
    let mut recent = VecDeque::<f32>::with_capacity(16000);
    let mut block = [0i16; 320];
    let (mut fill, mut silent) = (0, 0);
    let mut last = Instant::now();
    let keep = |recent: &VecDeque<f32>, n: usize, speaking| {
        *stage.early.lock().unwrap() = Some(Early {
            at: Instant::now(),
            speaking,
            samples: recent
                .iter()
                .skip(recent.len().saturating_sub(n))
                .copied()
                .collect(),
        });
    };
    loop {
        let want = stage.want.load(SeqCst);
        if want == 0 || stage.quit.load(SeqCst) || (want & WAKE != 0 && wake.is_none()) {
            return Ok(());
        }
        ensure!(last.elapsed().as_secs() < 4, "Microfonul nu livrează sunet");
        fill += mic.read(&mut block[fill..])?;
        if fill < block.len() {
            continue;
        }
        fill = 0;
        last = Instant::now();
        let s = block.map(|v| v as f32 / 32768.);
        recent.extend(s);
        while recent.len() > 16000 {
            recent.pop_front();
        }
        let played: Vec<f32> = stage.played.lock().unwrap().drain(..).collect();
        silent = if played.is_empty() { silent + 1 } else { 0 };
        overlap.played(if silent > 5 { &[0.; 320] } else { &played });
        let over = overlap.push(&s) && want & OVER != 0;
        if let Some(w) = wake.as_mut().filter(|_| want & WAKE != 0) {
            let score = w.push(&s).context("Modelul „Hey ARGUS” nu răspunde")?;
            // The reply itself may contain the name, so ask for more certainty then.
            let needed = ear::Wake::THRESHOLD * if want & OVER != 0 { 1.5 } else { 1. };
            if score >= needed {
                keep(&recent, 4480, false);
                stage.want.store(0, SeqCst);
                turn.send(Event::Wake);
                return Ok(());
            }
        }
        if over {
            keep(&recent, 9600, true);
            stage.want.store(0, SeqCst);
            turn.send(Event::Over);
            return Ok(());
        }
    }
}
/// The next sentence is synthesized while the current one plays.
fn synthesize(
    turn: &Turn,
    models: &mut Models,
    speaker: &mut Speaker,
    stage: &Stage,
    out: &SyncSender<(Turn, Sound)>,
    request: Reading,
) {
    let push = |s: Sound| {
        stage.queued.fetch_add(1, SeqCst);
        if out.send((turn.clone(), s)).is_err() {
            stage.queued.fetch_sub(1, SeqCst);
        }
    };
    for chunk in request.chunks {
        if turn.check().is_err() {
            break;
        }
        let text = spoken(&chunk);
        if text.is_empty() {
            continue;
        }
        if stage.queued.load(SeqCst) == 0 {
            turn.state(Phase::Setup, "Pregătesc vocea");
        }
        match speaker.render(turn, models, &text, &request.voice) {
            Ok((mut w, name)) => {
                let cues = avatar::align(&text, &w.data, w.rate).into();
                let quiet = w.rate as usize * breath(&text) as usize / 1000;
                w.data.resize(w.data.len() + quiet, 0);
                push(Sound::Play(w, name, cues, text));
            }
            Err(e) => {
                push(Sound::Fail(e.to_string()));
                return;
            }
        }
    }
    push(Sound::End(request.done));
}
fn playback(rx: Receiver<(Turn, Sound)>, stage: Stage) {
    let mut meter = Meter::default();
    let mut shrink = ear::Shrink::default();
    let mut current: Option<(Turn, u32, Device, std::sync::MutexGuard<()>)> = None;
    loop {
        // Close the device as soon as a turn ends or is interrupted.
        let next = match rx.recv_timeout(Duration::from_millis(20)) {
            Ok(v) => Some(v),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        if current.as_ref().is_some_and(|(t, ..)| t.check().is_err()) {
            current = None;
        }
        let Some((turn, sound)) = next else { continue };
        if turn.valid() {
            match sound {
                Sound::Play(w, name, cues, text) => {
                    let result = (|| {
                        turn.check()?;
                        if !matches!(&current, Some((t, r, ..)) if t.id == turn.id && *r == w.rate)
                        {
                            drop(current.take());
                            let guard = stage.device.lock().unwrap_or_else(|e| e.into_inner());
                            meter = Meter::default();
                            current =
                                Some((turn.clone(), w.rate, Device::open(false, w.rate)?, guard));
                        }
                        turn.state(Phase::Speaking, format!("ARGUS vorbește · {name}"));
                        turn.send(Event::Line(cues, text));
                        let mut heard = 0usize;
                        let device = &current.as_ref().unwrap().2;
                        device.play(&w.data, w.rate, |b| {
                            turn.check()?;
                            while turn.pause.load(SeqCst) {
                                turn.check()?;
                                thread::sleep(Duration::from_millis(12));
                            }
                            if !b.is_empty() {
                                meter.push(b, w.rate, true);
                                turn.send(Event::Level(meter.value));
                                heard += b.len();
                                turn.send(Event::At(heard as f32 / w.rate as f32));
                                if stage.open.load(SeqCst) {
                                    let mut played = stage.played.lock().unwrap();
                                    shrink.push(b, w.rate, &mut played);
                                }
                            }
                            Ok(())
                        })
                    })();
                    if let Err(e) = result {
                        current = None;
                        turn.send(Event::Error(e.to_string()));
                    }
                }
                Sound::End(true) => {
                    current = None;
                    turn.send(Event::Done);
                }
                Sound::End(false) => {
                    if stage.queued.load(SeqCst) == 1 {
                        current = None;
                        turn.state(Phase::Waiting, "ARGUS scrie…");
                    }
                }
                Sound::Fail(e) => {
                    current = None;
                    turn.send(Event::Error(e));
                }
            }
        } else {
            current = None;
        }
        stage.queued.fetch_sub(1, SeqCst);
    }
}
struct Reading {
    chunks: Vec<String>,
    voice: String,
    done: bool,
}
enum Work {
    Input,
    Read(Reading),
}
fn audio(rx: Receiver<(Turn, Work)>, mut models: Models, stage: Stage) {
    let (tx, asr) = mpsc::channel();
    thread::spawn(move || decoder(asr));
    let (out, sounds) = mpsc::sync_channel(2);
    let shared = stage.clone();
    thread::spawn(move || playback(sounds, shared));
    let mut speaker = Speaker::default();
    for (turn, work) in rx {
        if !turn.valid() {
            continue;
        }
        match work {
            Work::Input => {
                let _device = stage.device.lock().unwrap_or_else(|e| e.into_inner());
                if let Err(e) = record(&turn, &mut models, &tx, &stage) {
                    turn.send(Event::Error(e.to_string()));
                }
            }
            Work::Read(r) => synthesize(&turn, &mut models, &mut speaker, &stage, &out, r),
        }
    }
}
pub struct Panel {
    tx: Sender<(Turn, Work)>,
    events: Sender<(u64, Event)>,
    rx: Receiver<(u64, Event)>,
    epoch: Arc<AtomicU64>,
    finish: Arc<AtomicU64>,
    pause: Arc<AtomicBool>,
    last: Instant,
    expires: Instant,
    emitted: usize,
    pub phase: Phase,
    pub meter: Voice,
    pub partial: String,
    pub status: String,
    pub dialog: bool,
    pub read_aloud: bool,
    pub voice: String,
    pub visible: bool,
    stage: Stage,
    ear: Receiver<(u64, Event)>,
    pub session: usize,
    pub pending: Option<String>,
    pub history: [f32; 22],
    /// The sentence being heard and its number.
    pub line: (String, u32),
    cues: Arc<[Cue]>,
    at: (f32, Instant),
    listen_at: Option<Instant>,
    final_at: Option<Instant>,
    request_at: Option<Instant>,
    times: [Option<u64>; 3],
}
impl Drop for Panel {
    fn drop(&mut self) {
        self.epoch.fetch_add(1, SeqCst);
        self.stage.quit.store(true, SeqCst);
    }
}
/// The microphone opens only for a feature the user turned on.
fn wanted(phase: Phase, visible: bool, wake: bool, over: bool) -> u8 {
    let wake = if wake { WAKE } else { 0 };
    match phase {
        _ if !visible => 0,
        Phase::Idle => wake,
        Phase::Waiting if over => wake | OPEN,
        Phase::Waiting => wake,
        Phase::Speaking => wake | if over { OVER } else { 0 },
        _ => 0,
    }
}
impl Panel {
    pub fn new(folder: PathBuf, offline: bool, render: bool) -> Self {
        let (tx, commands) = mpsc::channel();
        let (events, rx) = mpsc::channel();
        let (heard, ear) = mpsc::channel();
        let stage = Stage::default();
        if !render {
            let folder = std::env::var_os("ARGUS_VOICE_DIR").map_or(folder, PathBuf::from);
            let models = || Models {
                folder: folder.clone(),
                offline,
                seen: HashMap::new(),
            };
            let (speech, wake) = (models(), models());
            let (a, b) = (stage.clone(), stage.clone());
            thread::spawn(move || audio(commands, speech, a));
            thread::spawn(move || listen(b, wake, heard));
        }
        Self {
            tx,
            events,
            rx,
            epoch: Arc::new(AtomicU64::new(1)),
            finish: Arc::new(AtomicU64::new(0)),
            pause: Arc::new(AtomicBool::new(false)),
            last: Instant::now(),
            expires: Instant::now(),
            emitted: 0,
            phase: Phase::Idle,
            meter: Voice::default(),
            partial: String::new(),
            status: String::new(),
            dialog: false,
            read_aloud: false,
            voice: DEFAULT_VOICE.into(),
            visible: true,
            stage,
            ear,
            session: 0,
            pending: None,
            history: [0.; 22],
            line: (String::new(), 0),
            cues: Arc::from([]),
            at: (0., Instant::now()),
            listen_at: None,
            final_at: None,
            request_at: None,
            times: [None; 3],
        }
    }
    /// Waiting for the wake phrase or for an interruption, with the microphone open.
    pub fn listening(&self) -> bool {
        self.stage.open.load(SeqCst)
    }
    pub fn active(&self) -> bool {
        self.phase != Phase::Idle
    }
    pub fn paused(&self) -> bool {
        self.pause.load(SeqCst)
    }
    pub fn stop(&mut self) {
        self.epoch.fetch_add(1, SeqCst);
        self.pause.store(false, SeqCst);
        self.emitted = 0;
        self.phase = Phase::Idle;
        self.pending = None;
        self.dialog = false;
        self.partial.clear();
        self.meter = Voice::default();
        self.history.fill(0.);
        self.status.clear();
    }
    pub fn renew(&mut self) {
        self.expires = Instant::now() + Duration::from_secs(900);
    }
    fn enqueue(&mut self, cmd: Work) -> Result<()> {
        let turn = Turn {
            id: self.epoch.load(SeqCst),
            epoch: self.epoch.clone(),
            finish: self.finish.clone(),
            pause: self.pause.clone(),
            events: self.events.clone(),
            expires: self.expires,
        };
        if self.tx.send((turn, cmd)).is_err() {
            self.stop();
            bail!("Motor audio indisponibil");
        }
        Ok(())
    }
    fn read(&mut self, chunks: Vec<String>, done: bool) -> Result<()> {
        let voice = self.voice.clone();
        self.enqueue(Work::Read(Reading {
            chunks,
            voice,
            done,
        }))
    }
    fn begin(&mut self, session: usize, cmd: Work, dialog: bool) -> Result<()> {
        self.stop();
        self.stage.want.store(0, SeqCst);
        self.session = session;
        self.dialog = dialog;
        self.phase = Phase::Setup;
        self.status = match cmd {
            Work::Input => "Pregătesc microfonul",
            Work::Read(..) => "Pregătesc vocea",
        }
        .into();
        self.enqueue(cmd)
    }
    pub fn level(&mut self, v: Voice) {
        self.last = Instant::now();
        self.meter = v;
        self.history.rotate_left(1);
        self.history[21] = v.energy;
    }
    /// The lips of this sentence and the place in it at this moment.
    pub fn lips(&self) -> (Arc<[Cue]>, f32) {
        let ahead = if self.paused() { 0. } else { self.at.1.elapsed().as_secs_f32().min(0.08) };
        (self.cues.clone(), self.at.0 + ahead)
    }
    /// Shows a moment of a sentence without sound, for pictures.
    #[cfg(test)]
    pub fn show_line(&mut self, text: &str, cues: Vec<Cue>, at: f32) {
        self.phase = Phase::Speaking;
        self.line = (text.into(), self.line.1 + 1);
        self.cues = cues.into();
        self.at = (at, Instant::now());
    }
    pub fn signal(&self, reduced: bool) -> Voice {
        if reduced || self.paused() {
            return Voice::default();
        }
        let mut v = self.meter;
        let decay = (-10. * (self.last.elapsed().as_secs_f32() - 0.055).max(0.)).exp();
        v.energy *= decay;
        v.bass *= decay;
        v.body *= decay;
        v.air *= decay;
        v.edge *= decay;
        v
    }
    pub fn wait(&mut self, session: usize, id: String, dialog: bool) {
        self.stop();
        self.session = session;
        self.pending = Some(id);
        self.dialog = dialog;
        self.request_at = Some(Instant::now());
        self.times[2] = None;
        self.phase = Phase::Waiting;
        self.status = "ARGUS pregătește răspunsul".into();
    }
    fn feed(&mut self, text: &str, done: bool) -> Result<()> {
        let chunks = sentences(text, done);
        if done && chunks.is_empty() && self.emitted == 0 {
            self.stop();
            self.status = "Doar cod · vezi răspunsul scris".into();
            return Ok(());
        }
        if done || chunks.len() > self.emitted {
            let old = self.emitted;
            self.emitted = chunks.len();
            if done {
                self.pending = None;
            }
            let chunks = chunks.into_iter().skip(old).collect();
            self.read(chunks, done)?;
        }
        Ok(())
    }
    pub fn metrics(&self) -> String {
        let [a, b, c] = self
            .times
            .map(|n| n.map_or("—".to_string(), |ms| format!("{ms} ms")));
        format!("Voce · ultima replică\nAscultare → prima transcriere provizorie   {a}\nOprire captură → transcriere finală   {b}\nÎntrebare → primul sunet redat   {c}")
    }
}

impl App {
    /// Keep a visible partial in its original chat. Never enqueue it as a new request.
    pub fn stop_voice(&mut self) {
        let session = self.talk.session;
        let draft = std::mem::take(&mut self.talk.partial);
        self.talk.stop();
        if !draft.trim().is_empty() {
            if let Some(chat) = self.state.chats.get_mut(session) {
                chat.log.push(("Tu · transcriere incompletă".into(), draft));
                self.dirty();
            }
        }
    }
    pub fn voice_action(&mut self, action: &str) -> Result<()> {
        self.state.show_assistant = true;
        let cur = self.state.current;
        match action {
            "silence" => {
                self.stop_voice();
                self.notice = "Voce oprită".into();
            }
            "pauseaudio" if self.talk.phase == Phase::Speaking => {
                self.talk.pause.fetch_xor(true, SeqCst);
            }
            "mic" if self.talk.phase == Phase::Hearing => {
                self.talk.finish.store(self.talk.epoch.load(SeqCst), SeqCst);
                self.talk.status = "Închei replica".into();
            }
            "wake" => {
                self.state.wake = !self.state.wake;
                self.notice = if self.state.wake {
                    "Aștept „Hey ARGUS” · microfonul rămâne deschis, analiza este locală"
                } else {
                    "Ascultarea „Hey ARGUS” este oprită"
                }
                .into();
                self.dirty();
                self.persist()?;
            }
            "barge" => {
                self.state.no_interrupt = !self.state.no_interrupt;
                self.notice = if self.state.no_interrupt {
                    "În dialog, răspunsul se întrerupe doar din buton sau F4"
                } else {
                    "În dialog, vorbește peste ARGUS ca să îl întrerupi"
                }
                .into();
                self.dirty();
                self.persist()?;
            }
            "mic" | "dialog" => {
                if self.voice_job() {
                    self.ai.cancel();
                }
                let again = action == "dialog" || self.talk.dialog;
                self.stop_voice();
                self.chat_scroll = 0;
                self.talk.renew();
                self.talk.begin(cur, Work::Input, again)?;
            }
            "speaker" => {
                self.talk.read_aloud = !self.talk.read_aloud;
                self.notice = if self.talk.read_aloud {
                    "Citesc și răspunsurile la mesajele scrise"
                } else {
                    "Citirea mesajelor scrise este oprită"
                }
                .into();
            }
            "replay" => {
                let data = self
                    .state
                    .active()
                    .log
                    .iter()
                    .rev()
                    .find(|(r, _)| r == "ARGUS")
                    .context("Niciun răspuns de citit")?
                    .1
                    .clone();
                let parts = sentences(&data, true);
                ensure!(!parts.is_empty(), "Răspunsul conține doar cod");
                self.say(parts)?;
            }
            "voices" => {
                let current = voice_label(&self.talk.voice);
                self.menu(
                    "Vocea ARGUS",
                    VOICES
                        .iter()
                        .map(|(id, name)| {
                            let mark = if *name == current {
                                "  ·  aleasă"
                            } else {
                                ""
                            };
                            (format!("{name}{mark}"), format!("voice:{id}"))
                        })
                        .collect(),
                );
            }
            _ => {
                let Some(id) = action.strip_prefix("voice:") else {
                    return Ok(());
                };
                ensure!(VOICES.iter().any(|v| v.0 == id), "Voce necunoscută");
                self.state.voice = id.into();
                self.talk.voice = id.into();
                self.dirty();
                self.persist()?;
                self.say(sentences(
                    "Bună! Așa sună vocea mea. Spune-mi dacă îți place.",
                    true,
                ))?;
            }
        }
        Ok(())
    }
    fn say(&mut self, parts: Vec<String>) -> Result<()> {
        self.chat_scroll = 0;
        self.talk.renew();
        self.stop_voice();
        self.talk.request_at = None;
        let work = Work::Read(Reading {
            chunks: parts,
            voice: self.talk.voice.clone(),
            done: true,
        });
        self.talk.begin(self.state.current, work, false)
    }
    fn transcribed(&mut self, text: String) -> Result<()> {
        let dialog = self.talk.dialog;
        self.talk.stop();
        // Only the wake phrase: the question follows.
        let Some(text) = ear::after_wake(&text).map(str::to_owned) else {
            return self.talk.begin(self.state.current, Work::Input, dialog);
        };
        self.chat_scroll = 0;
        self.state
            .active_mut()
            .log
            .push(("Tu · voce".into(), text.clone()));
        self.dirty();
        self.persist()?;
        if self.ai.active.is_empty() {
            self.talk.status = "Transcris · alege un model pentru răspuns".into();
            self.notice = "Replica ta este salvată. Activează un model în Modele.".into();
            return Ok(());
        }
        let mode = std::mem::replace(&mut self.mode, 0);
        let result = self.queue_text(Some(&text));
        self.mode = mode;
        let id = result?;
        self.talk.wait(self.state.current, id, dialog);
        Ok(())
    }
    pub fn voice_tick(&mut self) -> Result<bool> {
        let mut changed = false;
        let over = !self.state.no_interrupt
            && (self.talk.dialog || self.state.wake)
            && !self.talk.paused();
        self.talk.stage.want.store(
            wanted(
                self.talk.phase,
                self.talk.visible && !self.render,
                self.state.wake,
                over,
            ),
            SeqCst,
        );
        while let Ok((_, event)) = self.talk.ear.try_recv() {
            changed = true;
            match event {
                Event::Wake if self.state.wake => self.voice_action("dialog")?,
                Event::Over if self.talk.phase == Phase::Speaking => self.voice_action("dialog")?,
                Event::State(_, msg) if !self.talk.active() => self.talk.status = msg,
                Event::Error(e) => {
                    self.notice = e.clone();
                    self.report(&e);
                }
                _ => (),
            }
        }
        if self.talk.active()
            && (!self.state.show_assistant
                || self.state.current != self.talk.session
                || Instant::now() >= self.talk.expires)
        {
            self.stop_voice();
            self.notice = "Sesiunea vocală s-a încheiat".into();
            return Ok(true);
        }
        if let Some(id) = &self.talk.pending {
            if !self
                .state
                .active()
                .queue
                .iter()
                .any(|j| &j.id == id && matches!(j.status.as_str(), "așteaptă" | "în curs"))
            {
                self.talk.stop();
                return Ok(true);
            }
        }
        while let Ok((id, event)) = self.talk.rx.try_recv() {
            if id != self.talk.epoch.load(SeqCst) {
                continue;
            }
            changed = true;
            match event {
                Event::State(p, msg) => {
                    self.talk.phase = p;
                    self.talk.status = msg;
                    if p == Phase::Hearing {
                        self.talk.listen_at = Some(Instant::now());
                        self.talk.times = [None; 3];
                    }
                    if p == Phase::Decoding {
                        self.talk.final_at = Some(Instant::now());
                    }
                }
                Event::Level(v) => {
                    if v.reply && v.energy > 0.02 && self.talk.times[2].is_none() {
                        self.talk.times[2] =
                            self.talk.request_at.map(|t| t.elapsed().as_millis() as u64);
                    }
                    self.talk.level(v)
                }
                Event::Line(cues, text) => {
                    self.talk.cues = cues;
                    self.talk.line = (text, self.talk.line.1.wrapping_add(1));
                    self.talk.at = (0., Instant::now());
                }
                Event::At(s) => self.talk.at = (s, Instant::now()),
                Event::Draft(text) => {
                    if self.talk.phase == Phase::Hearing {
                        if self.talk.times[0].is_none() {
                            self.talk.times[0] =
                                self.talk.listen_at.map(|t| t.elapsed().as_millis() as u64);
                        }
                        self.talk.partial = text;
                    }
                }
                Event::Text(text) => {
                    self.talk.times[1] = self.talk.final_at.map(|t| t.elapsed().as_millis() as u64);
                    self.transcribed(text)?;
                }
                Event::Wake | Event::Over => (),
                Event::Done => {
                    let dialog = self.talk.dialog;
                    self.talk.stop();
                    if dialog {
                        self.talk.begin(self.state.current, Work::Input, true)?;
                    }
                }
                Event::Error(e) => {
                    let partial = std::mem::take(&mut self.talk.partial);
                    self.talk.stop();
                    self.talk.status = e.clone();
                    self.notice = e.clone();
                    self.report(&e);
                    if !partial.is_empty() {
                        self.state
                            .active_mut()
                            .log
                            .push(("Tu · transcriere incompletă".into(), partial));
                        self.dirty();
                    }
                }
            }
        }
        Ok(changed)
    }
    pub fn voice_job(&self) -> bool {
        self.talk.pending.as_ref().is_some_and(|id| {
            self.state.current == self.job_session
                && self.state.show_assistant
                && self
                    .state
                    .active()
                    .queue
                    .iter()
                    .any(|j| &j.id == id && j.status == "în curs")
        })
    }
    pub fn voice_piece(&mut self) -> Result<()> {
        if self.voice_job() {
            if let Ok(text) = std::str::from_utf8(&self.stream) {
                self.talk.feed(text, false)?;
            }
        }
        Ok(())
    }
    pub fn voice_reply(&mut self, id: Option<&str>, data: &str) -> Result<()> {
        if self.state.current == self.job_session
            && self.state.show_assistant
            && id.is_some()
            && self.talk.pending.as_deref() == id
        {
            self.chat_scroll = 0;
            self.persist()?;
            self.talk.feed(data, true)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speech_excludes_fenced_source() {
        assert_eq!(
            sentences(
                "<think>private</think>Salut!\n~~~\nfn main(){}\n~~~\nBine.",
                true
            ),
            ["Salut!", "Bine."]
        );
        assert_eq!(sentences("Te aud. Încă scr", false), ["Te aud."]);
        assert!(sentences("<think>Nu citi. ", false).is_empty());
    }
    #[test]
    fn recognition_is_revocable() {
        let mut p = Panel::new(PathBuf::new(), true, true);
        let t = Turn {
            id: 1,
            epoch: p.epoch.clone(),
            finish: p.finish.clone(),
            pause: p.pause.clone(),
            events: p.events.clone(),
            expires: Instant::now() + Duration::from_secs(60),
        };
        p.stop();
        t.send(Event::Text("întârziat".into()));
        assert!(p.rx.try_recv().is_err());
    }
    #[test]
    fn locks_include_all_audio_assets() {
        let m: Vec<Pack> =
            serde_json::from_str(include_str!("../engine/speech-models.json")).unwrap();
        assert_eq!(m.len(), 7);
        for p in m {
            if let Some(a) = &p.archive {
                assert!(a.url.starts_with("https://github.com/") && a.size > 0);
                assert_eq!(a.sha256.len(), 64);
            }
            for a in p.assets {
                assert_eq!(a.sha256.len(), 64);
                assert!(a.revision.len() == 40 || p.archive.is_some());
                assert!(a.size > 0);
            }
        }
    }
    #[test]
    fn sentences_keep_lists_and_abbreviations_whole() {
        assert_eq!(
            sentences(
                "1. Deschid fișierul. 2. Verific, de ex. testele. Gata",
                true
            ),
            [
                "1. Deschid fișierul.",
                "2. Verific, de ex. testele.",
                "Gata"
            ]
        );
        let long = format!(
            "{}, {}",
            "cuvânt ".repeat(24).trim(),
            "alt ".repeat(9).trim()
        );
        let parts = sentences(&long, true);
        assert_eq!(parts.len(), 2);
        assert!(parts[0].ends_with(','));
        // Streaming never changes what was already read.
        let text = "Unu, doi. 3. Trei patru! Cinci? Șase.";
        let all = sentences(text, true);
        for (i, _) in text.char_indices() {
            let part = sentences(&text[..i], false);
            assert_eq!(part, all[..part.len()]);
        }
    }
    #[test]
    fn unknown_voice_uses_the_default() {
        assert_eq!(voice_label(""), voice_label(DEFAULT_VOICE));
        assert_eq!(voice_label("F2"), "Feminină 2");
    }
    #[test]
    fn romanian_letters_are_decomposed() {
        let mut out = vec![];
        for c in "șțăâî".chars() {
            decompose(c, &mut out);
        }
        assert_eq!(
            out,
            [0x73, 0x326, 0x74, 0x326, 0x61, 0x306, 0x61, 0x302, 0x69, 0x302]
        );
    }
    #[test]
    fn microphone_opens_only_when_asked() {
        use Phase::*;
        for p in [Idle, Setup, Hearing, Decoding, Waiting, Speaking] {
            assert_eq!(wanted(p, true, false, false), 0);
            assert_eq!(wanted(p, false, true, true), 0);
        }
        assert_eq!(wanted(Idle, true, true, true), WAKE);
        assert_eq!(wanted(Idle, true, false, true), 0);
        assert_eq!(wanted(Speaking, true, false, true), OVER);
        assert_eq!(wanted(Hearing, true, true, true), 0);
    }
    fn turn(epoch: u64) -> (Turn, Receiver<(u64, Event)>) {
        let (events, rx) = mpsc::channel();
        let t = Turn {
            id: 1,
            epoch: Arc::new(AtomicU64::new(epoch)),
            finish: Default::default(),
            pause: Default::default(),
            events,
            expires: Instant::now() + Duration::from_secs(900),
        };
        (t, rx)
    }
    /// ARGUS_VOICE_TEST=dir cargo test local_voice -- --ignored --nocapture
    /// Uses or downloads the pinned packs, then writes one WAV for every voice.
    #[test]
    #[ignore = "needs the voice packs"]
    fn local_voice() {
        let dir = PathBuf::from(std::env::var("ARGUS_VOICE_TEST").unwrap());
        let (t, _rx) = turn(1);
        let mut models = Models {
            folder: dir.clone(),
            offline: std::env::var("ARGUS_OFFLINE").is_ok(),
            seen: HashMap::new(),
        };
        let mut speaker = Speaker::default();
        let text = std::env::var("ARGUS_VOICE_TEXT").unwrap_or_else(|_| {
            "Bună! Am verificat src/main.rs și am reparat 2 erori din 14. Vrei să pornesc testele?"
                .into()
        });
        for (id, name) in VOICES.iter().take(10) {
            let start = Instant::now();
            let mut all = Wave::default();
            let mut first = 0;
            for s in sentences(&text.replace("{voce}", name), true) {
                let s = spoken(&s);
                let (w, used) = speaker.render(&t, &mut models, &s, id).unwrap();
                assert_eq!(used, *name);
                if first == 0 {
                    first = start.elapsed().as_millis();
                }
                all.rate = w.rate;
                all.data.extend(w.data);
                all.data
                    .resize(all.data.len() + (w.rate * breath(&s) / 1000) as usize, 0);
            }
            let seconds = all.data.len() as f32 / all.rate as f32;
            assert!((2. ..40.).contains(&seconds));
            println!(
                "{id}: {seconds:.1}s audio, primul sunet {first} ms, total {} ms",
                start.elapsed().as_millis()
            );
            let bytes = all.data.len() as u32 * 2;
            let mut f = fs::File::create(dir.join(format!("{id}.wav"))).unwrap();
            f.write_all(b"RIFF").unwrap();
            f.write_all(&(36 + bytes).to_le_bytes()).unwrap();
            f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0").unwrap();
            f.write_all(&all.rate.to_le_bytes()).unwrap();
            f.write_all(&(all.rate * 2).to_le_bytes()).unwrap();
            f.write_all(b"\x02\0\x10\0data").unwrap();
            f.write_all(&bytes.to_le_bytes()).unwrap();
            for v in all.data {
                f.write_all(&v.to_le_bytes()).unwrap();
            }
        }
        // An interrupted turn stops before it renders.
        let (stopped, _rx) = turn(2);
        assert!(speaker
            .render(&stopped, &mut models, "Bună ziua.", "F1")
            .is_err());
    }
    /// Whole path through ALSA: wake phrase from ARGUS_MIC, reply to ARGUS_OUTPUT.
    #[test]
    #[ignore = "needs the voice packs and ALSA devices"]
    fn local_devices() {
        let dir = PathBuf::from(std::env::var("ARGUS_VOICE_TEST").unwrap());
        let mut p = Panel::new(dir, false, false);
        p.stage.want.store(WAKE, SeqCst);
        let limit = Duration::from_secs(60);
        loop {
            match p.ear.recv_timeout(limit).expect("wake phrase") {
                (_, Event::Wake) => break,
                (_, Event::Error(e)) => panic!("{e}"),
                _ => (),
            }
        }
        assert!(p.stage.early.lock().unwrap().is_some());
        p.renew();
        let work = Work::Read(Reading {
            chunks: vec!["Bună!".into(), "Am 2 fișiere.".into()],
            voice: "M1".into(),
            done: true,
        });
        p.begin(0, work, false).unwrap();
        let (mut spoken, mut loud) = (false, 0f32);
        loop {
            match p.rx.recv_timeout(limit).expect("reply").1 {
                Event::State(Phase::Speaking, m) => spoken |= m.contains("Masculină 1"),
                Event::Level(v) => loud = loud.max(v.energy),
                Event::Done => break,
                Event::Error(e) => panic!("{e}"),
                _ => (),
            }
        }
        assert!(spoken && loud > 0.3);
        assert_eq!(p.stage.queued.load(SeqCst), 0);
    }
}
