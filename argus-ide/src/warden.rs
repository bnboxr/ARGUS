//! The guard: a second process that watches the first one. It reads the
//! activity log and the process list by itself, seals the log with a key that
//! the window never holds in memory, and can stop everything when the window
//! no longer answers. It protects against agents, mistakes and crashes. A
//! program started by the owner with the same rights could still replace it.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::{fs::OpenOptionsExt, process::CommandExt};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
const LOST: &str = "fereastra s-a închis neașteptat";
const SILENT: Duration = Duration::from_secs(20);
fn mac(key: &[u8], text: &str) -> String {
    let pad = |b: u8| (0..64).map(|i| key.get(i).copied().unwrap_or(0) ^ b).collect::<Vec<_>>();
    let inner = Sha256::new().chain_update(pad(0x36)).chain_update(text).finalize();
    Sha256::new().chain_update(pad(0x5c)).chain_update(inner).finalize().iter().map(|b| format!("{b:02x}")).collect()
}
/// Made once, by the guard. Only the owner of the account can read it.
fn key(base: &Path) -> Result<Vec<u8>> {
    let path = base.join("guard.key");
    if !path.exists() {
        let mut bytes = [0u8; 32];
        fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let made = fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(&path);
        if let Ok(mut f) = made {
            f.write_all(&bytes)?;
            f.sync_all()?;
        }
    }
    let k = fs::read(&path)?;
    ensure!(k.len() == 32, "Cheia paznicului este incompletă");
    Ok(k)
}
#[derive(Serialize, Deserialize, Default)]
struct Seal {
    n: u64,
    digest: String,
    time: u64,
    what: String,
    prev: String,
    mac: String,
}
impl Seal {
    fn text(&self) -> String {
        format!("{}\0{}\0{}\0{}\0{}", self.n, self.digest, self.time, self.what, self.prev)
    }
}
fn seals(home: &Path) -> Result<Vec<Seal>> {
    let text = fs::read_to_string(home.join("seals.jsonl")).unwrap_or_default();
    text.lines().enumerate().map(|(i, l)| serde_json::from_str(l).with_context(|| format!("Sigiliul {} nu se poate citi", i + 1))).collect()
}
/// Checks every seal, and that the log still holds what was sealed.
pub fn verify(base: &Path, home: &Path) -> Result<String> {
    let list = seals(home)?;
    if list.is_empty() {
        return Ok("Paznicul nu a sigilat încă nimic".into());
    }
    let k = key(base)?;
    let mut lines = BTreeMap::new();
    for l in fs::read_to_string(home.join("events.jsonl")).unwrap_or_default().lines() {
        if let Some(n) = serde_json::from_str::<serde_json::Value>(l).ok().and_then(|v| v["n"].as_u64()) {
            lines.insert(n, sha(l));
        }
    }
    let mut prev = String::new();
    for (i, s) in list.iter().enumerate() {
        ensure!(s.prev == prev && s.mac == mac(&k, &s.text()), "Sigiliul {} a fost schimbat", i + 1);
        ensure!(s.digest.is_empty() || lines.get(&s.n) == Some(&s.digest), "Evenimentul {} nu mai este cel sigilat", s.n);
        prev = s.mac.clone();
    }
    Ok(format!("Sigilii intacte · {}", counted(list.len(), "sigiliu", "sigilii")))
}
/// Processes started, directly or not, by this one.
pub(crate) fn descendants(pid: i32) -> Vec<(i32, u64)> {
    let mut all = vec![];
    for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(id) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        let Ok(stat) = fs::read_to_string(e.path().join("stat")) else { continue };
        // The name may hold spaces and parentheses, so fields count from its end.
        let Some((_, rest)) = stat.rsplit_once(") ") else { continue };
        let f = rest.split(' ').collect::<Vec<_>>();
        let parent = f.get(1).and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
        let pages = f.get(21).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        all.push((id, parent, pages * 4096));
    }
    let mut known = BTreeSet::from([pid]);
    let mut out = vec![];
    loop {
        let more = all.iter().filter(|p| known.contains(&p.1) && !known.contains(&p.0)).copied().collect::<Vec<_>>();
        if more.is_empty() {
            return out;
        }
        for (id, _, size) in more {
            known.insert(id);
            out.push((id, size));
        }
    }
}
pub(crate) fn memory(pid: i32) -> u64 {
    let text = fs::read_to_string(format!("/proc/{pid}/statm")).unwrap_or_default();
    text.split(' ').nth(1).and_then(|n| n.parse::<u64>().ok()).unwrap_or(0) * 4096
}
struct Guard {
    base: PathBuf,
    home: PathBuf,
    key: Vec<u8>,
    parent: i32,
    prev: String,
    /// Place, number and digest of the last event that was read.
    at: u64,
    last: (u64, String),
    seen: BTreeSet<String>,
}
impl Guard {
    fn seal(&mut self, what: &str) -> Result<()> {
        let mut s = Seal { n: self.last.0, digest: self.last.1.clone(), time: now(), what: what.into(), prev: self.prev.clone(), mac: String::new() };
        s.mac = mac(&self.key, &s.text());
        let mut f = fs::OpenOptions::new().create(true).append(true).mode(0o600).open(self.home.join("seals.jsonl"))?;
        writeln!(f, "{}", serde_json::to_string(&s)?)?;
        self.prev = s.mac;
        Ok(())
    }
    /// Reads the new events. An error means that the log was changed.
    fn read(&mut self) -> Result<bool> {
        let Ok(mut f) = fs::File::open(self.home.join("events.jsonl")) else {
            ensure!(self.at == 0, "jurnalul de activitate a dispărut");
            return Ok(false);
        };
        let size = f.metadata()?.len();
        ensure!(size >= self.at, "jurnalul de activitate a fost scurtat");
        if size == self.at {
            return Ok(false);
        }
        f.seek(SeekFrom::Start(self.at))?;
        let mut text = String::new();
        f.take(8 << 20).read_to_string(&mut text)?;
        let Some(end) = text.rfind('\n') else { return Ok(false) };
        for l in text[..end].lines() {
            let v: serde_json::Value = serde_json::from_str(l).unwrap_or_default();
            // Events from before 9.4 have no links.
            if let Some(prev) = v["prev"].as_str() {
                ensure!(self.last.1.is_empty() || prev == self.last.1, "jurnalul de activitate a fost modificat");
                self.last = (v["n"].as_u64().unwrap_or(0), sha(l));
            } else {
                ensure!(self.last.1.is_empty() && v["action"].is_string(), "jurnalul de activitate a fost modificat");
            }
        }
        self.at += end as u64 + 1;
        Ok(true)
    }
    /// What the system says is running, not what a model says it did.
    fn programs(&mut self) -> Result<Option<String>> {
        let own = std::process::id() as i32;
        let list = descendants(self.parent).into_iter().filter(|p| p.0 != own).collect::<Vec<_>>();
        let mut fresh = vec![];
        for (id, _) in &list {
            if let Ok(exe) = fs::read_link(format!("/proc/{id}/exe")) {
                let exe = exe.display().to_string();
                if self.seen.len() < 500 && self.seen.insert(exe.clone()) {
                    fresh.push(exe);
                }
            }
        }
        if !fresh.is_empty() {
            self.seal(&format!("program {}", fresh.join(", ")))?;
        }
        Ok((list.len() > 600).then(|| format!("programele pornite de ARGUS s-au înmulțit la {}", list.len())))
    }
    fn stop(&self, all: bool) {
        let own = std::process::id() as i32;
        for (id, _) in descendants(self.parent).into_iter().filter(|p| p.0 != own) {
            unsafe { libc::kill(id, libc::SIGKILL) };
        }
        if all {
            unsafe { libc::kill(self.parent, libc::SIGKILL) };
        }
    }
    fn asked(&self) -> Option<std::time::SystemTime> {
        fs::metadata(self.base.join("stop")).and_then(|m| m.modified()).ok()
    }
}
/// The other side of the pipe. Runs until the window ends.
pub fn watch(home: &Path) -> Result<()> {
    let base = home.parent().context("Stare invalidă")?.to_owned();
    let key = key(&base)?;
    let say = |s: &str| {
        println!("{s}");
        let _ = std::io::stdout().flush();
    };
    let earlier = verify(&base, home);
    let prev = seals(home).ok().and_then(|mut l| l.pop()).map(|s| s.mac).unwrap_or_default();
    let mut g = Guard { base, home: home.into(), key, parent: unsafe { libc::getppid() }, prev, at: 0, last: Default::default(), seen: Default::default() };
    if let Err(e) = earlier.and_then(|_| g.read().map(|_| String::new())) {
        say(&format!("alarma {e}"));
    }
    g.seal("pornire")?;
    let since = g.asked();
    say("gata");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(std::io::stdin()).lines().map_while(std::result::Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    let (mut heard, mut slow, mut polite, mut turn) = (Instant::now(), false, false, 0u32);
    let mut stopped: Option<(Option<std::time::SystemTime>, Instant)> = None;
    let mut alarm = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(l) if l == "pa" => polite = true,
            Ok(_) => heard = Instant::now(),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = g.read();
                return g.seal(if polite { "închidere" } else { LOST });
            }
        }
        turn += 1;
        if !alarm {
            match g.read() {
                Ok(true) => g.seal("evenimente")?,
                Ok(false) => {}
                Err(e) => {
                    alarm = true;
                    g.seal(&format!("alarmă {e}"))?;
                    say(&format!("alarma {e}"));
                }
            }
        }
        if turn % 4 == 0 {
            if let Some(why) = g.programs()? {
                g.stop(false);
                g.seal(&format!("alarmă {why}"))?;
                say(&format!("alarma {why}"));
            }
        }
        if heard.elapsed() > SILENT && !slow {
            slow = true;
            g.seal("fereastra nu răspunde")?;
        } else if heard.elapsed() < SILENT && slow {
            slow = false;
            g.seal("fereastra răspunde din nou")?;
        }
        let asked = g.asked();
        if asked.is_some() && asked != since && stopped.as_ref().is_none_or(|s| s.0 != asked) {
            stopped = Some((asked, Instant::now()));
            g.stop(false);
            g.seal("oprire cerută din afara ferestrei")?;
            say("oprire");
        }
        // The owner asked and the window is frozen: it ends too. Drafts are on disk.
        if stopped.as_ref().is_some_and(|s| s.1.elapsed() > Duration::from_secs(15) && heard < s.1) {
            g.seal("fereastra blocată a fost închisă")?;
            g.stop(true);
        }
    }
}
/// Reaches every open ARGUS, also one that no longer draws.
pub fn stop_all(base: &Path) -> Result<()> {
    directory(base)?;
    atomic(&base.join("stop"), unique().as_bytes())
}
/// The guard as the window sees it.
pub struct Warden {
    child: Child,
    input: Option<ChildStdin>,
    rx: Receiver<String>,
    said: Instant,
}
impl Warden {
    fn start(exe: &Path, home: &Path) -> Result<Self> {
        let mut child = Command::new(exe)
            .arg("--paznic")
            .arg(home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        let out = child.stdout.take().unwrap();
        let input = child.stdin.take();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                if tx.send(l).is_err() {
                    return;
                }
            }
        });
        Ok(Self { child, input, rx, said: Instant::now() })
    }
    fn say(&mut self, s: &str) -> bool {
        self.said = Instant::now();
        self.input.as_mut().is_some_and(|i| writeln!(i, "{s}").is_ok())
    }
}
impl Drop for Warden {
    fn drop(&mut self) {
        self.say("pa");
        self.input = None;
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl App {
    /// From here on, agents and models need a guard that answers.
    pub(crate) fn warden_start(&mut self) -> Result<()> {
        self.warden_open(&std::env::current_exe()?)
    }
    pub(crate) fn warden_restart(&mut self) -> Result<()> {
        // A test binary cannot be its own guard.
        #[cfg(test)]
        if let Some(exe) = std::env::var_os("ARGUS_EXE") {
            return self.warden_open(Path::new(&exe));
        }
        self.warden_start()
    }
    pub(crate) fn warden_open(&mut self, exe: &Path) -> Result<()> {
        self.guarded = true;
        self.warden = None;
        if seals(&self.home).ok().and_then(|mut l| l.pop()).is_some_and(|s| s.what == LOST) {
            self.report("Sesiunea dinainte s-a închis neașteptat. Ciornele salvate au fost aduse înapoi.");
        }
        let w = Warden::start(exe, &self.home)?;
        let start = Instant::now();
        let mut alarm = None;
        loop {
            match w.rx.recv_timeout(Duration::from_millis(100)) {
                Ok(l) if l == "gata" => break,
                Ok(l) => alarm = l.strip_prefix("alarma ").map(str::to_owned).or(alarm),
                Err(RecvTimeoutError::Disconnected) => bail!("Paznicul nu a pornit"),
                Err(_) => ensure!(start.elapsed() < Duration::from_secs(20), "Paznicul nu răspunde"),
            }
        }
        self.warden = Some(w);
        if let Some(why) = alarm.filter(|_| self.state.locked.is_empty()) {
            self.emergency(&why)?;
            self.persist()?;
        }
        Ok(())
    }
    pub(crate) fn warden_tick(&mut self) -> Result<bool> {
        let Some(w) = &mut self.warden else { return Ok(false) };
        let mut heard = vec![];
        let gone = loop {
            match w.rx.try_recv() {
                Ok(l) => heard.push(l),
                Err(mpsc::TryRecvError::Empty) => break false,
                Err(mpsc::TryRecvError::Disconnected) => break true,
            }
        };
        let quiet = w.said.elapsed() > Duration::from_secs(1) && !w.say("aici");
        for l in &heard {
            if l == "oprire" {
                self.emergency("cerută din afara ferestrei")?;
            } else if let Some(why) = l.strip_prefix("alarma ").filter(|_| self.state.locked.is_empty()) {
                self.emergency(why)?;
            }
            self.persist()?;
        }
        if gone || quiet {
            self.warden = None;
            log(&self.home, "paznic oprit", "")?;
            self.wardens += 1;
            if self.wardens > 3 || self.warden_restart().is_err() {
                self.stop_local()?;
                self.report("Procesul care supraveghează ARGUS nu mai pornește. Agenții și modelul rămân opriți până la o nouă pornire a programului.");
                self.show_dock = true;
            }
            return Ok(true);
        }
        Ok(!heard.is_empty())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn place(name: &str) -> Result<(PathBuf, PathBuf)> {
        let base = std::env::temp_dir().join(format!("argus-{name}-{}", unique()));
        let home = base.join("stare");
        directory(&base)?;
        directory(&home)?;
        Ok((base, home))
    }
    fn guard(base: &Path, home: &Path) -> Result<Guard> {
        let prev = seals(home)?.pop().map(|s| s.mac).unwrap_or_default();
        Ok(Guard { base: base.into(), home: home.into(), key: key(base)?, parent: std::process::id() as i32, prev, at: 0, last: Default::default(), seen: Default::default() })
    }
    #[test]
    fn seals_find_a_log_that_was_written_again() -> Result<()> {
        assert_eq!(mac(b"Jefe", "what do ya want for nothing?"), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        let (base, home) = place("sigilii")?;
        let mut g = guard(&base, &home)?;
        for i in 0..4 {
            log(&home, "test", &i.to_string())?;
            assert!(g.read()?);
            g.seal("evenimente")?;
        }
        assert!(verify(&base, &home)?.contains("4 sigilii"));
        // The whole chain is made anew: consistent by itself, but not sealed.
        fs::remove_file(home.join("events.jsonl"))?;
        assert!(g.read().is_err());
        for i in 0..5 {
            log(&home, "alt", &i.to_string())?;
        }
        audit::verify(&home)?;
        assert!(verify(&base, &home).is_err());
        let good = fs::read_to_string(home.join("seals.jsonl"))?;
        fs::write(home.join("seals.jsonl"), good.replacen("evenimente", "altceva", 1))?;
        assert!(verify(&base, &home).unwrap_err().to_string().contains("Sigiliul 1"));
        fs::remove_dir_all(base)?;
        Ok(())
    }
    #[test]
    fn children_of_children_are_found() -> Result<()> {
        let mut c = Command::new("/bin/sh").args(["-c", "sleep 30 & sleep 30"]).spawn()?;
        std::thread::sleep(Duration::from_millis(200));
        let list = descendants(c.id() as i32);
        assert!(descendants(std::process::id() as i32).iter().any(|p| p.0 == c.id() as i32));
        c.kill()?;
        c.wait()?;
        for (id, _) in &list {
            unsafe { libc::kill(*id, libc::SIGKILL) };
        }
        assert!(!list.is_empty());
        Ok(())
    }
    #[test]
    #[ignore = "are nevoie de programul compilat, în ARGUS_EXE"]
    fn the_real_guard_stops_programs_and_reports_changes() -> Result<()> {
        let exe = PathBuf::from(std::env::var("ARGUS_EXE")?);
        let (base, home) = place("paznic")?;
        let root = base.join("proiect");
        directory(&root)?;
        let mut app = App::new(root, true, true)?;
        app.home = home.clone();
        app.render = false;
        app.state = Default::default();
        log(&home, "început", "")?;
        app.warden_open(&exe)?;
        app.allowed("send", "")?;
        let mut child = Command::new("sleep").arg("60").spawn()?;
        std::thread::sleep(Duration::from_millis(700));
        stop_all(&base)?;
        let wait = |app: &mut App| -> Result<()> {
            let start = Instant::now();
            while app.state.locked.is_empty() {
                ensure!(start.elapsed() < Duration::from_secs(10), "Fără oprire");
                app.warden_tick()?;
                std::thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        };
        wait(&mut app)?;
        assert!(child.wait()?.code().is_none() && app.state.locked.contains("din afara"));
        app.safety_action("start")?;
        app.allowed("send", "")?;
        for i in 0..3 {
            log(&home, "test", &i.to_string())?;
        }
        std::thread::sleep(Duration::from_millis(1200));
        let text = fs::read_to_string(home.join("events.jsonl"))?;
        fs::write(home.join("events.jsonl"), &text[..text.len() / 2])?;
        wait(&mut app)?;
        assert!(app.state.locked.contains("scurtat"), "{}", app.state.locked);
        app.safety_action("start")?;
        verify(&base, &home)?;
        // Without a guard nothing may start.
        app.warden = None;
        assert!(app.allowed("send", "").is_err());
        assert!(fs::read_to_string(home.join("seals.jsonl"))?.contains("închidere"));
        drop(app);
        fs::remove_dir_all(base)?;
        Ok(())
    }
}
