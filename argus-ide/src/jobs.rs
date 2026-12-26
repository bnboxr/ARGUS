//! Single-writer job records, private copies, bounded reports. No shell command strings.
use super::*;
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};
use std::{
    ffi::CString,
    io::{Read, Write},
    os::unix::{
        fs::{symlink, OpenOptionsExt},
        process::{CommandExt, ExitStatusExt},
    },
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
};
unsafe extern "C" {
    fn arg_lockdown(
        work: *const libc::c_char,
        paths: *const *const libc::c_char,
        n: usize,
        parent: i32,
    ) -> i32;
}
fn db(home: &Path) -> Result<Connection> {
    let c = Connection::open(home.join("jobs.sqlite3"))?;
    c.busy_timeout(Duration::from_secs(2))?;
    c.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=FULL;
    CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY,kind TEXT NOT NULL,src TEXT NOT NULL,digest TEXT DEFAULT '',last INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS runs(id TEXT,n INTEGER,started INTEGER,ended INTEGER,state TEXT,code INTEGER,receipt TEXT DEFAULT '',detail TEXT DEFAULT '',PRIMARY KEY(id,n));
    CREATE TABLE IF NOT EXISTS events(seq INTEGER PRIMARY KEY,id TEXT,n INTEGER,ts INTEGER,state TEXT,detail TEXT);")?;
    Ok(c)
}
fn exclusive(home: &Path) -> Result<fs::File> {
    let f = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .mode(0o600)
        .read(true)
        .write(true)
        .open(home.join("jobs.lock"))?;
    f.try_lock()
        .context("Există deja o sarcină în acest proiect")?;
    Ok(f)
}
fn recover(c: &mut Connection) -> Result<()> {
    let t = c.transaction()?;
    t.execute("INSERT INTO events(id,n,ts,state,detail) SELECT id,n,?1,'întrerupt','Închiderea sesiunii' FROM runs WHERE ended IS NULL",[now()])?;
    t.execute(
        "UPDATE runs SET state='întrerupt',ended=?1 WHERE ended IS NULL",
        [now()],
    )?;
    t.commit()?;
    Ok(())
}
fn event(c: &Connection, id: &str, n: u32, state: &str, detail: &str) -> Result<()> {
    c.execute(
        "INSERT INTO events(id,n,ts,state,detail) VALUES(?,?,?,?,?)",
        params![id, n, now(), state, detail],
    )?;
    Ok(())
}
fn check(stop: &AtomicBool) -> Result<()> {
    ensure!(!stop.load(Ordering::Acquire), "Oprit la cerere");
    Ok(())
}
fn snapshot(root: &Path, project: &Path, rel: &str, stop: &AtomicBool) -> Result<String> {
    let digest = image(root, project, rel, stop, true)?;
    if rel.is_empty() {
        ensure!(
            project.join("Cargo.toml").is_file() && project.join("Cargo.lock").is_file(),
            "Trebuie Cargo.toml și Cargo.lock în rădăcina proiectului"
        )
    }
    Ok(digest)
}
pub(crate) fn fingerprint(root: &Path, stop: &AtomicBool) -> Result<String> {
    image(root, root, "", stop, false)
}
fn image(root: &Path, project: &Path, rel: &str, stop: &AtomicBool, copy: bool) -> Result<String> {
    let files = if rel.is_empty() {
        list(root)
    } else {
        vec![rel.into()]
    };
    ensure!(
        files.len() < FILES,
        "Prea multe fișiere pentru o copie izolată"
    );
    let mut sha = Sha256::new();
    let mut total = 0u64;
    let mut buf = [0; 65536];
    for name in files {
        check(stop)?;
        let p = safe(root, &name)?;
        ensure!(
            !copy || !p.starts_with(project),
            "Directorul temporar este în proiect"
        );
        let leaf = p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_ascii_lowercase();
        if rel.is_empty()
            && (leaf.ends_with(".key")
                || leaf.ends_with(".pem")
                || leaf.starts_with("credentials")
                || leaf.starts_with("id_rsa")
                || leaf == "secrets.toml"
                || leaf.ends_with(".p12"))
        {
            continue;
        }
        let mut f = fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&p)?;
        let m = f.metadata()?;
        ensure!(
            m.is_file() && m.len() <= 1_073_741_824,
            "Fișier neacceptat ori peste 1 GiB · {name}"
        );
        let d = project.join(if rel.is_empty() {
            name.as_str()
        } else {
            "input.jsonl"
        });
        let mut out = if copy {
            fs::create_dir_all(d.parent().unwrap())?;
            Some(
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(d)?,
            )
        } else {
            None
        };
        sha.update(name.as_bytes());
        sha.update([0]);
        sha.update(m.len().to_le_bytes());
        let mut len = 0u64;
        loop {
            check(stop)?;
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            len += n as u64;
            total += n as u64;
            ensure!(
                total <= 1_073_741_824 && len <= m.len(),
                "Copie peste 1 GiB sau surse schimbate"
            );
            if let Some(f) = &mut out {
                f.write_all(&buf[..n])?;
            }
            sha.update(&buf[..n]);
        }
        ensure!(
            m.len() == len && m.modified()? == f.metadata()?.modified()?,
            "Fișier schimbat · {name}"
        );
    }
    Ok(hex::encode(sha.finalize()))
}
struct Journal {
    tx: Sender<String>,
    file: fs::File,
    count: usize,
    code: Option<i32>,
}
impl Journal {
    fn line(&mut self, s: &str) -> Result<()> {
        if self.count < 5000 {
            let s = if forge_dataset::secret(&serde_json::Value::String(s.into())) {
                "[linie eliminată · posibil secret]".into()
            } else {
                s.chars()
                    .filter(|c| !c.is_control() || *c == '\t')
                    .take(800)
                    .collect::<String>()
            };
            writeln!(self.file, "{s}")?;
            let _ = self.tx.send(s);
        } else if self.count == 5000 {
            writeln!(self.file, "Jurnal limitat la 5.000 de linii")?;
        }
        self.count += 1;
        Ok(())
    }
}
fn drain(mut src: impl Read + Send + 'static, tx: mpsc::SyncSender<String>) {
    std::thread::spawn(move || {
        let mut buf = [0; 8192];
        let mut line = Vec::new();
        loop {
            let Ok(n) = src.read(&mut buf) else { break };
            if n == 0 {
                break;
            }
            for &b in &buf[..n] {
                if b == b'\n' || b == b'\r' {
                    if !line.is_empty()
                        && tx
                            .send(String::from_utf8_lossy(&line).into_owned())
                            .is_err()
                    {
                        return;
                    }
                    line.clear()
                } else if line.len() < 3200 {
                    line.push(b)
                }
            }
        }
        if !line.is_empty() {
            let _ = tx.send(String::from_utf8_lossy(&line).into_owned());
        }
    });
}
struct Group(u32);
impl Drop for Group {
    fn drop(&mut self) {
        unsafe {
            libc::kill(-(self.0 as i32), libc::SIGKILL);
        }
    }
}

struct Toolchain {
    exe: PathBuf,
    ch: PathBuf,
    up: PathBuf,
    paths: std::ffi::OsString,
    ro: Vec<CString>,
}
impl Toolchain {
    fn new(work: &Path) -> Result<Self> {
        let home = PathBuf::from(std::env::var_os("HOME").context("HOME lipsește")?);
        let cargo = std::env::var_os("CARGO_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".cargo"));
        let up = std::env::var_os("RUSTUP_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".rustup"));
        let ch = work.join("cargo");
        fs::create_dir(&ch)?;
        fs::create_dir(work.join("tmp"))?;
        let bin = cargo.join("bin");
        let mut roots = vec![
            PathBuf::from("/usr"),
            "/bin".into(),
            "/lib".into(),
            "/lib64".into(),
            bin.clone(),
            up.clone(),
        ];
        for name in ["git", "registry"] {
            let path = cargo.join(name);
            if path.is_dir() {
                let src = path.canonicalize()?;
                symlink(&src, ch.join(name))?;
                roots.push(src)
            }
        }
        let exe = [
            bin.join("cargo"),
            "/usr/bin/cargo".into(),
            "/usr/local/bin/cargo".into(),
        ]
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file())
        .context("Cargo indisponibil")?;
        let paths = std::env::join_paths([
            bin,
            PathBuf::from("/usr/local/bin"),
            "/usr/bin".into(),
            "/bin".into(),
        ])?;
        let ro = roots
            .into_iter()
            .filter(|p| p.is_absolute() && p.is_dir() && p.parent().is_some())
            .map(|p| CString::new(p.as_os_str().as_encoded_bytes()))
            .collect::<std::result::Result<_, _>>()?;
        Ok(Self {
            exe,
            ch,
            up,
            paths,
            ro,
        })
    }
    fn run(
        &self,
        work: &Path,
        cmd: &str,
        stop: &AtomicBool,
        log: &mut Journal,
        eco: bool,
    ) -> Result<()> {
        let low = eco || hardware::weak();
        let jobs = if low { 1 } else { hardware::workers().min(3) };
        let parallel = jobs.to_string();
        let mut p = Command::new(&self.exe);
        p.current_dir(work.join("project"))
            .env_clear()
            .env("PATH", &self.paths)
            .env("HOME", work)
            .env("RUSTUP_HOME", &self.up)
            .env("CARGO_HOME", &self.ch)
            .env("CARGO_TARGET_DIR", work.join("target"))
            .env("TMPDIR", work.join("tmp"))
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_BUILD_JOBS", &parallel)
            .env("ARGUS_BUILD_JOBS", &parallel)
            .env("RUST_TEST_THREADS", &parallel)
            .env("RAYON_NUM_THREADS", &parallel)
            .env("LANG", "C.UTF-8")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        match cmd {
            "fmtcheck" => {
                p.args(["fmt", "--all", "--", "--check"]);
            }
            "check" | "build" | "test" | "clippy" => {
                p.args([
                    cmd,
                    "--workspace",
                    "--locked",
                    "--offline",
                    "--message-format=short",
                    "--color",
                    "never",
                ]);
            }
            _ => bail!("Operație neacceptată"),
        }
        let ptrs: Vec<usize> = self.ro.iter().map(|p| p.as_ptr() as usize).collect();
        let writable = CString::new(work.as_os_str().as_encoded_bytes())?;
        let parent = std::process::id() as i32;
        unsafe {
            p.pre_exec(move || {
                if arg_lockdown(writable.as_ptr(), ptrs.as_ptr().cast(), ptrs.len(), parent) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        check(stop)?;
        log.line(&format!(
            "Cargo · {cmd} · offline · copie izolată · sarcini paralele {jobs}"
        ))?;
        log.code = None;
        let mut child = p.spawn().context(
            "Lansare refuzată. Verifică toolchain-ul și disponibilitatea Landlock v3 și seccomp",
        )?;
        let group = Group(child.id());
        let start = Instant::now();
        let (tx, rx) = mpsc::sync_channel(256);
        drain(child.stdout.take().unwrap(), tx.clone());
        drain(child.stderr.take().unwrap(), tx);
        let status = (|| -> Result<_> {
            loop {
                check(stop)?;
                ensure!(
                    start.elapsed() < Duration::from_secs(900),
                    "Timp depășit · 15 minute"
                );
                if let Some(s) = child.try_wait()? {
                    return Ok(s);
                }
                match rx.recv_timeout(Duration::from_millis(45)) {
                    Ok(s) => log.line(&s)?,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        std::thread::sleep(Duration::from_millis(12))
                    }
                    _ => {}
                }
            }
        })();
        drop(group);
        if let Ok(code) = child.wait() {
            log.code = code.code().or_else(|| code.signal().map(|n| -n));
        }
        while let Ok(s) = rx.recv_timeout(Duration::from_millis(100)) {
            log.line(&s)?
        }
        let code = status?;
        log.line(&format!(
            "{cmd} · {code} · {:.1}s",
            start.elapsed().as_secs_f32()
        ))?;
        ensure!(code.success(), "Cargo {cmd} · {code}");
        Ok(())
    }
}
fn execute(
    home: &Path,
    root: &Path,
    id: &str,
    n: u32,
    kind: &str,
    rel: &str,
    tx: Sender<String>,
    stop: Arc<AtomicBool>,
    eco: bool,
) -> Result<()> {
    let mut c = db(home)?;
    let dir = home.join("jobs").join(id).join(n.to_string());
    let work = dir.join("work");
    let mut code = None;
    let mut receipt = String::new();
    let result = (|| -> Result<()> {
        directory(&dir)?;
        let mut journal = Journal {
            tx: tx.clone(),
            file: fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(dir.join("log.txt"))?,
            count: 0,
            code: None,
        };
        let work = {
            fs::create_dir(&work)?;
            work.canonicalize()?
        };
        let project = work.join("project");
        fs::create_dir(&project)?;
        journal.line("Pregătesc copia din fișierele salvate pe disc…")?;
        let digest = snapshot(root, &project, rel, &stop)?;
        let old: String = c.query_row("SELECT digest FROM jobs WHERE id=?", [id], |r| r.get(0))?;
        ensure!(
            old.is_empty() || old == digest,
            "Sursele s-au schimbat. Pornește o sarcină nouă pentru versiunea curentă."
        );
        c.execute(
            "UPDATE jobs SET digest=?1 WHERE id=?2 AND digest=''",
            params![&digest, id],
        )?;
        event(&c, id, n, "copie", &digest)?;
        check(&stop)?;
        let stages: &[&str] = if kind == "ci" {
            &["fmtcheck", "check", "clippy", "build", "test"]
        } else {
            std::slice::from_ref(&kind)
        };
        let chain = if kind == "dataset" || kind == "trainbytes" {
            None
        } else {
            Some(Toolchain::new(&work)?)
        };
        let mut outcomes = vec![];
        for stage in stages {
            event(&c, id, n, "etapă", stage)?;
            let res = if let Some(chain) = &chain {
                chain.run(&work, stage, &stop, &mut journal, eco)
            } else if kind == "trainbytes" {
                let run = training::train(&project.join("input.jsonl"), &dir, id, &stop, |s| {
                    event(&c, id, n, "Forge", s)?;
                    journal.line(s)
                });
                journal.code = Some(if run.is_ok() { 0 } else { 1 });
                run.map(|_| ())
            } else {
                let mut m =
                    forge_dataset::prepare(&project.join("input.jsonl"), &dir, "prepare", &stop)?;
                m["source_path"] = serde_json::Value::String(rel.into());
                atomic(
                    &dir.join("dataset/manifest.json"),
                    &serde_json::to_vec_pretty(&m)?,
                )?;
                journal.line(&format!(
                    "Set pregătit · {} rânduri distincte · {}",
                    m["unique"],
                    dir.join("dataset/manifest.json").display()
                ))?;
                journal.code = Some(0);
                Ok(())
            };
            code = journal.code;
            outcomes.push(serde_json::json!({"stage":stage,"code":code,"ok":res.is_ok()}));
            event(
                &c,
                id,
                n,
                if res.is_ok() { "gata" } else { "oprit" },
                &format!("{stage} · {code:?}"),
            )?;
            journal.file.sync_all()?;
            let manifest = if *stage == "trainbytes" && res.is_ok() {
                Some(sha(fs::read(dir.join("predictor/manifest.json"))?))
            } else if *stage == "dataset" {
                Some(sha(fs::read(dir.join("dataset/manifest.json"))?))
            } else {
                None
            };
            let payload = serde_json::to_vec_pretty(
                &serde_json::json!({"id":id,"attempt":n,"kind":kind,"input_sha256":digest,"steps":outcomes,"log_sha256":sha(fs::read(dir.join("log.txt"))?),"manifest_sha256":manifest,"time":now()}),
            )?;
            atomic(&dir.join("receipt.json"), &payload)?;
            receipt = sha(payload);
            res?;
        }
        Ok(())
    })();
    if work.exists() {
        if let Err(e) = fs::remove_dir_all(&work) {
            let _ = tx.send(format!(
                "Verifică directorul temporar {} · {e}",
                work.display()
            ));
        }
    }
    let (state, detail) = match result {
        Ok(_) => ("finalizat", String::new()),
        Err(e) if stop.load(Ordering::Acquire) => ("anulat", format!("{e:#}")),
        Err(e) => ("eșuat", format!("{e:#}")),
    };
    let t = c.transaction()?;
    t.execute(
        "UPDATE runs SET state=?,ended=?,code=?,receipt=?,detail=? WHERE id=? AND n=?",
        params![state, now(), code, receipt, detail, id, n],
    )?;
    event(&t, id, n, state, &detail)?;
    t.commit()?;
    let _ = tx.send(format!("Sarcină {kind} · {state} · {detail}"));
    Ok(())
}
fn valid(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

impl App {
    pub(crate) fn start_job(&mut self, kind: &str, rel: &str, resume: Option<&str>) -> Result<()> {
        ensure!(self.task.is_none(), "Altă operație este în curs");
        let guard = exclusive(&self.home)?;
        let mut c = db(&self.home)?;
        recover(&mut c)?;
        let id = resume.map(String::from).unwrap_or_else(unique);
        ensure!(valid(&id), "ID invalid");
        let t = c.transaction()?;
        let (kind, rel, n): (String, String, u32) = if resume.is_some() {
            t.query_row("SELECT kind,src,last+1 FROM jobs JOIN runs USING(id) WHERE id=? AND n=last AND state IN ('anulat','eșuat','întrerupt')",[&id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).context("Este permisă doar reluarea unei sarcini oprite")?
        } else {
            (kind.into(), rel.into(), 1)
        };
        if kind == "dataset" || kind == "trainbytes" {
            if kind == "trainbytes" {
                ensure!(
                    agent::allowed(&rel)
                        && rel.ends_with(".jsonl")
                        && safe(&self.root, &rel)?.metadata()?.len() <= 5_000_000,
                    "Folosește un JSONL local, max. 5 MB"
                );
            }
            ensure!(safe(&self.root, &rel)?.is_file(), "Sursa lipsește")
        } else {
            ensure!(
                rel.is_empty()
                    && matches!(
                        &*kind,
                        "check" | "build" | "test" | "fmtcheck" | "clippy" | "ci"
                    )
                    && self.root.join("Cargo.toml").is_file(),
                "Alege un proiect Cargo"
            );
        }
        ensure!(
            !self.docs.iter().any(
                |d| d.dirty() && (!matches!(&*kind, "dataset" | "trainbytes") || d.name == rel)
            ),
            "Salvează modificările înainte de pornire"
        );
        if n == 1 {
            t.execute(
                "INSERT INTO jobs(id,kind,src,last) VALUES(?,?,?,?)",
                params![id, kind, rel, n],
            )?;
        } else {
            t.execute("UPDATE jobs SET last=? WHERE id=?", params![n, id])?;
        }
        t.execute(
            "INSERT INTO runs(id,n,started,state) VALUES(?,?,?,'în curs')",
            params![id, n, now()],
        )?;
        event(&t, &id, n, "pornit", &kind)?;
        t.commit()?;
        let (tx, rx) = mpsc::channel();
        self.work.cancel = Arc::new(AtomicBool::new(false));
        let stop = self.work.cancel.clone();
        let root = self.root.clone();
        let home = self.home.clone();
        self.matches.clear();
        self.report(&format!("{kind} · încercarea {n} · {id}"));
        self.show_dock = true;
        self.running_id = id.clone();
        let eco = self.pace.eco || self.ai.busy;
        std::thread::Builder::new()
            .name("argus-job".into())
            .spawn(move || {
                let _guard = guard;
                if let Err(e) = execute(&home, &root, &id, n, &kind, &rel, tx.clone(), stop, eco) {
                    let _ = tx.send(format!("Jurnal indisponibil · {e:#}"));
                }
            })?;
        self.task = Some(rx);
        Ok(())
    }
    pub(crate) fn predictor_plot(&mut self) -> Result<()> {
        let c = db(&self.home)?;
        let id:String=c.query_row("SELECT id FROM jobs JOIN runs USING(id) WHERE kind='trainbytes' ORDER BY started DESC,runs.rowid DESC LIMIT 1",[],|row|row.get(0)).context("Nu există antrenări CPU în proiect")?;
        ensure!(valid(&id), "ID de antrenare nevalid");
        self.watch = Some(forge_watch::Watch::start(
            &self.home,
            &format!("jobs/{id}/progress.jsonl"),
        )?);
        self.console = "forgeplot".into();
        self.show_dock = true;
        Ok(())
    }
    pub(crate) fn job_history(&mut self, offset: usize) -> Result<()> {
        let mut c = db(&self.home)?;
        if let Ok(_lock) = exclusive(&self.home) {
            recover(&mut c)?;
        }
        let mut q=c.prepare("SELECT id,kind,n,state,code FROM runs JOIN jobs USING(id) ORDER BY started DESC,runs.rowid DESC LIMIT 12 OFFSET ?")?;
        let mut items: Vec<_> = q
            .query_map([offset], |r| {
                let (id, kind, n, st, code): (String, String, u32, String, Option<i32>) =
                    (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?);
                Ok((
                    format!(
                        "{kind} · {st} · încercarea {n} · {}  {}",
                        code.map(|v| v.to_string()).unwrap_or_default(),
                        id
                    ),
                    format!("job8:{id}/{n}"),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?;
        if items.len() == 12 {
            items.push(("Mai vechi".into(), format!("jobs8:{}", offset + 12)))
        }
        if offset > 0 {
            items.push((
                "Mai recente".into(),
                format!("jobs8:{}", offset.saturating_sub(12)),
            ))
        }
        if self.task.is_some() {
            items.insert(0, ("Oprește sarcina în curs".into(), "canceljob".into()))
        }
        if items.is_empty() {
            self.report("Nicio sarcină Cargo sau Forge înregistrată");
            self.show_dock = true;
        } else {
            self.menu("Sarcini locale · jurnal și reluare", items)
        }
        Ok(())
    }
    pub(crate) fn job_info(&mut self, s: &str) -> Result<()> {
        let (id, num) = s.split_once('/').context("ID lipsă")?;
        let n = num.parse::<u32>()?;
        ensure!(valid(id), "ID invalid");
        let c = db(&self.home)?;
        let(kind,last,st,digest,receipt,detail):(String,u32,String,String,String,String)=c.query_row("SELECT kind,last,state,digest,receipt,detail FROM jobs JOIN runs USING(id) WHERE id=? AND n=?",params![id,n],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
        let dir = self.home.join("jobs").join(id).join(n.to_string());
        self.report(&format!(
            "{kind} · {st} · {s}\n{} · SHA-256 {digest}\n{detail}",
            dir.display()
        ));
        self.show_dock = true;
        let mut q =
            c.prepare("SELECT ts,state,detail FROM events WHERE id=? AND n=? ORDER BY seq")?;
        for entry in q.query_map(params![id, n], |r| {
            Ok(format!(
                "{} · {} · {}",
                r.get::<_, u64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?
            ))
        })? {
            self.report(&entry?)
        }
        if !receipt.is_empty() {
            let b = fs::read(dir.join("receipt.json"))?;
            ensure!(sha(&b) == receipt, "Dovada a fost modificată");
            let v: serde_json::Value = serde_json::from_slice(&b)?;
            let data = fs::read(dir.join("log.txt"))?;
            ensure!(v["log_sha256"] == sha(&data), "Jurnal modificat");
            if kind == "trainbytes" && st == "finalizat" {
                ensure!(
                    v["manifest_sha256"] == sha(fs::read(dir.join("predictor/manifest.json"))?),
                    "Manifest modificat"
                );
                self.report(&training::verify(&dir)?);
            }
            if kind == "dataset" {
                ensure!(
                    v["manifest_sha256"] == sha(fs::read(dir.join("dataset/manifest.json"))?),
                    "Manifest modificat"
                );
            }
            self.report(&String::from_utf8_lossy(&data));
            self.report(&format!("Jurnal verificat · {st} · {}", dir.display()));
        } else if let Ok(s) = fs::read_to_string(dir.join("log.txt")) {
            self.report("Fragment fără dovadă finală");
            self.report(&s);
        }
        if last == n && matches!(st.as_str(), "anulat" | "eșuat" | "întrerupt") {
            self.menu(
                &format!("{kind} · {st} · {id}"),
                vec![
                    ("Citește jurnalul".into(), "dismiss".into()),
                    (
                        if kind == "trainbytes" {
                            "Reia predictorul de la ultimul checkpoint disponibil".into()
                        } else {
                            "Confirm că am încredere în surse și reiau de la început".into()
                        },
                        format!("replay8:{id}"),
                    ),
                ],
            );
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sqlite_checkpoint_recovery_reuses_one_job() -> Result<()> {
        struct Temp(PathBuf);
        impl Drop for Temp {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let tmp = Temp(std::env::temp_dir().join(unique()));
        let root = tmp.0.join("src");
        let home = tmp.0.join("state");
        let dir = home.join("jobs/a/1");
        directory(&dir)?;
        directory(&root)?;
        let src = root.join("test.jsonl");
        atomic(&src, include_bytes!("../core/tests/predictor.jsonl"))?;
        let stop = Arc::new(AtomicBool::new(false));
        {
            let _guard = exclusive(&home)?;
            assert!(exclusive(&home).is_err());
            let c = db(&home)?;
            let digest = image(&root, &root, "test.jsonl", &stop, false)?;
            c.execute("INSERT INTO jobs(id,kind,src,last,digest) VALUES('a','trainbytes','test.jsonl',1,?)",[digest])?;
            c.execute(
                "INSERT INTO runs(id,n,started,state) VALUES('a',1,0,'în curs')",
                [],
            )?;
            let result = training::train(&src, &dir, "a", &stop, |s| {
                event(&c, "a", 1, "Forge", s)?;
                if s.starts_with("Checkpoint 32 ") {
                    stop.store(true, Ordering::Release)
                }
                Ok(())
            });
            assert!(result.is_err() && stop.load(Ordering::Acquire));
            // Simulate process death before the running record was closed.
        }
        let _guard = exclusive(&home)?;
        let mut c = db(&home)?;
        recover(&mut c)?;
        recover(&mut c)?;
        c.execute("UPDATE jobs SET last=2 WHERE id='a'", [])?;
        c.execute(
            "INSERT INTO runs(id,n,started,state) VALUES('a',2,1,'în curs')",
            [],
        )?;
        let (tx, rx) = mpsc::channel();
        stop.store(false, Ordering::Release);
        execute(
            &home,
            &root,
            "a",
            2,
            "trainbytes",
            "test.jsonl",
            tx,
            stop,
            true,
        )?;
        let log = rx.iter().collect::<Vec<_>>().join("\n");
        assert!(log.contains("finalizat"), "{log}");
        let query = |s: &str| c.query_row(s, [], |r| r.get::<_, usize>(0));
        assert_eq!(query("SELECT count(*) FROM jobs")?, 1);
        assert_eq!(
            query("SELECT count(*) FROM events WHERE state='întrerupt'")?,
            1
        );
        assert_eq!(
            query("SELECT count(*) FROM runs WHERE state='finalizat' AND receipt<>''")?,
            1
        );
        let data: serde_json::Value =
            serde_json::from_slice(&fs::read(home.join("jobs/a/2/predictor/manifest.json"))?)?;
        assert_eq!(data["resumed_at"], 32);
        assert_eq!(data["steps"], 256);
        Ok(())
    }
    #[test]
    fn stale_is_marked_once() -> Result<()> {
        let path = std::env::temp_dir().join(unique());
        directory(&path)?;
        let mut c = db(&path)?;
        c.execute(
            "INSERT INTO runs(id,n,started,state) VALUES('a',1,0,'în curs')",
            [],
        )?;
        recover(&mut c)?;
        recover(&mut c)?;
        let state: String = c.query_row("SELECT state FROM runs", [], |r| r.get(0))?;
        assert_eq!(state, "întrerupt");
        let n: u64 = c.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
        assert_eq!(n, 1);
        let lock = exclusive(&path)?;
        assert!(exclusive(&path).is_err());
        drop(lock);
        drop(c);
        fs::remove_dir_all(path)?;
        Ok(())
    }
}

impl App {
    pub fn job_answers(&mut self) -> Result<()> {
        if self
            .state
            .chats
            .iter()
            .all(|c| c.awaiting_checks.is_empty())
        {
            return Ok(());
        }
        let mut c = db(&self.home)?;
        if let Ok(_lock) = exclusive(&self.home) {
            recover(&mut c)?;
        }
        let mut changed = false;
        for chat in &mut self.state.chats {
            let mut done = vec![];
            for id in &chat.awaiting_checks {
                if !valid(id) {
                    continue;
                }
                let row=c.query_row("SELECT kind, state, code, digest, receipt FROM jobs JOIN runs USING(id) WHERE id=? AND n=1 AND ended IS NOT NULL",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,Option<i32>>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)));
                if let Ok((kind, status, exit, hash, proof)) = row {
                    let result=format!("Cargo {kind} · {status} · cod {} · ID {id}\nSHA-256 surse {hash}\nDovadă {}",exit.map(|n|n.to_string()).unwrap_or("indisponibil".into()),if proof.is_empty(){"indisponibilă"}else{&proof});
                    chat.log.push(("Instrument".into(), result));
                    done.push(id.clone());
                    changed = true;
                }
            }
            chat.awaiting_checks.retain(|id| !done.contains(id));
        }
        if changed {
            self.persist()?;
        }
        Ok(())
    }
}

// A receipt is tied to both the tree copied from disk and the ordered, exact proposals.
#[derive(Clone, serde::Serialize, serde::Deserialize, Debug)]
pub(crate) struct Receipt {
    pub id: String,
    pub actor: String,
    pub start: u64,
    pub elapsed_ms: u64,
    pub base: String,
    pub candidate: String,
    pub patch: String,
    pub stages: Vec<(String, Option<i32>)>,
    pub ok: bool,
    pub report: String,
    pub log_hash: String,
}
pub(crate) fn patch_id(changes: &[Change]) -> Result<String> {
    Ok(sha(serde_json::to_vec(changes)?))
}
impl Receipt {
    pub(crate) fn check(&self, root: &Path, changes: &[Change]) -> Result<()> {
        ensure!(
            self.ok
                && self.patch == patch_id(changes)?
                && self.base == fingerprint(root, &AtomicBool::new(false))?,
            "Verificare expirată. Sursele sau lotul s-au schimbat. Rulează din nou testele."
        );
        Ok(())
    }
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
pub(crate) fn verify_wave(
    root: &Path,
    store: &Path,
    actor: String,
    changes: Vec<Change>,
    stop: &AtomicBool,
    eco: bool,
    native: bool,
    joint: bool,
) -> Result<Receipt> {
    let id = unique();
    let dir = store.join(&id);
    directory(&dir)?;
    let work = dir.join("scratch");
    fs::create_dir(&work)?;
    let _scratch = Scratch(work.clone());
    let work = work.canonicalize()?;
    let project = work.join("project");
    fs::create_dir(&project)?;
    let log_file = dir.join("cargo.log");
    let mut journal = Journal {
        tx: mpsc::channel().0,
        file: fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&log_file)?,
        count: 0,
        code: None,
    };
    let mut r = Receipt {
        id,
        actor,
        start: now(),
        elapsed_ms: 0,
        base: String::new(),
        candidate: String::new(),
        patch: patch_id(&changes)?,
        stages: vec![],
        ok: false,
        report: String::new(),
        log_hash: String::new(),
    };
    let started = Instant::now();
    let outcome = (|| -> Result<()> {
        r.base = if native {
            image(root, &project, "", stop, true)?
        } else {
            snapshot(root, &project, "", stop)?
        };
        let evaluator = if native {
            let validator = team::contracts::Evaluator::load(&project, &changes, joint)?;
            journal.line("Starea inițială")?;
            for line in validator.run(&project, stop)? {
                journal.line(&line)?;
            }
            Some(validator)
        } else {
            None
        };
        let mut paths = BTreeSet::new();
        for c in &changes {
            check(stop)?;
            ensure!(
                agent::allowed(&c.path) && paths.insert(c.path.clone()),
                "Conflict sau cale nepermisă · {}",
                c.path
            );
            let dest = safe(&project, &c.path)?;
            ensure!(
                disk(&dest)? == c.before,
                "Sursa s-a schimbat sau lipsește din copia de test · {}",
                c.path
            );
            fs::create_dir_all(dest.parent().context("Cale fără director")?)?;
            atomic(
                &dest,
                c.after.as_ref().context("Ștergere refuzată")?.as_bytes(),
            )?;
            ensure!(list(&project).contains(&c.path), "Fișier exclus din test");
        }
        r.candidate = fingerprint(&project, stop)?;
        if let Some(v) = evaluator {
            journal.line("Propunere · analiză nativă, fără rularea proiectului")?;
            let result = v.run(&project, stop)?;
            ensure!(!result.is_empty(), "Nicio regulă aplicabilă acestei ramuri");
            let ok = result.iter().all(|s| s.starts_with("OK"));
            for line in result {
                journal.line(&line)?
            }
            r.stages.push((
                "ARGUS · analiză sintactică și reguli locale".into(),
                Some(if ok { 0 } else { 1 }),
            ));
            ensure!(ok, "Reguli neîndeplinite");
        } else {
            let chain = Toolchain::new(&work)?;
            for cmd in ["check", "test"] {
                journal.code = None;
                let result = chain.run(&work, cmd, stop, &mut journal, eco);
                r.stages.push((format!("cargo {cmd} --workspace --locked --offline --message-format=short --color never"),journal.code));
                result?;
                ensure!(
                    r.candidate == fingerprint(&project, stop)?,
                    "Verificarea a modificat sursele. Rezultat invalid."
                );
            }
        }
        ensure!(
            fingerprint(root, stop)? == r.base,
            "Sursele de lucru s-au schimbat în timpul testelor."
        );
        Ok(())
    })();
    r.ok = outcome.is_ok();
    if let Err(e) = &outcome {
        journal.line(&format!("{e:#}"))?
    }
    journal.file.sync_all()?;
    let log = fs::read_to_string(&log_file)?;
    r.log_hash = sha(&log);
    r.report = log
        .chars()
        .rev()
        .take(2400)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    r.elapsed_ms = started.elapsed().as_millis() as u64;
    atomic(&dir.join("receipt.json"), &serde_json::to_vec_pretty(&r)?)?;
    // Infrastructure failures cannot sensibly be repaired by rewriting user files.
    if r.stages
        .last()
        .is_none_or(|(_, code)| code.is_none() || *code == Some(0))
    {
        outcome?
    }
    Ok(r)
}
