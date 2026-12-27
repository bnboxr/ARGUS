//! What to do when a part of ARGUS fails. The cause comes from the error and
//! from measured facts, never from a model. The evidence is kept first, then a
//! limited number of repairs follow, and a part counts as repaired only after
//! it works again. Otherwise it stays off and the rest keeps working.
use super::*;
use std::collections::BTreeMap;
/// Attempts before a part stays off.
const TRIES: u32 = 3;
/// A quiet period after which the attempts are counted from zero.
const CALM: Duration = Duration::from_secs(600);
const WAIT: Duration = Duration::from_secs(45);
const KEPT: usize = 20;
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize)]
pub enum Nature {
    /// Another attempt may work.
    Passing,
    /// Only a change helps.
    Lasting,
    Unknown,
}
#[derive(Clone, Debug)]
pub struct Finding {
    pub nature: Nature,
    pub cause: &'static str,
    /// How sure the cause is, and what would settle it.
    pub sure: &'static str,
    pub advice: &'static str,
    pub action: &'static str,
}
/// Facts measured when the error came.
#[derive(Clone, Copy, serde::Serialize)]
pub struct Facts {
    pub disk_mb: u64,
    pub memory_mb: u64,
}
impl Facts {
    fn now(home: &Path) -> Self {
        Self { disk_mb: hardware::disk(home).map_or(u64::MAX, |b| b / hardware::MIB), memory_mb: hardware::available().1 / hardware::MIB }
    }
}
pub fn diagnose(e: &anyhow::Error, facts: Facts) -> Finding {
    let text = format!("{e:#}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| text.contains(w));
    let find = |nature, cause, sure, advice, action| Finding { nature, cause, sure, advice, action };
    use std::io::ErrorKind as K;
    use Nature::{Lasting, Passing, Unknown};
    let io = e.chain().find_map(|c| c.downcast_ref::<std::io::Error>());
    let kind = io.map(std::io::Error::kind);
    let code = io.and_then(std::io::Error::raw_os_error);
    if code == Some(libc::ENOSPC) || code == Some(libc::EDQUOT) || has(&["no space left", "disk is full", "disk quota"]) {
        return find(Lasting, "discul este plin", "sigur: sistemul a refuzat scrierea", "Eliberează spațiu. Fișierele tale de până acum sunt întregi.", "resources");
    }
    if code == Some(libc::ENOMEM) || has(&["cannot allocate", "out of memory", "nu este suficientă memorie"]) {
        return find(Lasting, "nu ajunge memoria", "sigur: sistemul a refuzat memoria", "Închide alte programe sau alege un model mai mic.", "side:model");
    }
    if e.chain().any(|c| matches!(c.downcast_ref::<rusqlite::Error>(), Some(rusqlite::Error::SqliteFailure(f, _)) if matches!(f.code, rusqlite::ErrorCode::DatabaseCorrupt | rusqlite::ErrorCode::NotADatabase))) || has(&["malformed", "not a database"]) {
        return find(Passing, "o bază de date locală este stricată", "sigur: verificarea bazei a eșuat", "Se poate reface din fișierele proiectului.", "health");
    }
    if has(&["database is locked", "database is busy"]) {
        return find(Passing, "baza de date este folosită de alt program", "sigur: baza a răspuns „ocupat”", "Se încearcă din nou.", "health");
    }
    if matches!(kind, Some(K::PermissionDenied | K::ReadOnlyFilesystem)) || has(&["permission denied", "operation not permitted", "read-only file system"]) {
        return find(Lasting, "lipsește dreptul de acces", "sigur: sistemul a refuzat accesul", "Verifică proprietarul fișierului sau regulile pentru comenzi.", "rules");
    }
    if has(&["401", "403", "unauthorized", "forbidden", "autentificare", "authentication", "permission denied (publickey"]) {
        return find(Lasting, "serverul nu a acceptat contul sau cheia", "probabil: după răspunsul serverului", "Verifică numele, cheia sau parola pentru acel server.", "health");
    }
    if has(&["nu este instalat", "instalează unul"]) || (kind == Some(K::NotFound) && has(&["nu a pornit"])) {
        return find(Lasting, "programul necesar nu este instalat", "sigur: nu a fost găsit pe disc", "Instalează-l, apoi încearcă din nou.", "health");
    }
    if has(&["sha-256", "hash diferit", "sumă de control", "checksum"]) {
        return find(Passing, "fișierul primit nu este cel așteptat", "sigur: amprenta nu se potrivește", "Se descarcă din nou. Dacă se repetă, sursa a fost schimbată.", "health");
    }
    if matches!(kind, Some(K::ConnectionRefused | K::ConnectionReset | K::ConnectionAborted | K::TimedOut | K::BrokenPipe | K::HostUnreachable | K::NetworkUnreachable | K::NetworkDown | K::Interrupted | K::UnexpectedEof | K::WouldBlock))
        || has(&["timed out", "timeout", "expirat", "connection reset", "connection refused", "temporary failure", "name resolution", "dns", "502", "503", "504", "429", "nu a răspuns", "nu răspunde", "s-a oprit", "s-a întrerupt", "deconectat", "conexiune închisă"])
    {
        return find(Passing, "o conexiune sau un program local s-a oprit", "probabil: nu se știe dacă a căzut programul sau legătura", "Se încearcă din nou, de cel mult trei ori.", "health");
    }
    if has(&["sursa s-a schimbat", "sursă schimbată", "revizia", "modificări nesalvate sau externe"]) {
        return find(Lasting, "fișierul s-a schimbat între timp", "sigur: amprenta sursei este alta", "Reia cererea pe varianta actuală.", "health");
    }
    if facts.memory_mb < 400 {
        return find(Unknown, "poate memoria: aproape toată este ocupată", "nesigur: eroarea nu spune acest lucru, măsurătoarea îl sugerează", "Închide alte programe și încearcă din nou.", "resources");
    }
    if facts.disk_mb < 200 {
        return find(Unknown, "poate discul: este aproape plin", "nesigur: eroarea nu spune acest lucru, măsurătoarea îl sugerează", "Eliberează spațiu și încearcă din nou.", "resources");
    }
    find(Unknown, "cauză necunoscută", "nu am destule dovezi ca să o numesc", "Raportul defectului păstrează mesajul și ultimele evenimente.", "defects")
}
#[derive(PartialEq, Clone, Copy)]
enum Step {
    Due(Instant),
    /// Waits for the proof that the part works.
    Proving(Instant),
    Works(Instant),
    /// Off until the owner starts it again.
    Off,
}
struct Case {
    tries: u32,
    step: Step,
    report: PathBuf,
}
#[derive(Default)]
pub struct Doctor {
    cases: BTreeMap<String, Case>,
}
impl Doctor {
    pub fn off(&self) -> Vec<String> {
        self.cases.iter().filter(|(_, c)| c.step == Step::Off).map(|(k, _)| visible(k)).collect()
    }
}
/// Longer after every failure, with a small difference between parts.
fn pause(tries: u32, seed: u64) -> Duration {
    Duration::from_millis((500 << tries.min(6)) + seed % 400)
}
fn visible(part: &str) -> String {
    match part.split_once(':').unwrap_or((part, "")) {
        ("language", n) => format!("Serviciul de limbaj {n}"),
        ("mcp", n) => format!("Serverul MCP {n}"),
        ("sense", _) => "Căutarea după sens".into(),
        ("index", _) => "Indexul proiectului".into(),
        _ => part.into(),
    }
}
/// Sets a broken local database aside. It is built again from the project.
fn aside(home: &Path, name: &str) -> Result<()> {
    for suffix in ["", "-journal", "-wal", "-shm"] {
        let p = safe(home, &format!("{name}{suffix}"))?;
        if p.exists() {
            fs::rename(&p, home.join(format!("{name}{suffix}.stricat")))?;
        }
    }
    Ok(())
}
impl App {
    /// Keeps what is known about a defect before anything is started again.
    fn evidence(&self, part: &str, e: &anyhow::Error, f: &Finding, facts: Facts) -> Result<PathBuf> {
        let dir = self.home.join("defecte");
        directory(&dir)?;
        let mut text = format!("{e:#}").replace(&std::env::var("HOME").unwrap_or_else(|_| "\0".into()), "~");
        if forge_dataset::secret(&serde_json::Value::String(text.clone())) {
            text = "[mesaj ascuns: poate conține un secret]".into();
        }
        let events = audit::events(&self.home).unwrap_or_default();
        let good = events.iter().rev().find(|x| x.action == "reparat" || x.action == "save" || x.action == "approval").map(|x| x.n);
        let recent = events.iter().rev().take(12).map(|x| serde_json::json!({"n": x.n, "time": x.time, "action": x.action, "actor": x.actor, "trace": x.trace})).collect::<Vec<_>>();
        let path = dir.join(format!("{}.json", unique()));
        let all = serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"), "time": now(), "part": part, "error": text.chars().take(4000).collect::<String>(),
            "cause": f.cause, "nature": f.nature, "sure": f.sure, "facts": facts,
            "last_good_event": good, "events": recent, "unsaved": self.docs.iter().filter(|d| d.dirty()).map(|d| &d.name).collect::<Vec<_>>(),
            "branch": self.branch, "model": self.ai.active,
        });
        atomic(&path, &serde_json::to_vec_pretty(&all)?)?;
        let mut old = fs::read_dir(&dir)?.flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect::<Vec<_>>();
        old.sort();
        for (_, p) in old.iter().take(old.len().saturating_sub(KEPT)) {
            let _ = fs::remove_file(p);
        }
        Ok(path)
    }
    /// The cause of an error, in words for the person.
    pub(crate) fn explain(&self, e: &anyhow::Error) -> Option<String> {
        let f = diagnose(e, Facts::now(&self.home));
        (f.nature != Nature::Unknown || f.action == "resources").then(|| format!("Cauza · {} ({}). {}", f.cause, f.sure, f.advice))
    }
    /// A part stopped working. Plans its repair, or leaves it off.
    pub(crate) fn heal(&mut self, part: &str, e: &anyhow::Error) {
        let facts = Facts::now(&self.home);
        let f = diagnose(e, facts);
        let report = self.evidence(part, e, &f, facts).unwrap_or_default();
        let tries = match self.doctor.cases.get(part) {
            Some(Case { step: Step::Works(t), .. }) if t.elapsed() > CALM => 0,
            Some(c) => c.tries,
            None => 0,
        };
        let name = visible(part);
        let off = f.nature == Nature::Lasting || tries >= TRIES;
        let step = if off { Step::Off } else { Step::Due(Instant::now() + pause(tries, hardware::now())) };
        self.doctor.cases.insert(part.into(), Case { tries, step, report });
        let _ = audit::during("ARGUS", &format!("defect {part}"), "reparare fără schimbarea fișierelor tale", || audit::tell(&self.home, "defect", part, &format!("{name} · {} · {}", f.cause, f.sure)));
        self.report(&if off {
            format!("{name} rămâne oprit · {}. {} Restul programului funcționează. Repornire și detalii: „Defecte”", f.cause, f.advice)
        } else {
            format!("{name} s-a oprit · {}. Îl repornesc, încercarea {} din {TRIES}", f.cause, tries + 1)
        });
        self.show_dock |= off;
    }
    fn repair(&mut self, part: &str) -> Result<()> {
        match part.split_once(':').unwrap_or((part, "")) {
            ("language", name) => self.language_command("start", name),
            ("mcp", name) => {
                self.mcp.running.remove(name);
                self.mcp_again(name)
            }
            ("sense", _) => {
                aside(&self.home, "sense-v1.sqlite3")?;
                self.sense = None;
                self.sense_open();
                Ok(())
            }
            ("index", _) => {
                aside(&self.home, "context-v1.sqlite3")?;
                self.index_panel("")
            }
            _ => bail!("Parte necunoscută"),
        }
    }
    /// `None` while it cannot be told yet.
    fn proven(&self, part: &str) -> Option<bool> {
        match part.split_once(':').unwrap_or((part, "")) {
            ("language", _) => match (self.lang.connected(), self.lang.ready) {
                (true, true) => Some(true),
                (true, false) => None,
                _ => Some(false),
            },
            ("mcp", name) => match (self.mcp.running.contains_key(name), self.mcp.starting.iter().any(|s| s.0 == name)) {
                (true, _) => Some(true),
                (_, true) => None,
                _ => Some(false),
            },
            ("sense", _) => self.sense.as_ref().and_then(|s| if s.failed().is_some() { Some(false) } else { s.ready().then_some(true) }),
            ("index", _) => match (self.indexing.is_some(), context_index::pieces(&self.home)) {
                (true, _) => None,
                (_, r) => Some(r.is_ok()),
            },
            _ => Some(false),
        }
    }
    pub(crate) fn doctor_tick(&mut self) -> Result<bool> {
        let mut changed = false;
        if let Some(e) = self.sense.as_ref().and_then(sense::Sense::failed) {
            if !matches!(self.doctor.cases.get("sense").map(|c| c.step), Some(Step::Off | Step::Due(_))) {
                self.heal("sense", &e);
                changed = true;
            }
        }
        let due = self.doctor.cases.iter().map(|(k, c)| (k.clone(), c.step)).collect::<Vec<_>>();
        for (part, step) in due {
            match step {
                Step::Due(at) if Instant::now() >= at => {
                    let c = self.doctor.cases.get_mut(&part).unwrap();
                    c.tries += 1;
                    c.step = Step::Proving(Instant::now());
                    if let Err(e) = self.repair(&part) {
                        self.heal(&part, &e);
                    }
                    changed = true;
                }
                Step::Proving(since) => {
                    let proof = self.proven(&part);
                    if proof == Some(true) {
                        self.doctor.cases.get_mut(&part).unwrap().step = Step::Works(Instant::now());
                        audit::during("ARGUS", &format!("defect {part}"), "reparare fără schimbarea fișierelor tale", || log(&self.home, "reparat", &part))?;
                        self.report(&format!("{} funcționează din nou, verificat", visible(&part)));
                        changed = true;
                    } else if proof == Some(false) || since.elapsed() > WAIT {
                        // The part itself usually reports the error first.
                        self.heal(&part, &anyhow::anyhow!("nu a răspuns după repornire"));
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        Ok(changed)
    }
    pub(crate) fn defects(&mut self, arg: &str) -> Result<()> {
        if let Some(part) = arg.strip_prefix("again:") {
            let c = self.doctor.cases.get_mut(part).context("Defectul nu mai există")?;
            c.tries = 0;
            c.step = Step::Due(Instant::now());
            return Ok(());
        }
        if let Some(name) = arg.strip_prefix("see:") {
            ensure!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.'), "Nume invalid");
            let text = fs::read_to_string(self.home.join("defecte").join(name))?;
            self.report(&text);
            self.show_dock = true;
            return Ok(());
        }
        let mut items = vec![];
        for (part, c) in &self.doctor.cases {
            let file = c.report.file_name().unwrap_or_default().to_string_lossy();
            let state = match c.step {
                Step::Off => "oprit",
                Step::Works(_) => "reparat și verificat",
                _ => "se repornește",
            };
            if c.step == Step::Off {
                items.push((format!("Repornește · {}", visible(part)), format!("defects:again:{part}")));
            }
            items.push((format!("{} · {state} · vezi dovezile", visible(part)), format!("defects:see:{file}")));
        }
        let mut old = fs::read_dir(self.home.join("defecte")).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>();
        old.sort();
        old.reverse();
        items.extend(old.into_iter().take(KEPT).map(|n| {
            let v: serde_json::Value = fs::read(self.home.join("defecte").join(&n)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
            let what = |k: &str| v[k].as_str().unwrap_or("?").to_owned();
            (format!("{} · {} · {}", audit::utc(v["time"].as_u64().unwrap_or(0)), visible(&what("part")), what("cause")), format!("defects:see:{n}"))
        }));
        if items.is_empty() {
            items.push(("Niciun defect înregistrat".into(), "dismiss".into()));
        }
        self.menu("Defecte · cauză, dovezi și repornire", items);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const FINE: Facts = Facts { disk_mb: 90_000, memory_mb: 8_000 };
    #[test]
    fn causes_come_from_evidence() {
        let io = |c: i32| anyhow::Error::from(std::io::Error::from_raw_os_error(c)).context("Salvare");
        let n = |e: &anyhow::Error, f| (diagnose(e, f).nature, diagnose(e, f).cause);
        assert_eq!(n(&io(libc::ENOSPC), FINE), (Nature::Lasting, "discul este plin"));
        assert_eq!(n(&io(libc::ECONNREFUSED), FINE).0, Nature::Passing);
        assert_eq!(n(&io(libc::EACCES), FINE).1, "lipsește dreptul de acces");
        assert_eq!(n(&anyhow::anyhow!("HTTP 503"), FINE).0, Nature::Passing);
        assert_eq!(n(&anyhow::anyhow!("HTTP 401"), FINE).0, Nature::Lasting);
        // Without evidence the cause is not invented.
        let odd = anyhow::anyhow!("ceva ciudat");
        assert_eq!(n(&odd, FINE), (Nature::Unknown, "cauză necunoscută"));
        let low = diagnose(&odd, Facts { memory_mb: 100, ..FINE });
        assert!(low.nature == Nature::Unknown && low.sure.starts_with("nesigur"));
        assert!(pause(3, 0) > pause(1, 399) && pause(60, 0) < Duration::from_secs(60));
    }
    fn app(name: &str) -> Result<(PathBuf, App)> {
        let dir = std::env::temp_dir().join(format!("argus-{name}-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home, &root.join(".argus")] {
            directory(d)?;
        }
        let mut app = App::new(root, true, true)?;
        app.home = home;
        Ok((dir, app))
    }
    fn wait(app: &mut App, end: impl Fn(&App) -> bool) -> Result<()> {
        let start = Instant::now();
        while !end(app) {
            ensure!(start.elapsed() < Duration::from_secs(40), "{:?}", app.output);
            app.mcp_poll()?;
            app.poll_index()?;
            app.doctor_tick()?;
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
    #[test]
    fn a_broken_index_is_built_again_and_checked() -> Result<()> {
        let (dir, mut app) = app("doctor-index")?;
        atomic(&app.root.join("a.rs"), b"fn cauta_drumul() {}\n")?;
        atomic(&app.home.join("context-v1.sqlite3"), &[7; 9000])?;
        let e = context_index::pieces(&app.home).unwrap_err();
        app.heal("index", &e);
        assert!(app.output.last().unwrap().contains("bază de date"));
        wait(&mut app, |a| a.output.iter().any(|l| l.contains("funcționează din nou, verificat")))?;
        assert_eq!(context_index::pieces(&app.home)?.len(), 1);
        assert!(app.home.join("context-v1.sqlite3.stricat").is_file());
        let report = fs::read_dir(app.home.join("defecte"))?.next().unwrap()?.path();
        let v: serde_json::Value = serde_json::from_slice(&fs::read(report)?)?;
        assert!(v["part"] == "index" && v["nature"] == "Passing" && v["facts"]["disk_mb"].as_u64() > Some(0));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn repairs_end_after_three_attempts_and_the_owner_can_start_again() -> Result<()> {
        let (dir, mut app) = app("doctor-mcp")?;
        atomic(&app.root.join("server.sh"), b"echo x >> porniri; exit 1\n")?;
        atomic(&app.root.join(".argus/mcp.json"), br#"{"mcpServers":{"rau":{"command":"sh","args":["server.sh"]}}}"#)?;
        app.mcp_action("start:rau")?;
        let off = |a: &App| a.doctor.cases.get("mcp:rau").is_some_and(|c| c.step == Step::Off);
        wait(&mut app, off)?;
        let mark = app.root.join("porniri");
        let starts = || fs::read_to_string(&mark).map_or(0, |t| t.lines().count());
        assert_eq!(starts(), 1 + TRIES as usize);
        for _ in 0..50 {
            app.doctor_tick()?;
        }
        assert_eq!(starts(), 1 + TRIES as usize);
        // The server is fixed. One command brings it back.
        atomic(&app.root.join("server.sh"), mcp::tests::SCRIPT.as_bytes())?;
        app.defects("again:mcp:rau")?;
        wait(&mut app, |a| a.mcp.running.contains_key("rau") && a.output.iter().any(|l| l.contains("verificat")))?;
        audit::verify(&app.home)?;
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
