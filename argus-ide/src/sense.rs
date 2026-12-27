//! Search by meaning. A small local model turns every piece of the project and
//! the question into directions, and the closest pieces answer. It joins the
//! search by words and never replaces it. The project never leaves the computer.
use super::*;
use rusqlite::{params, Connection};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
const DB: &str = "sense-v1.sqlite3";
/// Enough for one piece of a source. Longer pieces lose their end.
const TOKENS: i32 = 640;
const PIECE: &str = "{}\n{}";
const QUESTION: &str = "Instruct: Given a question about a software project, retrieve the source code that answers it\nQuery:{}";
extern "C" {
    fn arg_embed_open(path: *const c_char, threads: c_int, limit: c_int, size: *mut c_int) -> *mut c_void;
    fn arg_embed_free(raw: *mut c_void);
    fn arg_embed(raw: *mut c_void, text: *const c_char, bytes: c_int, out: *mut f32) -> c_int;
}
struct Model(*mut c_void, usize);
unsafe impl Send for Model {}
impl Drop for Model {
    fn drop(&mut self) {
        unsafe { arg_embed_free(self.0) }
    }
}
impl Model {
    fn open(path: &Path, threads: usize) -> Result<Self> {
        let mut size = 0;
        let raw = unsafe { arg_embed_open(CString::new(path.as_os_str().as_encoded_bytes())?.as_ptr(), threads as c_int, TOKENS, &mut size) };
        ensure!(!raw.is_null() && (32..=8192).contains(&size), "Modelul de căutare nu se poate încărca");
        Ok(Self(raw, size as usize))
    }
    /// One byte for each number is enough to compare directions.
    fn direction(&self, text: &str) -> Result<Vec<i8>> {
        let mut v = vec![0f32; self.1];
        let code = unsafe { arg_embed(self.0, text.as_ptr().cast(), text.len() as c_int, v.as_mut_ptr()) };
        ensure!(code > 0, "Modelul de căutare nu a putut citi textul ({code})");
        let top = v.iter().fold(1e-9f32, |a, b| a.max(b.abs()));
        Ok(v.iter().map(|x| (x / top * 127.) as i8).collect())
    }
}
fn closeness(a: &[i8], b: &[i8]) -> f32 {
    let (mut dot, mut x, mut y) = (0i64, 0i64, 0i64);
    for (a, b) in a.iter().zip(b) {
        let (a, b) = (i64::from(*a), i64::from(*b));
        dot += a * b;
        x += a * a;
        y += b * b;
    }
    dot as f32 / ((x as f64 * y as f64).sqrt() as f32).max(1.)
}
enum Ask {
    Index,
    Query(String, Sender<Result<Vec<i8>>>),
}
#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// The chat or the team needs the processor.
    pause: AtomicBool,
    done: AtomicUsize,
    all: AtomicUsize,
    ready: AtomicBool,
    failed: Mutex<Option<String>>,
    note: Mutex<String>,
}
/// What a search needs. It may outlive the settings menu, not the worker.
#[derive(Clone)]
pub struct Handle {
    tx: Sender<Ask>,
    shared: Arc<Shared>,
}
impl Handle {
    /// The closest pieces, best first: path, digest of the file, first line.
    pub(crate) fn nearest(&self, home: &Path, question: &str) -> Result<Vec<(String, String, usize)>> {
        ensure!(self.shared.ready.load(Ordering::Acquire), "Modelul de căutare se pregătește");
        let (tx, rx) = mpsc::channel();
        self.tx.send(Ask::Query(question.into(), tx)).ok().context("Căutarea după sens s-a oprit")?;
        let q = rx.recv_timeout(Duration::from_secs(20)).context("Modelul de căutare nu a răspuns la timp")??;
        let db = open(home)?;
        let known = db
            .prepare("SELECT digest,v FROM v")?
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?
            .filter_map(rusqlite::Result::ok)
            .map(|(d, v)| (d, closeness(&q, unsafe { std::slice::from_raw_parts(v.as_ptr().cast::<i8>(), v.len()) })))
            .collect::<HashMap<_, _>>();
        let mut out = context_index::pieces(home)?
            .into_iter()
            .filter_map(|(path, file, start, digest)| known.get(&digest).map(|c| (*c, path, file, start)))
            .collect::<Vec<_>>();
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(out.into_iter().take(30).map(|(_, p, f, s)| (p, f, s)).collect())
    }
    fn say(&self, text: &str) {
        if let Ok(mut n) = self.shared.note.lock() {
            *n = text.into();
        }
    }
}
fn open(home: &Path) -> Result<Connection> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        safe(home, &format!("{DB}{suffix}"))?;
    }
    let db = Connection::open(safe(home, DB)?)?;
    db.busy_timeout(Duration::from_secs(5))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS v(digest TEXT PRIMARY KEY, v BLOB NOT NULL); CREATE TABLE IF NOT EXISTS model(name TEXT NOT NULL);")?;
    Ok(db)
}
pub struct Sense {
    pub handle: Handle,
    /// Compares the progress shown with the progress made.
    seen: String,
}
impl Drop for Sense {
    fn drop(&mut self) {
        self.handle.shared.stop.store(true, Ordering::Release);
    }
}
impl Sense {
    pub fn start(root: &Path, home: &Path, model: Option<PathBuf>, folder: &Path) -> Self {
        let (tx, rx) = mpsc::channel();
        let _ = tx.send(Ask::Index);
        let handle = Handle { tx, shared: Arc::default() };
        let (h, root, home, folder) = (handle.clone(), root.to_owned(), home.to_owned(), folder.to_owned());
        std::thread::spawn(move || {
            // Everything typed or shown comes first.
            unsafe { libc::setpriority(libc::PRIO_PROCESS, libc::gettid() as libc::id_t, 15) };
            if let Err(e) = work(&h, &rx, &root, &home, model, &folder) {
                h.say(&format!("{e:#}"));
                if let Ok(mut f) = h.shared.failed.lock() {
                    *f = Some(format!("{e:#}"));
                }
            }
            h.shared.ready.store(false, Ordering::Release);
        });
        Self { handle, seen: String::new() }
    }
    pub fn failed(&self) -> Option<anyhow::Error> {
        self.handle.shared.failed.lock().ok()?.clone().map(anyhow::Error::msg)
    }
    pub fn ready(&self) -> bool {
        self.handle.shared.ready.load(Ordering::Acquire)
    }
    pub fn status(&self) -> String {
        let s = &self.handle.shared;
        let note = s.note.lock().map(|n| n.clone()).unwrap_or_default();
        let (done, all) = (s.done.load(Ordering::Relaxed), s.all.load(Ordering::Relaxed));
        if !note.is_empty() {
            note
        } else if done < all {
            format!("Citesc proiectul · {}%", done * 100 / all)
        } else {
            format!("Pregătită · {}", counted(all, "fragment", "fragmente"))
        }
    }
}
fn work(h: &Handle, rx: &Receiver<Ask>, root: &Path, home: &Path, model: Option<PathBuf>, folder: &Path) -> Result<()> {
    let s = &h.shared;
    let path = match model {
        Some(p) => p,
        None => {
            directory(folder)?;
            assistant::obtain_sense(folder, &|t| h.say(t), &s.stop)?
        }
    };
    h.say("Încarc modelul de căutare");
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).div_ceil(2).clamp(1, 8);
    let model = Model::open(&path, threads)?;
    let db = open(home)?;
    let name = format!("{}:{}:{TOKENS}", path.file_name().unwrap_or_default().to_string_lossy(), path.metadata()?.len());
    let before: Option<String> = db.query_row("SELECT name FROM model", [], |r| r.get(0)).ok();
    if before.as_deref() != Some(&name) {
        db.execute_batch("DELETE FROM v; DELETE FROM model;")?;
        db.execute("INSERT INTO model VALUES(?)", [&name])?;
    }
    s.ready.store(true, Ordering::Release);
    h.say("");
    let mut queue: Vec<(String, String, usize, String)> = vec![];
    loop {
        if s.stop.load(Ordering::Acquire) {
            return Ok(());
        }
        let paused = s.pause.load(Ordering::Acquire);
        let ask = if queue.is_empty() || paused {
            match rx.recv_timeout(Duration::from_millis(300)) {
                Ok(a) => Some(a),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return Ok(()),
            }
        } else {
            match rx.try_recv() {
                Ok(a) => Some(a),
                Err(TryRecvError::Empty) => None,
                Err(_) => return Ok(()),
            }
        };
        match ask {
            Some(Ask::Query(text, tx)) => {
                let _ = tx.send(model.direction(&QUESTION.replace("{}", &text)));
                continue;
            }
            Some(Ask::Index) => {
                context_index::refresh(root, home, &s.stop)?;
                let known = db.prepare("SELECT digest FROM v")?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<HashSet<_>>>()?;
                let pieces = context_index::pieces(home)?;
                let used = pieces.iter().map(|p| p.3.as_str()).collect::<HashSet<_>>();
                for old in known.iter().filter(|d| !used.contains(d.as_str())) {
                    db.execute("DELETE FROM v WHERE digest=?", [old])?;
                }
                s.all.store(pieces.len(), Ordering::Relaxed);
                let mut fresh = HashSet::new();
                queue = pieces.iter().filter(|p| !known.contains(&p.3) && fresh.insert(p.3.clone())).cloned().collect();
                queue.reverse();
                s.done.store(pieces.len() - queue.len(), Ordering::Relaxed);
                continue;
            }
            None if paused => continue,
            None => {}
        }
        let Some((path, _, start, digest)) = queue.pop() else { continue };
        // A file that changed since is read again at the next round.
        if let Some(text) = context_index::piece(root, &path, start, &digest) {
            let v = model.direction(&PIECE.replacen("{}", &path, 1).replacen("{}", &tight(&text), 1))?;
            let bytes = v.iter().map(|b| *b as u8).collect::<Vec<_>>();
            db.execute("INSERT OR REPLACE INTO v VALUES(?,?)", params![digest, bytes])?;
        }
        s.done.fetch_add(1, Ordering::Relaxed);
    }
}
/// Indentation costs time and says little.
fn tight(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for l in text.lines().map(str::trim).filter(|l| l.len() > 1) {
        out.push_str(l);
        out.push('\n');
        if out.len() > 2400 {
            break;
        }
    }
    out
}
impl App {
    pub(crate) fn sense_open(&mut self) {
        if self.state.sense.is_empty() || self.sense.is_some() {
            return;
        }
        let own = Some(PathBuf::from(&self.state.sense)).filter(|p| p.is_absolute());
        self.sense = Some(Sense::start(&self.root, &self.home, own, &recovery::base().join("cautare")));
    }
    /// Called after files changed.
    pub(crate) fn sense_changed(&mut self) {
        if let Some(s) = &self.sense {
            let _ = s.handle.tx.send(Ask::Index);
        }
    }
    pub(crate) fn sense_tick(&mut self) -> bool {
        let busy = self.ai.busy || self.team.working();
        let Some(s) = &mut self.sense else { return false };
        s.handle.shared.pause.store(busy, Ordering::Release);
        let now = s.status();
        let changed = now != s.seen;
        if changed && now.starts_with("Pregătită") {
            self.notice = format!("Căutare după sens · {now}");
        }
        s.seen = now;
        changed
    }
    pub(crate) fn sense_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let mut items = vec![("Caută în proiect cu propriile cuvinte".to_owned(), "sense:ask".to_owned())];
                let title = match &self.sense {
                    Some(s) => {
                        items.push(("Oprește căutarea după sens".into(), "sense:off".into()));
                        format!("Căutare după sens · {}", s.status())
                    }
                    None => {
                        items.insert(0, (format!("Pornește · descarcă o singură dată {} MB", assistant::SENSE_SIZE / 1_000_000), "sense:on".into()));
                        items.push(("Folosește un model GGUF de pe disc…".into(), "sense:file".into()));
                        "Căutare după sens · găsește codul și când nu știi cum se numește".into()
                    }
                };
                self.menu(&title, items);
            }
            "on" => {
                self.state.sense = "inclus".into();
                self.sense_open();
                self.persist()?;
            }
            "off" => {
                self.sense = None;
                self.state.sense.clear();
                self.persist()?;
            }
            "file" => self.ask("sense", "Calea modelului de căutare, format GGUF", ""),
            "use" => {
                let p = PathBuf::from(value.trim());
                ensure!(p.is_absolute() && p.is_file(), "Scrie calea completă a unui fișier GGUF");
                self.state.sense = p.to_string_lossy().into_owned();
                self.sense = None;
                self.sense_open();
                self.persist()?;
            }
            "ask" => self.ask("retrieve", "Ce cauți? De exemplu: unde se salvează fișierul", ""),
            _ => bail!("Acțiune necunoscută pentru căutare"),
        }
        self.dirty();
        Ok(())
    }
}
