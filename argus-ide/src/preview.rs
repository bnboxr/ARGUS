//! The result of the work next to its source. Markdown is drawn here, a web
//! page is served from this computer with the unsaved text of the editor, and
//! a program is restarted after every save. No browser is embedded.
use super::*;
use render::{label, line, pop};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{self, Receiver, SyncSender},
    Arc, Mutex,
};
const LINES: usize = 2000;
const RELOAD: &str = "<script>(function(){let v=null;async function t(){try{const r=await fetch('/__argus/version',{cache:'no-store'});const n=await r.text();if(v!==null&&v!==n){location.reload();return}v=n}catch(e){}setTimeout(t,400)}t()})()</script>";
#[derive(Default)]
struct Shared {
    /// Text that is newer than the disk, by project path.
    drafts: Mutex<BTreeMap<String, String>>,
    version: AtomicU64,
    stop: AtomicBool,
}
fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "wasm" => "application/wasm",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "mp3" => "audio/mpeg",
        "mp4" => "video/mp4",
        "txt" | "md" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}
fn percent(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}
fn reply(s: &mut TcpStream, code: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {code}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}
fn serve(mut s: TcpStream, root: &Path, base: &str, port: u16, shared: &Shared) -> std::io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.set_write_timeout(Some(Duration::from_secs(20)))?;
    let mut head = vec![];
    let mut part = [0; 2048];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = s.read(&mut part)?;
        if n == 0 || head.len() + n > 16_384 {
            return Ok(());
        }
        head.extend_from_slice(&part[..n]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let host = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("host"))
        .map(|(_, v)| v.trim().to_owned())
        .unwrap_or_default();
    // Another site must not read the project through a renamed address.
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return reply(&mut s, "403 Forbidden", "text/plain", b"");
    }
    if method != "GET" {
        return reply(&mut s, "405 Method Not Allowed", "text/plain", b"");
    }
    let path = target.split(['?', '#']).next().unwrap_or("/");
    if path == "/__argus/version" {
        let v = shared.version.load(Ordering::Acquire).to_string();
        return reply(&mut s, "200 OK", "text/plain", v.as_bytes());
    }
    let missing = |s: &mut TcpStream| {
        let page = format!("<!doctype html><meta charset=utf-8><title>ARGUS</title><p>Fișierul nu există în proiect.</p>{RELOAD}");
        reply(s, "404 Not Found", "text/html; charset=utf-8", page.as_bytes())
    };
    let Some(path) = percent(path) else {
        return missing(&mut s);
    };
    let mut rel = path.trim_start_matches('/').to_owned();
    if rel.is_empty() || rel.ends_with('/') {
        rel.push_str("index.html");
    }
    let rel = if base.is_empty() { rel } else { format!("{base}/{rel}") };
    // Hidden files hold keys and settings. They never leave the project.
    if rel.split('/').any(|p| p.starts_with('.') || p.is_empty()) {
        return missing(&mut s);
    }
    let draft = shared.drafts.lock().unwrap().get(&rel).cloned();
    let body = match draft {
        Some(text) => text.into_bytes(),
        None => {
            let Some(file) = safe(root, &rel).ok().filter(|p| {
                p.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= 64 << 20)
            }) else {
                return missing(&mut s);
            };
            fs::read(file)?
        }
    };
    let kind = mime(&rel);
    if kind.starts_with("text/html") {
        let mut page = String::from_utf8_lossy(&body).into_owned();
        let at = page.to_ascii_lowercase().rfind("</body>").unwrap_or(page.len());
        page.insert_str(at, RELOAD);
        return reply(&mut s, "200 OK", kind, page.as_bytes());
    }
    reply(&mut s, "200 OK", kind, &body)
}
pub struct Server {
    shared: Arc<Shared>,
    pub port: u16,
    pub page: String,
}
impl Server {
    fn start(root: &Path, page: &str) -> Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let shared = Arc::new(Shared::default());
        let state = shared.clone();
        let root = root.to_path_buf();
        // Absolute links of a page start at the folder that contains it.
        let (base, leaf) = page.rsplit_once('/').unwrap_or(("", page));
        let base = base.to_owned();
        let leaf = leaf.to_owned();
        std::thread::Builder::new()
            .name("argus-previzualizare".into())
            .spawn(move || {
                let busy = Arc::new(AtomicU64::new(0));
                while !state.stop.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((s, _)) if busy.load(Ordering::Acquire) < 32 => {
                            let _ = s.set_nonblocking(false);
                            busy.fetch_add(1, Ordering::AcqRel);
                            let (root, base, state, count) = (root.clone(), base.clone(), state.clone(), busy.clone());
                            std::thread::spawn(move || {
                                let _ = serve(s, &root, &base, port, &state);
                                count.fetch_sub(1, Ordering::AcqRel);
                            });
                        }
                        Ok(_) => {}
                        Err(_) => std::thread::sleep(Duration::from_millis(25)),
                    }
                }
            })?;
        Ok(Self {
            shared,
            port,
            page: leaf,
        })
    }
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/{}", self.port, self.page)
    }
    fn update(&self, drafts: BTreeMap<String, String>, force: bool) {
        let mut now = self.shared.drafts.lock().unwrap();
        if force || *now != drafts {
            *now = drafts;
            self.shared.version.fetch_add(1, Ordering::AcqRel);
        }
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release)
    }
}
pub struct Program {
    child: Child,
    rx: Receiver<String>,
    begun: Instant,
    measured: Instant,
    pub exit: Option<String>,
}
impl Program {
    fn start(root: &Path, exe: &str, args: Vec<String>, rules: Option<&rules::Rules>) -> Result<Self> {
        let mut command = Command::new(exe);
        if let Some(r) = rules {
            r.apply(&mut command, root)?;
        }
        let mut child = command
            .args(args)
            .current_dir(root)
            .env("TERM", "dumb")
            .env("NO_COLOR", "1")
            .env("CARGO_TERM_COLOR", "never")
            .env("PYTHONUNBUFFERED", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context(if rules.is_some_and(|r| r.closed) {
                "Comanda nu a pornit. Dacă sistemul nu are Landlock, schimbă accesul din Reguli pentru comenzi"
            } else {
                "Comanda nu a pornit"
            })?;
        let (tx, rx) = mpsc::sync_channel(512);
        read_lines(child.stdout.take().unwrap(), tx.clone());
        read_lines(child.stderr.take().unwrap(), tx);
        Ok(Self {
            child,
            rx,
            begun: Instant::now(),
            measured: Instant::now(),
            exit: None,
        })
    }
}
impl Drop for Program {
    fn drop(&mut self) {
        let group = -(self.child.id() as i32);
        unsafe { libc::kill(group, libc::SIGTERM) };
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(300) {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        unsafe { libc::kill(group, libc::SIGKILL) };
        let _ = self.child.wait();
    }
}
fn read_lines(src: impl Read + Send + 'static, tx: SyncSender<String>) {
    std::thread::spawn(move || {
        let mut src = BufReader::new(src);
        let mut raw = vec![];
        loop {
            raw.clear();
            match src.by_ref().take(16_384).read_until(b'\n', &mut raw) {
                Ok(0) | Err(_) => break,
                _ => {}
            }
            let line = String::from_utf8_lossy(&raw)
                .chars()
                .filter(|c| *c == '\t' || !c.is_control())
                .take(2000)
                .collect::<String>();
            if tx.send(line).is_err() {
                break;
            }
        }
    });
}
/// A line of a Markdown page, ready to be drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub text: String,
    /// 0 text, 1..=3 headings, 4 list, 5 code, 6 quote, 7 rule, 8 table.
    pub kind: u8,
    pub indent: usize,
}
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    let mut code = false;
    while let Some(c) = chars.next() {
        match c {
            '`' => code = !code,
            '*' if !code => {
                if chars.peek() == Some(&' ') && out.ends_with([' ', '(']) {
                    out.push(c)
                }
            }
            '_' if !code && chars.peek() == Some(&'_') => {
                chars.next();
            }
            '!' if !code && chars.peek() == Some(&'[') => {}
            '[' if !code => {
                let rest = chars.clone().collect::<String>();
                match rest.find("](").and_then(|a| rest[a..].find(')').map(|b| (a, a + b))) {
                    Some((a, b)) => {
                        let (name, link) = (&rest[..a], &rest[a + 2..b]);
                        out.push_str(name);
                        if link.starts_with("http") && link != name {
                            out.push_str(&format!(" ({link})"));
                        }
                        for _ in 0..rest[..=b].chars().count() {
                            chars.next();
                        }
                    }
                    None => out.push(c),
                }
            }
            c => out.push(c),
        }
    }
    out
}
pub fn markdown(text: &str) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    let mut fence = false;
    let mut join = false;
    for l in text.lines() {
        let t = l.trim_start();
        let indent = (l.len() - t.len()) / 2;
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            join = false;
            continue;
        }
        let mut push = |text: String, kind, indent| rows.push(Row { text, kind, indent });
        if fence {
            push(l.replace('\t', "    "), 5, 0);
            continue;
        }
        let marks = t.bytes().take_while(|b| *b == b'#').count();
        let number = t.bytes().take_while(u8::is_ascii_digit).count();
        if t.is_empty() {
            push(String::new(), 0, 0);
            join = false;
        } else if (1..=6).contains(&marks) && t[marks..].starts_with(' ') {
            push(plain(t[marks..].trim()), marks.min(3) as u8, 0);
            join = false;
        } else if t.len() >= 3 && ["-", "*", "_"].iter().any(|m| t.replace(*m, "").trim().is_empty()) {
            push(String::new(), 7, 0);
            join = false;
        } else if let Some(v) = ["- ", "* ", "+ "].iter().find_map(|m| t.strip_prefix(m)) {
            let v = match (v.strip_prefix("[ ] "), v.strip_prefix("[x] ")) {
                (Some(v), _) => format!("□  {}", plain(v)),
                (_, Some(v)) => format!("☑  {}", plain(v)),
                _ => format!("•  {}", plain(v)),
            };
            push(v, 4, indent.min(6));
            join = true;
        } else if number > 0 && t[number..].starts_with(". ") {
            push(format!("{}.  {}", &t[..number], plain(t[number + 2..].trim())), 4, indent.min(6));
            join = true;
        } else if let Some(v) = t.strip_prefix('>') {
            push(plain(v.trim()), 6, 0);
            join = false;
        } else if t.starts_with('|') {
            if !t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
                push(plain(t.trim_matches('|')).replace('|', "   │   "), 8, 0);
            }
            join = false;
        } else if join {
            // A paragraph continues on the next source line.
            let last = rows.last_mut().unwrap();
            last.text.push(' ');
            last.text.push_str(&plain(t));
        } else {
            push(plain(t), 0, 0);
            join = true;
        }
    }
    rows
}
#[derive(Default)]
pub struct Preview {
    /// The command starts after the server has the saved files.
    pub waiting: bool,
    pub visible: bool,
    pub server: Option<Server>,
    pub program: Option<Program>,
    pub command: String,
    /// A build or test runs on request, not after every save.
    pub once: bool,
    pub(crate) output: VecDeque<String>,
    link: String,
    rows: Vec<Row>,
    source: String,
    seen: Option<Instant>,
    pub scroll: usize,
    restarts: u32,
}
fn address(line: &str) -> Option<String> {
    let at = line.find("http://")?;
    let url = line[at..]
        .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | '>' | ','))
        .next()?
        .trim_end_matches(['.', ';'])
        .replace("0.0.0.0", "127.0.0.1");
    let host = url.strip_prefix("http://")?.split(['/', ':']).next()?;
    matches!(host, "127.0.0.1" | "localhost").then_some(url)
}
/// Commands that fit the files of the project, best first.
pub fn suggestions(root: &Path) -> Vec<String> {
    let has = |f: &str| root.join(f).is_file();
    let mut out = vec![];
    if has("package.json") {
        let v: serde_json::Value = fs::read(root.join("package.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for s in ["dev", "start", "serve"] {
            if v["scripts"][s].is_string() {
                out.push(format!("npm run {s}"));
            }
        }
    }
    for (file, command) in [
        ("src/main.rs", "cargo run"),
        ("Cargo.toml", "cargo test"),
        ("go.mod", "go run ."),
        ("manage.py", "python3 manage.py runserver"),
        ("main.py", "python3 main.py"),
        ("app.py", "python3 app.py"),
        ("Makefile", "make run"),
        ("CMakeLists.txt", "cmake -B build && cmake --build build"),
        ("composer.json", "php -S 127.0.0.1:8000"),
    ] {
        if has(file) {
            out.push(command.into());
        }
    }
    out
}
impl Preview {
    /// Whether this command ended well, or nothing while it runs.
    pub fn finished(&self, command: &str) -> Option<bool> {
        match self.program.as_ref().filter(|_| self.command == command.trim()) {
            Some(p) => p.exit.as_ref().map(|t| t.starts_with("Încheiat")),
            None => (!self.waiting).then_some(false),
        }
    }
}
impl App {
    fn drafts(&self) -> BTreeMap<String, String> {
        self.docs
            .iter()
            .filter(|d| d.dirty())
            .map(|d| (d.name.clone(), d.text.clone()))
            .collect()
    }
    /// Called after the editor or an approval wrote files.
    pub(crate) fn preview_saved(&mut self) {
        let drafts = self.drafts();
        if let Some(s) = &self.preview.server {
            s.update(drafts, true);
        }
        if self.preview.program.is_some() && !self.preview.once {
            if let Err(e) = self.preview_run() {
                self.fail(e);
            }
        }
    }
    fn preview_run(&mut self) -> Result<()> {
        let p = &mut self.preview;
        ensure!(!p.command.is_empty(), "Alege o comandă");
        p.program = None;
        p.output.clear();
        p.link.clear();
        p.restarts += 1;
        p.scroll = 0;
        p.output.push_back(format!("$ {}", p.command));
        p.visible = true;
        let command = p.command.clone();
        self.preview.waiting = self.ssh_waits(&command);
        if self.preview.waiting {
            self.preview.output.push_back("Trimit întâi fișierele salvate…".into());
            return Ok(());
        }
        self.preview.program = Some(match &self.ssh.place {
            Some(there) => Program::start(&self.root, "ssh", there.args(&command, true), None)?,
            None => {
                audit::during("utilizator", "", &self.state.rules.text(), || audit::tell(&self.home, "command", &command, &command))?;
                Program::start(&self.root, "/bin/sh", vec!["-c".into(), command], Some(&self.state.rules))?
            },
        });
        Ok(())
    }
    pub(crate) fn preview_poll(&mut self) -> Result<bool> {
        let mut changed = false;
        let p = &mut self.preview;
        if let Some(run) = &mut p.program {
            for _ in 0..400 {
                let Ok(line) = run.rx.try_recv() else { break };
                if p.link.is_empty() {
                    p.link = address(&line).unwrap_or_default();
                }
                p.output.push_back(line);
                changed = true;
            }
            while p.output.len() > LINES {
                p.output.pop_front();
            }
            if run.exit.is_none() && run.measured.elapsed() > Duration::from_millis(500) {
                run.measured = Instant::now();
                if let Some(why) = self.state.rules.broken(run.child.id() as i32, run.begun) {
                    unsafe { libc::kill(-(run.child.id() as i32), libc::SIGKILL) };
                    let _ = run.child.wait();
                    p.output.push_back(format!("Oprită de ARGUS: comanda {why}. Limita se schimbă din Reguli pentru comenzi."));
                    run.exit = Some(format!("Oprit · {why}"));
                    changed = true;
                }
            }
            if run.exit.is_none() {
                if let Some(status) = run.child.try_wait()? {
                    let text = match status.code() {
                        Some(0) => format!("Încheiat în {:.1} s", run.begun.elapsed().as_secs_f64()),
                        Some(c) => format!("Oprit cu codul {c}"),
                        None => "Oprit de un semnal".into(),
                    };
                    let refused = p.output.iter().rev().take(80).any(|l| ["Permission denied", "EACCES", "Operation not permitted", "EPERM"].iter().any(|w| l.contains(w)));
                    if status.code() != Some(0) && self.state.rules.closed && self.ssh.place.is_none() && refused {
                        p.output.push_back(format!("Comanda a rulat {}. Dacă avea nevoie de alte fișiere, schimbă accesul din Reguli pentru comenzi.", self.state.rules.text()));
                    }
                    run.exit = Some(text);
                    let found = tools::problems(p.output.iter(), &self.root);
                    if !found.is_empty() {
                        self.notice = format!("{} locuri de verificat în Rezultate", found.len());
                    }
                    self.matches = found;
                    changed = true;
                }
            }
        }
        // Typing refreshes the page after a short pause.
        if p.visible && p.seen.is_none_or(|t| t.elapsed() > Duration::from_millis(220)) {
            p.seen = Some(Instant::now());
            if self.preview.server.is_some() {
                let drafts = self.drafts();
                if let Some(s) = &self.preview.server {
                    s.update(drafts, false);
                }
            }
            if self.doc().name.to_ascii_lowercase().ends_with(".md") {
                let stale = self.preview.source.len() != self.doc().text.len() || self.preview.source != self.doc().text;
                if stale && self.doc().text.len() <= 2_000_000 {
                    self.preview.source = self.doc().text.clone();
                    self.preview.rows = markdown(&self.preview.source);
                    changed = true;
                }
            }
        }
        Ok(changed)
    }
    fn browse(&mut self, url: &str) -> Result<()> {
        ensure!(url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost"), "Adresă externă refuzată");
        let mut child = Command::new("xdg-open")
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Deschide manual {url}"))?;
        std::thread::spawn(move || child.wait());
        self.notice = format!("Previzualizare la {url}");
        Ok(())
    }
    pub(crate) fn preview_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let name = self.doc().name.clone();
                let low = name.to_ascii_lowercase();
                if low.ends_with(".md") {
                    self.preview.visible = true;
                    self.preview.source.clear();
                    self.preview.scroll = 0;
                    self.preview.program = None;
                    self.preview.server = None;
                    self.team.visible = false;
                    return Ok(());
                }
                let mut items = vec![];
                if low.ends_with(".html") || low.ends_with(".htm") || low.ends_with(".svg") {
                    items.push((format!("Pagina {name} · se actualizează în timp ce scrii"), format!("preview:page:{name}")));
                }
                for f in ["index.html", "public/index.html", "web/index.html"] {
                    if f != name && self.root.join(f).is_file() {
                        items.push((format!("Pagina {f}"), format!("preview:page:{f}")));
                    }
                }
                let mut commands = suggestions(&self.root);
                let last = self.state.preview_command.clone();
                if !last.is_empty() {
                    commands.retain(|c| c != &last);
                    commands.insert(0, last);
                }
                for c in commands {
                    items.push((format!("Rulează și repornește la salvare · {c}"), format!("preview:run:{c}")));
                }
                items.push(("Altă comandă…".into(), "preview:other".into()));
                self.menu("Previzualizare live · comenzile rulează cu drepturile tale", items);
            }
            "page" => {
                safe(&self.root, value)?;
                self.preview.program = None;
                let server = Server::start(&self.root, value)?;
                server.update(self.drafts(), false);
                let url = server.url();
                self.preview.server = Some(server);
                self.preview.visible = true;
                self.team.visible = false;
                self.browse(&url)?;
            }
            "other" => self.ask("preview", "Comandă care pornește programul tău", &self.state.preview_command.clone()),
            "run" | "once" => {
                ensure!(!value.trim().is_empty() && value.len() <= 2000, "Comandă invalidă");
                self.preview.server = None;
                self.preview.once = key == "once";
                self.preview.command = value.trim().into();
                if key == "run" {
                    self.state.preview_command = value.trim().into();
                }
                self.team.visible = false;
                self.preview.restarts = 0;
                self.preview_run()?;
                self.persist()?;
            }
            "restart" => self.preview_run()?,
            "browse" => {
                let url = match &self.preview.server {
                    Some(s) => s.url(),
                    None => self.preview.link.clone(),
                };
                ensure!(!url.is_empty(), "Programul nu a anunțat o adresă locală");
                self.browse(&url)?;
            }
            "up" => self.preview.scroll = self.preview.scroll.saturating_add(3),
            "down" => self.preview.scroll = self.preview.scroll.saturating_sub(3),
            "close" => self.preview = Preview::default(),
            _ => bail!("Acțiune necunoscută pentru previzualizare"),
        }
        self.dirty();
        Ok(())
    }
    pub(crate) fn preview_panel(&mut self, r: R) {
        const LIGHT: u32 = 0xf2f2f2;
        const DIM: u32 = 0x9d9d9d;
        r.panel(11., 4);
        let R(x, y, w, h) = r;
        self.hit.push((r, "preview:area".into()));
        let program = self.preview.program.is_some();
        let title = if program {
            self.preview.command.clone()
        } else if let Some(s) = &self.preview.server {
            s.url()
        } else {
            self.doc().name.clone()
        };
        label(x + 15., y + 28., "Live", 13., 2, LIGHT, 40.);
        let mut right = x + w - 8.;
        let mut buttons = vec![("×", "preview:close", 30.)];
        if self.preview.server.is_some() || !self.preview.link.is_empty() {
            buttons.push(("Browser", "preview:browse", 76.));
        }
        if program {
            buttons.push(("Repornește", "preview:restart", 96.));
        }
        for (name, action, wide) in buttons {
            right -= wide + 5.;
            self.button(R(right, y + 8., wide, 30.), name, action, 3);
        }
        label(x + 56., y + 28., &title, 13., 1, DIM, (right - x - 66.).max(0.));
        line(x + 10., y + 46., x + w - 10., y + 46., LIGHT, 0.12, 1.);
        let body = R(x + 14., y + 54., w - 28., h - 64.);
        body.clip();
        if program {
            let state = self
                .preview
                .program
                .as_ref()
                .and_then(|p| p.exit.clone())
                .unwrap_or_else(|| "Rulează".into());
            let state = if self.preview.once {
                state
            } else {
                format!("{state} · pornirea {} · repornește la salvare", self.preview.restarts)
            };
            label(body.0, body.1 + 14., &state, 12.5, 2, LIGHT, body.2);
            let fit = ((body.3 - 30.) / 19.).max(1.) as usize;
            let n = self.preview.output.len();
            self.preview.scroll = self.preview.scroll.min(n.saturating_sub(fit));
            let start = n.saturating_sub(fit + self.preview.scroll);
            for (i, l) in self.preview.output.iter().skip(start).take(fit).enumerate() {
                label(body.0, body.1 + 40. + i as f64 * 19., l, 12.5, 1, 0xd2d2d2, body.2);
            }
        } else if self.preview.server.is_some() {
            for (i, l) in [
                "Pagina rulează în browserul tău și urmărește editorul.",
                "Modificările apar în mai puțin de o secundă, chiar înainte de salvare.",
                "Adresa este vizibilă doar pe acest calculator.",
                "Fișierele ascunse nu sunt trimise.",
            ]
            .iter()
            .enumerate()
            {
                label(body.0, body.1 + 22. + i as f64 * 25., l, 13.5, 0, if i == 0 { LIGHT } else { DIM }, body.2);
            }
        } else if self.preview.rows.is_empty() {
            label(body.0, body.1 + 22., "Deschide un fișier Markdown sau pornește un program.", 13.5, 0, DIM, body.2);
        } else {
            let first = self.preview.rows.len().saturating_sub(1);
            // Scrolling goes from the top here and from the end for a program.
            let top = {
                let doc = self.doc();
                let share = doc.pos(doc.cursor).0 as f64 / doc.rows.len().max(1) as f64;
                ((share * first as f64) as usize).saturating_sub(6)
            };
            let mut yy = body.1 + 4.;
            for row in self.preview.rows.iter().skip(top) {
                let (size, style, gap, color) = match row.kind {
                    1 => (23., 2, 33., LIGHT),
                    2 => (18.5, 2, 28., LIGHT),
                    3 => (15.5, 2, 24., LIGHT),
                    5 => (12.5, 1, 19., 0xd0d0d0),
                    6 => (13.5, 0, 21., DIM),
                    8 => (13., 1, 22., 0xdcdcdc),
                    _ => (13.5, 0, 21., 0xdedede),
                };
                if row.kind == 7 {
                    line(body.0, yy + 9., body.0 + body.2, yy + 9., LIGHT, 0.2, 1.);
                    yy += 18.;
                    continue;
                }
                let left = body.0 + row.indent as f64 * 18. + if matches!(row.kind, 5 | 6) { 12. } else { 0. };
                let room = body.2 - (left - body.0);
                let chars = (room / (size * if style == 1 { 0.61 } else { 0.53 })).max(8.) as usize;
                let lines = if row.text.is_empty() {
                    yy += 9.;
                    continue;
                } else if row.kind == 5 {
                    vec![row.text.clone()]
                } else {
                    draw::wrap(&row.text, chars)
                };
                for l in lines {
                    if row.kind == 5 {
                        R(body.0, yy, body.2, gap).fill(0., LIGHT, 0.06);
                    } else if row.kind == 6 {
                        R(body.0, yy, 2., gap).fill(0., LIGHT, 0.5);
                    }
                    label(left, yy + gap * 0.74, &l, size, style, color, room);
                    yy += gap;
                }
                if yy > body.1 + body.3 {
                    break;
                }
            }
        }
        pop();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn get(port: u16, path: &str, host: &str) -> Result<String> {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port))?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        write!(s, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n")?;
        let mut out = String::new();
        s.read_to_string(&mut out)?;
        Ok(out)
    }
    #[test]
    fn page_uses_unsaved_text_and_hides_private_files() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-preview-{}", unique()));
        directory(&dir)?;
        directory(&dir.join("web"))?;
        atomic(&dir.join("web/index.html"), b"<body>vechi</body>")?;
        atomic(&dir.join("web/.env"), b"SECRET=1")?;
        atomic(&dir.join("afara.txt"), b"privat")?;
        let s = Server::start(&dir, "web/index.html")?;
        let host = format!("127.0.0.1:{}", s.port);
        assert!(s.url().ends_with("/index.html"));
        let page = get(s.port, "/", &host)?;
        assert!(page.contains("vechi<script>") && page.starts_with("HTTP/1.1 200"));
        let v = get(s.port, "/__argus/version", &host)?;
        s.update(BTreeMap::from([("web/index.html".into(), "<body>nou</body>".into())]), false);
        assert!(get(s.port, "/index.html?x=1", &host)?.contains("nou<script>"));
        assert_ne!(get(s.port, "/__argus/version", &host)?, v);
        for (path, h) in [("/.env", host.as_str()), ("/%2eenv", &host), ("/../afara.txt", &host), ("/lipsa.css", &host)] {
            let r = get(s.port, path, h)?;
            assert!(r.starts_with("HTTP/1.1 404") && !r.contains("SECRET") && !r.contains("privat"), "{path}");
        }
        assert!(get(s.port, "/", "atacator.example")?.starts_with("HTTP/1.1 403"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn program_restarts_after_save_and_stops_its_children() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-live-{}", unique()));
        directory(&root)?;
        atomic(&root.join("mesaj.txt"), b"unu\n")?;
        let mut app = App::new(root.clone(), true, true)?;
        app.home = root.join(".stare");
        directory(&app.home)?;
        let wait = |app: &mut App, text: &str| -> Result<()> {
            let start = Instant::now();
            while !app.preview.output.iter().any(|l| l.contains(text)) {
                ensure!(start.elapsed() < Duration::from_secs(5), "Lipsește {text}: {:?}", app.preview.output);
                app.preview_poll()?;
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        };
        app.preview_action("run:cat mesaj.txt; echo server http://0.0.0.0:4321/app; sleep 60")?;
        wait(&mut app, "unu")?;
        wait(&mut app, "server")?;
        assert_eq!(app.preview.link, "http://127.0.0.1:4321/app");
        let old = app.preview.program.as_ref().unwrap().child.id() as i32;
        atomic(&root.join("mesaj.txt"), b"doi\n")?;
        app.preview_saved();
        wait(&mut app, "doi")?;
        assert!(!app.preview.output.iter().any(|l| l.contains("unu")));
        // A container without an init may keep ended children as zombies.
        let alive = fs::read_dir("/proc")?.flatten().any(|d| {
            let Ok(stat) = fs::read_to_string(d.path().join("stat")) else {
                return false;
            };
            let part = stat.rsplit(')').next().unwrap().split_whitespace().collect::<Vec<_>>();
            part.len() > 2 && !matches!(part[0], "Z" | "X") && part[2] == old.to_string()
        });
        assert!(!alive);
        app.preview_action("close")?;
        assert!(app.preview.program.is_none());
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn markdown_rows() {
        let rows = markdown("# Titlu\n\nun **text** lung\ncontinuat cu [link](http://x.ro)\n- [x] gata\n  - `a*b`\n```\nlet a = 1;\n```\n| a | b |\n|---|---|\n> citat\n---\n");
        let kinds = rows.iter().map(|r| (r.kind, r.text.as_str())).collect::<Vec<_>>();
        assert_eq!(
            kinds,
            [
                (1, "Titlu"),
                (0, ""),
                (0, "un text lung continuat cu link (http://x.ro)"),
                (4, "☑  gata"),
                (4, "•  a*b"),
                (5, "let a = 1;"),
                (8, " a    │    b "),
                (6, "citat"),
                (7, "")
            ]
        );
        assert_eq!(address("Local: http://localhost:5173/."), Some("http://localhost:5173/".into()));
        assert_eq!(address("vezi http://example.com"), None);
    }
}
