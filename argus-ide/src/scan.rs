//! Large projects stay responsive: files are listed and searched away from the
//! window, and open documents follow changes made by other programs.
use super::*;
use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
    Arc,
};
const PAUSE: Duration = Duration::from_secs(8);
type Found = Vec<(String, usize, String)>;
pub struct Search {
    text: String,
    rx: Receiver<(usize, Found)>,
    stop: Arc<AtomicBool>,
}
impl Drop for Search {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
#[derive(Default)]
pub struct Scan {
    list: Option<Receiver<(Vec<String>, Duration)>>,
    /// The project changed while a listing was running.
    again: bool,
    last: Option<Instant>,
    cost: Duration,
    pub search: Option<Search>,
    stamps: BTreeMap<String, (u64, i64, i64)>,
    checked: Option<Instant>,
}
/// Writes large drafts one after another and finishes before the app ends.
pub struct Drafts(Option<mpsc::Sender<Vec<Change>>>, Option<std::thread::JoinHandle<()>>);
impl Drafts {
    pub fn new(path: PathBuf) -> Self {
        let (tx, rx) = mpsc::channel::<Vec<Change>>();
        let work = std::thread::spawn(move || {
            while let Ok(mut next) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    next = newer;
                }
                if let Ok(data) = serde_json::to_vec(&next) {
                    let _ = atomic(&path, &data);
                }
            }
        });
        Self(Some(tx), Some(work))
    }
    pub fn send(&self, drafts: Vec<Change>) -> Result<()> {
        let tx = self.0.as_ref().context("Scriere încheiată")?;
        tx.send(drafts).context("Ciornele nu pot fi scrise")
    }
}
impl Drop for Drafts {
    fn drop(&mut self) {
        self.0 = None;
        if let Some(w) = self.1.take() {
            let _ = w.join();
        }
    }
}
fn stamp(p: &Path) -> Option<(u64, i64, i64)> {
    let m = p.metadata().ok()?;
    Some((m.len(), m.mtime(), m.mtime_nsec()))
}
impl App {
    /// A small project is listed at once; a large one in the background.
    pub(crate) fn rescan(&mut self) {
        if self.render || self.files.len() < 2000 {
            self.tree_cache.clear();
            self.files = list(&self.root);
            self.scan.last = Some(Instant::now());
            return;
        }
        if self.scan.list.is_some() {
            self.scan.again = true;
            return;
        }
        let (tx, rx) = mpsc::channel();
        let root = self.root.clone();
        std::thread::spawn(move || {
            let start = Instant::now();
            let files = list(&root);
            let _ = tx.send((files, start.elapsed()));
        });
        self.scan.list = Some(rx);
    }
    pub(crate) fn find_everywhere(&mut self, text: &str) -> Result<()> {
        ensure!(!text.is_empty(), "Scrie textul căutat");
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (root, files, q, flag) = (self.root.clone(), self.files.clone(), text.to_owned(), stop.clone());
        std::thread::spawn(move || {
            let mut found = vec![];
            for (i, part) in files.chunks(200).enumerate() {
                if flag.load(Ordering::Acquire) || found.len() >= 500 {
                    break;
                }
                found.extend(search(&root, part, &q));
                found.truncate(500);
                if tx.send(((i + 1) * 200, found.clone())).is_err() {
                    return;
                }
            }
        });
        self.matches.clear();
        self.scan.search = Some(Search {
            text: text.into(),
            rx,
            stop,
        });
        Ok(())
    }
    pub(crate) fn scan_poll(&mut self) -> Result<bool> {
        let mut changed = false;
        if let Some(s) = &self.scan.search {
            let mut over = false;
            loop {
                match s.rx.try_recv() {
                    Ok((seen, found)) => {
                        self.matches = found;
                        self.notice = format!("Caut „{}” · {} din {} fișiere", s.text, seen.min(self.files.len()), self.files.len());
                        changed = true;
                    }
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        over = true;
                        break;
                    }
                }
            }
            if over {
                self.notice = format!("„{}” · {} rezultate{}", s.text, self.matches.len(), if self.matches.len() >= 500 { " afișate" } else { "" });
                self.scan.search = None;
                changed = true;
            }
        }
        if let Some(rx) = &self.scan.list {
            if let Ok((files, cost)) = rx.try_recv() {
                self.scan.list = None;
                self.scan.cost = cost;
                self.scan.last = Some(Instant::now());
                if files != self.files {
                    self.files = files;
                    self.tree_cache.clear();
                    changed = true;
                }
                if std::mem::take(&mut self.scan.again) {
                    self.rescan();
                }
            }
        } else if !self.render
            && self.talk.visible
            && self.scan.last.get_or_insert_with(Instant::now).elapsed() > PAUSE.max(self.scan.cost * 20)
        {
            // Another program may have added files.
            let (tx, rx) = mpsc::channel();
            let root = self.root.clone();
            std::thread::spawn(move || {
                let start = Instant::now();
                let files = list(&root);
                let _ = tx.send((files, start.elapsed()));
            });
            self.scan.list = Some(rx);
        }
        Ok(changed | self.follow()?)
    }
    /// A clean document takes the text written by another program. A document
    /// with unsaved changes is never replaced; saving it reports the conflict.
    fn follow(&mut self) -> Result<bool> {
        if self.render || self.scan.checked.is_some_and(|t| t.elapsed() < Duration::from_millis(1200)) {
            return Ok(false);
        }
        self.scan.checked = Some(Instant::now());
        let mut changed = false;
        let names = self.docs.iter().map(|d| d.name.clone()).collect::<BTreeSet<_>>();
        self.scan.stamps.retain(|n, _| names.contains(n));
        for d in &mut self.docs {
            let Ok(path) = safe(&self.root, &d.name) else {
                continue;
            };
            let Some(now) = stamp(&path) else { continue };
            let old = self.scan.stamps.insert(d.name.clone(), now);
            if old == Some(now) {
                continue;
            }
            let Ok(Some(text)) = disk(&path) else { continue };
            if d.original.as_ref() == Some(&text) {
                continue;
            }
            // The first check only learns the state of a restored draft.
            if d.dirty() {
                if old.is_some() {
                    self.notice = format!("{} s-a schimbat pe disc. Modificările tale nesalvate au rămas aici.", d.name);
                    changed = true;
                }
                continue;
            }
            let at = d.cursor;
            d.crlf = text.contains("\r\n");
            d.replace_all_undo(text.replace("\r\n", "\n"), at);
            d.original = Some(text);
            self.notice = format!("{} · reîncărcat de pe disc", d.name);
            changed = true;
        }
        if changed {
            self.preview_saved();
        }
        Ok(changed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app(name: &str) -> Result<(PathBuf, App)> {
        let dir = std::env::temp_dir().join(format!("argus-{name}-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home] {
            directory(d)?;
        }
        atomic(&root.join("a.rs"), b"fn unu() {}\n")?;
        let mut app = App::new(root, true, true)?;
        app.home = home;
        app.render = false;
        Ok((dir, app))
    }
    #[test]
    fn clean_documents_follow_the_disk_and_drafts_stay() -> Result<()> {
        let (dir, mut app) = app("follow")?;
        app.open("a.rs")?;
        let write = |text: &str| atomic(&dir.join("project/a.rs"), text.as_bytes());
        app.scan_poll()?;
        write("fn doi() {}\n")?;
        app.scan.checked = None;
        assert!(app.scan_poll()?);
        assert_eq!(app.doc().text, "fn doi() {}\n");
        assert!(!app.doc().dirty());
        app.doc_mut().undo(false);
        assert_eq!(app.doc().text, "fn unu() {}\n");
        write("fn trei() {}\n")?;
        app.scan.checked = None;
        assert!(app.scan_poll()?);
        assert_eq!(app.doc().text, "fn unu() {}\n");
        assert!(app.notice.contains("nesalvate"));
        assert!(app.save(false).is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn search_runs_in_the_background() -> Result<()> {
        let (dir, mut app) = app("search")?;
        for i in 0..450 {
            fs::write(dir.join(format!("project/f{i}.rs")), format!("fn caut_{i}() {{}}\n"))?;
        }
        app.rescan();
        app.find_everywhere("CAUT_4")?;
        let start = Instant::now();
        while app.scan.search.is_some() {
            ensure!(start.elapsed() < Duration::from_secs(5), "Blocaj");
            app.scan_poll()?;
        }
        assert_eq!(app.matches.len(), 1 + 10 + 50);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    /// Prints how long each step blocks the window. Run with --ignored.
    #[test]
    #[ignore = "măsurare cu fișiere mari"]
    fn large_project_timing() -> Result<()> {
        let (dir, mut app) = app("large")?;
        let line = "    let valoare = calcul(12, 34); // o linie obișnuită de cod\n";
        fs::write(dir.join("project/mare.rs"), line.repeat(40_000_000 / line.len()))?;
        for d in 0..500 {
            fs::create_dir(dir.join(format!("project/d{d}")))?;
            for f in 0..200 {
                fs::write(dir.join(format!("project/d{d}/f{f}.rs")), "fn x() {}\n")?;
            }
        }
        let time = |name: &str, app: &mut App, f: &mut dyn FnMut(&mut App) -> Result<()>| -> Result<()> {
            let t = Instant::now();
            f(app)?;
            println!("{name:26} {:8.1} ms", t.elapsed().as_secs_f64() * 1e3);
            Ok(())
        };
        time("listare 100.000 fișiere", &mut app, &mut |a| { a.files = list(&a.root); Ok(()) })?;
        time("deschide 40 MB", &mut app, &mut |a| a.open("mare.rs"))?;
        app.doc_mut().go(20_000_000, false);
        time("tastă", &mut app, &mut |a| { a.doc_mut().edit("x", 0); Ok(()) })?;
        time("dirty", &mut app, &mut |a| { a.doc().dirty(); Ok(()) })?;
        time("tick", &mut app, &mut |a| { a.tick()?; Ok(()) })?;
        time("persist", &mut app, &mut |a| a.persist())?;
        time("find", &mut app, &mut |a| { a.find = "inexistent".into(); let _ = a.action("next"); Ok(()) })?;
        time("tick 2", &mut app, &mut |a| { a.tick()?; Ok(()) })?;
        time("quick", &mut app, &mut |a| { filtered(&a.files, "d44f1"); Ok(()) })?;
        time("rescan", &mut app, &mut |a| { a.rescan(); Ok(()) })?;
        time("căutare pornire", &mut app, &mut |a| a.find_everywhere("nimic"))?;
        let t = Instant::now();
        while app.scan.search.is_some() { app.scan_poll()?; std::thread::sleep(Duration::from_millis(5)); }
        println!("căutare totală {:?}", t.elapsed());
        time("salvare 40 MB", &mut app, &mut |a| a.save(false))?;
        drop(app);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
