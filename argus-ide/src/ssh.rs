//! A project on another computer. ARGUS keeps a copy of its text here, so the
//! editor, search and agents work at full speed and nothing typed is lost when
//! the connection drops. Terminals, commands, Git and language services run
//! there. A file changed in both places is never overwritten: the owner picks.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
const MARK: &str = "ARGUS-SSH-1";
const FILES: usize = 20_000;
const BYTES: usize = 400_000_000;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    /// user@server, or a name from ~/.ssh/config.
    pub host: String,
    pub port: u16,
    pub path: String,
    /// The full path there, as that computer reports it.
    pub full: String,
    /// Digest of every file when both sides were last equal.
    base: BTreeMap<String, String>,
    pub services: Vec<String>,
}
/// Safe in any shell that knows single quotes.
fn quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}
/// Through the login shell, which knows the installed programs, then in sh.
fn login(script: &str) -> String {
    let script = format!("PATH=\"$PATH:$HOME/.local/bin:$HOME/.cargo/bin:$HOME/go/bin\"; export PATH; {script}");
    format!("exec \"$SHELL\" -lc {}", quote(&format!("exec sh -c {}", quote(&script))))
}
impl Place {
    pub fn parse(text: &str) -> Result<Self> {
        let text = text.trim();
        let (host, port, path) = if let Some(rest) = text.strip_prefix("ssh://") {
            let (server, path) = rest.split_once('/').context("Adaugă și calea proiectului")?;
            let (host, port) = match server.rsplit_once(':') {
                Some((h, p)) => (h, p.parse::<u16>().context("Port invalid")?),
                None => (server, 0),
            };
            (host, port, format!("/{path}"))
        } else {
            let (host, path) = text.split_once(':').context("Scrie utilizator@server:cale/proiect")?;
            (host, 0, path.trim_start_matches("~/").to_owned())
        };
        ensure!(
            !host.is_empty() && !host.starts_with('-') && host.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@".contains(c)),
            "Numele serverului nu este valid"
        );
        ensure!(!path.trim_matches('/').is_empty() && !path.starts_with('-') && !path.chars().any(char::is_control), "Calea proiectului nu este validă");
        Ok(Self { host: host.into(), port, path: path.trim_end_matches('/').into(), ..Default::default() })
    }
    pub fn load(home: &Path) -> Option<Self> {
        serde_json::from_slice(&fs::read(home.join("ssh.json")).ok()?).ok()
    }
    fn store(&self, home: &Path) -> Result<()> {
        directory(home)?;
        atomic(&home.join("ssh.json"), &serde_json::to_vec(self)?)
    }
    /// Where the copy lives. No spaces, so that addresses stay simple.
    fn folder(&self, base: &Path) -> PathBuf {
        let clean = |s: &str| s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '-' }).collect::<String>();
        let name = clean(self.path.rsplit('/').next().unwrap_or("proiect"));
        let mark = sha(format!("{}:{}:{}", self.host, self.port, self.path));
        base.join(clean(&self.host)).join(format!("{}-{}", name.trim_start_matches('.'), &mark[..8]))
    }
    fn options(&self) -> Vec<String> {
        let mut out = vec!["-oBatchMode=yes".to_owned(), "-oConnectTimeout=10".into(), "-oServerAliveInterval=15".into(), "-oServerAliveCountMax=3".into()];
        // One connection serves everything, so later commands start at once.
        let dir = recovery::base();
        let socket = dir.join("ssh-%C");
        if socket.as_os_str().len() < 60 && directory(&dir).is_ok() {
            out.extend(["-oControlMaster=auto".to_owned(), "-oControlPersist=60".into(), format!("-oControlPath={}", socket.display())]);
        }
        if self.port != 0 {
            out.push(format!("-p{}", self.port));
        }
        out
    }
    /// The arguments of ssh for one command that runs in the project.
    pub fn args(&self, command: &str, tty: bool) -> Vec<String> {
        let mut out = self.options();
        out.push(if tty { "-tt" } else { "-T" }.into());
        out.push(self.host.clone());
        let there = format!("cd {} && {command}", quote(&self.path));
        out.push(login(&there));
        out
    }
    pub fn shell(&self) -> Vec<String> {
        self.args("exec \"$SHELL\" -l", true)
    }
    pub fn git(&self, args: &[String]) -> Vec<String> {
        let words = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
        self.args(&format!("GIT_TERMINAL_PROMPT=0 git -c color.ui=false --no-pager {words}"), false)
    }
    /// Runs a short script there. Returns what it wrote after the mark.
    fn run(&self, script: &str, input: Vec<u8>, stop: &AtomicBool) -> Result<(Option<i32>, Vec<u8>)> {
        let mut args = self.options();
        args.extend(["-T".to_owned(), self.host.clone()]);
        args.push(format!("exec sh -c {}", quote(&format!("echo {MARK}; {script}"))));
        let mut child = Command::new("ssh")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .context("Programul ssh nu este instalat")?;
        let mut pipe = child.stdin.take().unwrap();
        std::thread::spawn(move || pipe.write_all(&input));
        let mut err = child.stderr.take().unwrap();
        let err = std::thread::spawn(move || {
            let mut s = vec![];
            let _ = err.by_ref().take(20_000).read_to_end(&mut s);
            String::from_utf8_lossy(&s).into_owned()
        });
        let out = child.stdout.take().unwrap();
        let out = std::thread::spawn(move || {
            let mut b = vec![];
            let _ = out.take(BYTES as u64 + 50_000_000).read_to_end(&mut b);
            b
        });
        let start = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait()? {
                break s;
            }
            if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(600) {
                unsafe { libc::kill(-(child.id() as i32), libc::SIGTERM) };
                let _ = child.wait();
                bail!("Sincronizarea a fost oprită");
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let raw = out.join().unwrap_or_default();
        if status.code() == Some(255) || status.code().is_none() {
            // A connection kept open by ssh may hold the error pipe.
            bail!("{}", explain(&self.host, &err.join().unwrap_or_default()));
        }
        let mark = format!("{MARK}\n");
        let at = raw.windows(mark.len()).position(|w| w == mark.as_bytes()).context("Serverul nu a răspuns cum trebuie")?;
        Ok((status.code(), raw[at + mark.len()..].to_vec()))
    }
    /// Every text-sized file of the project there, with its digest.
    fn listing(&mut self, stop: &AtomicBool) -> Result<BTreeMap<String, String>> {
        let probe = tools::service_names().iter().map(|s| quote(s)).collect::<Vec<_>>().join(" ");
        let ask = format!("for s in {probe}; do command -v \"$s\" >/dev/null 2>&1 && echo \"S $s\"; done; tsc --version 2>/dev/null");
        let script = format!(
            r#"cd {} 2>/dev/null || exit 71
command -v sha256sum >/dev/null || exit 72
echo "P $(pwd -P)"
({}) </dev/null 2>/dev/null
echo FILES
if [ "$(git rev-parse --is-inside-work-tree 2>/dev/null)" = true ]; then git ls-files -co --exclude-standard -z | sed -z 's#^#./#'
else find . \( -name .git -o -name target -o -name node_modules -o -name __pycache__ -o -name .venv -o -name venv \) -prune -o -type f -print0; fi |
xargs -0 -r sh -c 'find "$@" -maxdepth 0 -type f -size -4096k -print0 2>/dev/null; :' _ | xargs -0 -r sha256sum -- 2>/dev/null
echo END"#,
            quote(&self.path),
            login(&ask)
        );
        let (code, raw) = self.run(&script, vec![], stop)?;
        ensure!(code != Some(71), "Nu găsesc {} pe {}", self.path, self.host);
        ensure!(code != Some(72), "Serverul nu are programul sha256sum");
        let text = String::from_utf8_lossy(&raw);
        let (head, files) = text.split_once("\nFILES\n").context("Răspuns incomplet de la server")?;
        let files = files.strip_suffix("END\n").context("Lista fișierelor s-a întrerupt")?;
        self.services.clear();
        for l in head.lines() {
            if let Some(p) = l.strip_prefix("P ") {
                self.full = p.into();
            } else if let Some(s) = l.strip_prefix("S ").filter(|s| *s != "tsc") {
                self.services.push(s.into());
            } else if let Some(v) = l.strip_prefix("Version ") {
                if v.split('.').next().and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 7) {
                    self.services.push("tsc".into());
                }
            }
        }
        let mut out = BTreeMap::new();
        for l in files.lines() {
            // A line that starts with a backslash holds an escaped name.
            let Some((sum, name)) = l.split_once("  ./") else { continue };
            if sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()) && !name.contains('\u{fffd}') {
                out.insert(name.to_owned(), sum.to_owned());
            }
        }
        ensure!(out.len() <= FILES, "Proiectul are peste {FILES} de fișiere. Deschide un subdirector al lui");
        Ok(out)
    }
    fn fetch(&self, names: &[&String], stop: &AtomicBool) -> Result<Vec<Vec<u8>>> {
        let script = format!(
            r#"cd {} || exit 71; while IFS= read -r f; do if [ -f "$f" ]; then n=$(wc -c <"$f"); echo $((n)); head -c "$n" -- "$f"; else echo 0; fi; done"#,
            quote(&self.path)
        );
        let input = names.iter().map(|n| format!("./{n}\n")).collect::<String>().into_bytes();
        let (_, raw) = self.run(&script, input, stop)?;
        let mut r = BufReader::new(&raw[..]);
        names
            .iter()
            .map(|_| {
                let mut size = String::new();
                r.read_line(&mut size)?;
                let n = size.trim().parse::<usize>().context("Transfer întrerupt")?;
                ensure!(n <= raw.len(), "Transfer întrerupt");
                let mut b = vec![0; n];
                r.read_exact(&mut b).context("Transfer întrerupt")?;
                Ok(b)
            })
            .collect()
    }
    /// Writes one file there, only if it still has the expected content.
    fn put(&self, name: &str, expected: &str, data: Vec<u8>, stop: &AtomicBool) -> Result<bool> {
        let script = format!(
            r#"cd {} || exit 71; f={}; cur=; [ -e "$f" ] || [ -L "$f" ] && cur=$(sha256sum <"$f") && cur=${{cur%% *}}
[ "$cur" = {} ] || exit 73
d=$(dirname "$f"); mkdir -p "$d" && t=$(mktemp "$d/.argus-XXXXXX") || exit 74
cat >"$t"; got=$(sha256sum <"$t"); [ "${{got%% *}}" = {} ] || {{ rm -f "$t"; exit 75; }}
if [ -e "$f" ]; then chmod --reference="$f" "$t"; else chmod 644 "$t"; fi; mv -f "$t" "$f" || exit 74"#,
            quote(&self.path),
            quote(&format!("./{name}")),
            quote(expected),
            quote(&sha(&data))
        );
        match self.run(&script, data, stop)?.0 {
            Some(0) => Ok(true),
            Some(73) => Ok(false),
            Some(74) => bail!("Nu pot scrie {name} pe {}", self.host),
            _ => bail!("Trimiterea fișierului {name} s-a întrerupt"),
        }
    }
    fn remove(&self, name: &str, expected: &str, stop: &AtomicBool) -> Result<bool> {
        let script = format!(
            r#"cd {} || exit 71; f={}; [ -f "$f" ] || exit 0; cur=$(sha256sum <"$f"); [ "${{cur%% *}}" = {} ] || exit 73; rm -f "$f""#,
            quote(&self.path),
            quote(&format!("./{name}")),
            quote(expected)
        );
        Ok(self.run(&script, vec![], stop)?.0 == Some(0))
    }
}
fn explain(host: &str, err: &str) -> String {
    let hint = if err.contains("Permission denied") {
        format!("{host} nu te recunoaște. Rulează în terminal: ssh-copy-id {host}")
    } else if err.contains("Host key verification failed") {
        format!("Nu te-ai mai conectat la {host}. Rulează o dată în terminal: ssh {host}, apoi verifică și acceptă cheia serverului")
    } else {
        format!("{host} nu răspunde")
    };
    let last = err.lines().filter(|l| !l.trim().is_empty()).next_back().unwrap_or("");
    format!("{hint}\n{last}").trim().to_owned()
}
#[derive(Default)]
pub struct Outcome {
    place: Place,
    pulled: usize,
    pushed: usize,
    /// Changed in both places. The digest is the one from the server.
    conflicts: Vec<(String, String)>,
    /// Deleted here, still there.
    gone: Vec<String>,
}
fn digest(root: &Path, name: &str) -> Option<String> {
    fs::read(safe(root, name).ok()?).ok().map(sha)
}
fn sync(root: &Path, home: &Path, mut place: Place, stop: &AtomicBool) -> Result<Outcome> {
    let there = place.listing(stop)?;
    let mut out = Outcome::default();
    let mut names = there.keys().chain(place.base.keys()).cloned().collect::<BTreeSet<_>>();
    names.extend(list(root));
    let (mut pull, mut erase) = (vec![], vec![]);
    for name in names {
        // Names that ARGUS refuses stay only on the server.
        if safe(root, &name).is_err() || name.rsplit('/').next().is_some_and(|n| n.starts_with(".argus-")) {
            continue;
        }
        let (here, far, base) = (digest(root, &name), there.get(&name).cloned(), place.base.get(&name).cloned());
        if here == far {
            match here {
                Some(d) => drop(place.base.insert(name, d)),
                None => drop(place.base.remove(&name)),
            }
        } else if here == base {
            match far {
                Some(d) => pull.push((name, d, here)),
                None => erase.push(name),
            }
        } else if far == base {
            let Some(d) = here else {
                out.gone.push(name);
                continue;
            };
            let data = fs::read(safe(root, &name)?)?;
            ensure!(sha(&data) == d, "{name} se schimbă chiar acum. Încerc din nou.");
            if place.put(&name, far.as_deref().unwrap_or(""), data, stop)? {
                place.base.insert(name, d);
                out.pushed += 1;
                place.store(home)?;
            } else {
                out.conflicts.push((name, String::new()));
            }
        } else {
            out.conflicts.push((name, far.unwrap_or_default()));
        }
    }
    for part in pull.chunks(500) {
        let data = place.fetch(&part.iter().map(|p| &p.0).collect::<Vec<_>>(), stop)?;
        for ((name, want, here), data) in part.iter().zip(data) {
            // It changed on either side during the transfer. The next round sees it.
            if sha(&data) != *want || digest(root, name) != *here {
                continue;
            }
            let path = safe(root, name)?;
            fs::create_dir_all(path.parent().context("Cale invalidă")?)?;
            atomic(&path, &data)?;
            place.base.insert(name.clone(), want.clone());
            out.pulled += 1;
        }
        place.store(home)?;
    }
    for name in erase {
        let path = safe(root, &name)?;
        // The journal keeps what the server no longer has.
        if let Ok(text) = read(&path) {
            commit(root, home, "Șters pe server", vec![Change { path: name.clone(), before: Some(text), after: None }])?;
        } else {
            fs::remove_file(path)?;
        }
        place.base.remove(&name);
        out.pulled += 1;
    }
    place.store(home)?;
    out.place = place;
    Ok(out)
}
struct Work {
    rx: Receiver<Result<Outcome>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}
#[derive(Default)]
pub struct Session {
    pub place: Option<Place>,
    work: Option<Work>,
    /// Something here may differ from the server.
    due: bool,
    retry: Option<Instant>,
    offline: String,
    conflicts: Vec<(String, String)>,
    gone: Vec<String>,
    /// Runs on the server once the files are there.
    then: Option<String>,
}
impl App {
    pub(crate) fn ssh_open(&mut self) {
        self.ssh.place = Place::load(&self.home);
        self.ssh.due = self.ssh.place.is_some();
    }
    pub(crate) fn ssh_changed(&mut self) {
        self.ssh.due = self.ssh.place.is_some();
        self.ssh.retry = None;
    }
    /// Holds a command until the server has the saved files.
    pub(crate) fn ssh_waits(&mut self, command: &str) -> bool {
        if self.ssh.place.is_none() || (!self.ssh.due && self.ssh.work.is_none() && self.ssh.offline.is_empty()) {
            return false;
        }
        self.ssh.then = Some(command.into());
        self.ssh.retry = None;
        true
    }
    pub(crate) fn ssh_tick(&mut self) -> Result<bool> {
        let Some(place) = &self.ssh.place else { return Ok(false) };
        let Some(work) = &self.ssh.work else {
            if !self.ssh.due || self.ssh.retry.is_some_and(|t| t > Instant::now()) || self.render {
                return Ok(false);
            }
            let (tx, rx) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let (root, home, place, flag) = (self.root.clone(), self.home.clone(), place.clone(), stop.clone());
            std::thread::spawn(move || {
                let _ = tx.send(sync(&root, &home, place, &flag));
            });
            self.ssh.due = false;
            self.ssh.work = Some(Work { rx, stop });
            return Ok(true);
        };
        let Ok(result) = work.rx.try_recv() else { return Ok(false) };
        self.ssh.work = None;
        let host = place.host.clone();
        match result {
            Ok(o) => {
                if !self.ssh.offline.is_empty() {
                    self.report(&format!("Legătura cu {host} a revenit"));
                }
                self.ssh.offline.clear();
                self.ssh.place = Some(o.place);
                self.notice = match (o.pushed, o.pulled) {
                    (0, 0) => format!("La fel ca pe {host}"),
                    (p, 0) => format!("{} pe {host}", counted(p, "fișier trimis", "fișiere trimise")),
                    (0, p) => format!("{} de pe {host}", counted(p, "fișier adus", "fișiere aduse")),
                    (a, b) => format!("{host} · {a} trimise, {b} aduse"),
                };
                if o.pulled > 0 {
                    self.rescan();
                }
                let news = o.conflicts != self.ssh.conflicts || o.gone != self.ssh.gone;
                self.ssh.conflicts = o.conflicts;
                self.ssh.gone = o.gone;
                if news && !(self.ssh.conflicts.is_empty() && self.ssh.gone.is_empty()) {
                    let mut text = String::new();
                    for (n, _) in &self.ssh.conflicts {
                        text.push_str(&format!("{n} s-a schimbat și aici, și pe {host}. Nu am înlocuit nimic.\n"));
                    }
                    for n in &self.ssh.gone {
                        text.push_str(&format!("{n} este șters aici, dar încă există pe {host}.\n"));
                    }
                    self.report(&format!("{text}Alege din Proiect prin SSH ce păstrezi."));
                    self.show_dock = true;
                }
                if let Some(command) = self.ssh.then.take() {
                    self.preview.waiting = false;
                    ensure!(self.ssh.conflicts.is_empty(), "Alege întâi ce păstrezi din fișierele schimbate în ambele locuri");
                    self.preview_action(&format!("once:{command}"))?;
                }
            }
            Err(e) => {
                let why = format!("{e:#}");
                if self.ssh.offline != why {
                    self.report(&format!("{why}\nFișierele tale sunt salvate aici. Le trimit când revine legătura."));
                    self.show_dock = true;
                }
                self.ssh.offline = why;
                self.ssh.due = true;
                self.ssh.retry = Some(Instant::now() + Duration::from_secs(15));
                self.preview.waiting = false;
                if self.ssh.then.take().is_some() {
                    self.notice = format!("Comanda nu a pornit. {host} nu răspunde");
                }
            }
        }
        Ok(true)
    }
    pub(crate) fn ssh_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let mut items = vec![];
                if let Some(p) = &self.ssh.place {
                    items.push(("Sincronizează acum".to_owned(), "ssh:now".to_owned()));
                    for (i, (n, _)) in self.ssh.conflicts.iter().enumerate() {
                        items.push((format!("Schimbat în ambele locuri · {n}"), format!("ssh:conflict:{i}")));
                    }
                    if !self.ssh.gone.is_empty() {
                        items.push((format!("Șterge și pe {} · {}", p.host, counted(self.ssh.gone.len(), "fișier", "fișiere")), "ssh:gone".into()));
                    }
                }
                items.push(("+    Deschide un proiect de pe alt calculator…".into(), "ssh:ask".into()));
                let title = match &self.ssh.place {
                    Some(p) if self.ssh.offline.is_empty() => format!("{}:{}", p.host, p.path),
                    Some(p) => format!("{}:{} · fără legătură", p.host, p.path),
                    None => "Proiect prin SSH · ai nevoie de o cheie SSH pe acel calculator".into(),
                };
                self.menu(&title, items);
            }
            "ask" => self.ask("ssh", "utilizator@server:cale/proiect", ""),
            "open" => {
                let place = Place::parse(value)?;
                let base = PathBuf::from(std::env::var_os("HOME").context("Lipsește HOME")?).join("ARGUS-SSH");
                let folder = place.folder(&base);
                fs::create_dir_all(&folder)?;
                let folder = folder.canonicalize()?;
                let home = recovery::home_for(&recovery::base(), &folder);
                if Place::load(&home).is_none() {
                    place.store(&home)?;
                }
                return self.open_window(&folder);
            }
            "now" => {
                self.ssh_changed();
                self.notice = "Compar fișierele cu serverul".into();
            }
            "conflict" => {
                let i = value.parse::<usize>()?;
                let (name, far) = self.ssh.conflicts.get(i).context("Conflict încheiat")?.clone();
                let mut items = vec![(format!("Păstrează varianta mea pentru {name}"), format!("ssh:mine:{i}"))];
                items.insert(0, (if far.is_empty() { "Șterge-l și aici, ca pe server" } else { "Compară cu varianta de pe server" }.into(), format!("ssh:theirs:{i}")));
                self.menu("Fișier schimbat în ambele locuri", items);
            }
            // The next round then sees only the change made here.
            "mine" => {
                let (name, far) = self.ssh.conflicts.get(value.parse::<usize>()?).context("Conflict încheiat")?.clone();
                let place = self.ssh.place.as_mut().context("Proiect local")?;
                if far.is_empty() {
                    place.base.remove(&name);
                } else {
                    place.base.insert(name, far);
                }
                self.ssh_changed();
            }
            "theirs" => {
                ensure!(self.pending.is_none(), "Încheie întâi diferența deschisă");
                let (name, far) = self.ssh.conflicts.get(value.parse::<usize>()?).context("Conflict încheiat")?.clone();
                let place = self.ssh.place.clone().context("Proiect local")?;
                let after = if far.is_empty() {
                    None
                } else {
                    let data = place.fetch(&[&name], &AtomicBool::new(false))?.remove(0);
                    Some(String::from_utf8(data).context("Fișierul nu este text. Păstrează varianta ta sau schimbă-l pe server")?)
                };
                let before = disk(&safe(&self.root, &name)?)?;
                self.pending = Some(Pending { title: format!("De pe {}", place.host), changes: vec![Change { path: name, before, after }], top: 0 });
            }
            "gone" => {
                let place = self.ssh.place.clone().context("Proiect local")?;
                let names = std::mem::take(&mut self.ssh.gone);
                for n in &names {
                    let known = place.base.get(n).cloned().unwrap_or_default();
                    ensure!(place.remove(n, &known, &AtomicBool::new(false))?, "{n} s-a schimbat între timp pe server");
                }
                log(&self.home, "ssh-delete", &names.join(" "))?;
                self.ssh_changed();
            }
            _ => bail!("Acțiune SSH necunoscută"),
        }
        self.dirty();
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Child;
    impl App {
        fn output_text(&self) -> String {
            self.output.iter().cloned().collect::<Vec<_>>().join("\n")
        }
    }
    struct Server(Child);
    impl Drop for Server {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    #[test]
    fn addresses_and_quotes() -> Result<()> {
        let p = Place::parse("ana@casa.local:~/lucru/app/")?;
        assert_eq!((p.host.as_str(), p.path.as_str(), p.port), ("ana@casa.local", "lucru/app", 0));
        let p = Place::parse("ssh://ana@casa:2222/srv/app")?;
        assert_eq!((p.host.as_str(), p.path.as_str(), p.port), ("ana@casa", "/srv/app", 2222));
        for bad in ["-oProxyCommand=x:y", "a b:c", "gazda", "gazda:", "gazda:-x", "ssh://a:b/c", "$(id):x"] {
            assert!(Place::parse(bad).is_err(), "{bad}");
        }
        assert_eq!(quote("a'b $(c)"), "'a'\\''b $(c)'");
        let place = Place { path: "x'; touch rau; '".into(), host: "h".into(), ..Default::default() };
        let last = place.args("true", false).pop().unwrap();
        let out = Command::new("sh").args(["-c", &last]).env("SHELL", "/bin/echo").output()?;
        let inner = String::from_utf8(out.stdout)?;
        let out = Command::new("sh").args(["-c", inner.strip_prefix("-lc ").unwrap()]).current_dir(std::env::temp_dir()).output()?;
        let told = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(told.contains("touch rau;") && !std::env::temp_dir().join("rau").exists(), "{told}");
        Ok(())
    }
    /// A real server on this computer, with its own keys and port.
    #[test]
    #[ignore = "are nevoie de sshd și de un ssh pregătit prin PATH"]
    fn a_project_on_a_real_server() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-ssh-{}", unique()));
        let (far, home) = (dir.join("la distanta/pro'iect"), dir.join("stare"));
        fs::create_dir_all(far.join("src"))?;
        directory(&home)?;
        let run = |exe: &str, args: &[&str]| -> Result<()> {
            ensure!(Command::new(exe).args(args).stdout(Stdio::null()).status()?.success(), "{exe}");
            Ok(())
        };
        let key = |n: &str| dir.join(n).to_string_lossy().into_owned();
        run("ssh-keygen", &["-qt", "ed25519", "-N", "", "-f", &key("gazda")])?;
        run("ssh-keygen", &["-qt", "ed25519", "-N", "", "-f", &key("eu")])?;
        fs::copy(key("eu.pub"), key("primite"))?;
        fs::create_dir_all("/run/sshd")?;
        let port = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        let start = || -> Result<Server> {
            let child = Command::new("/usr/sbin/sshd")
                .args(["-D", "-e", "-f", "/dev/null", "-p", &port.to_string(), "-h", &key("gazda")])
                .args(["-oListenAddress=127.0.0.1", "-oStrictModes=no", "-oPasswordAuthentication=no", "-oUsePAM=no", "-oPidFile=none"])
                .arg(format!("-oAuthorizedKeysFile={}", key("primite")))
                .stderr(Stdio::null())
                .spawn()?;
            let start = Instant::now();
            while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
                ensure!(start.elapsed() < Duration::from_secs(5), "sshd nu pornește");
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(Server(child))
        };
        // ssh takes no other configuration in this test than its own.
        let bin = dir.join("bin");
        fs::create_dir_all(&bin)?;
        fs::write(bin.join("ssh"), format!("#!/bin/sh\nexec /usr/bin/ssh -F /dev/null -oStrictHostKeyChecking=no -oUserKnownHostsFile=/dev/null -oLogLevel=ERROR -oControlMaster=no -oControlPath=none -i {} \"$@\"\n", key("eu")))?;
        fs::set_permissions(bin.join("ssh"), std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        std::env::set_var("PATH", format!("{}:{}", bin.display(), std::env::var("PATH")?));
        fs::write(far.join("main.py"), "from src.a import f\nprint(f(2))\n")?;
        fs::write(far.join("src/a.py"), "def f(x):\n    return x + 1\n")?;
        fs::write(far.join("poza.bin"), [0u8, 255, 10, 13, 0])?;
        fs::write(far.join("-ciudat .txt"), "da\n")?;
        fs::set_permissions(far.join("main.py"), std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        run("git", &["-C", far.to_str().unwrap(), "init", "-qb", "main"])?;
        let user = String::from_utf8(Command::new("id").arg("-un").output()?.stdout)?;
        let place = Place::parse(&format!("ssh://{}@127.0.0.1:{port}{}", user.trim(), far.display()))?;
        let root = place.folder(&dir.join("copii"));
        fs::create_dir_all(&root)?;
        let root = root.canonicalize()?;
        place.store(&home)?;
        let mut server = start()?;
        let mut app = App::new(root.clone(), true, true)?;
        app.render = false;
        app.home = home.clone();
        app.ssh_open();
        fn wait(app: &mut App) -> Result<()> {
            let start = Instant::now();
            while app.ssh.due || app.ssh.work.is_some() {
                app.ssh_tick()?;
                ensure!(start.elapsed() < Duration::from_secs(20), "Fără răspuns: {}", app.ssh.offline);
                if !app.ssh.offline.is_empty() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        }
        wait(&mut app)?;
        assert_eq!(app.ssh.offline, "");
        for n in ["main.py", "src/a.py", "poza.bin", "-ciudat .txt"] {
            assert_eq!(fs::read(root.join(n))?, fs::read(far.join(n))?, "{n}");
        }
        // Saved here, it is there, with its permissions.
        app.open("main.py")?;
        let text = app.doc().text.replace("f(2)", "f(41)");
        app.doc_mut().replace_all_undo(text, 0);
        app.save(false)?;
        app.preview_action("once:pwd; python3 main.py; echo $SSH_CONNECTION")?;
        let begin = Instant::now();
        while app.preview.finished("pwd; python3 main.py; echo $SSH_CONNECTION") != Some(true) {
            app.ssh_tick()?;
            app.preview_poll()?;
            ensure!(begin.elapsed() < Duration::from_secs(20), "Comanda nu s-a încheiat: {:?}", app.preview.output);
            std::thread::sleep(Duration::from_millis(5));
        }
        let text = app.preview.output.iter().cloned().collect::<Vec<_>>().join("\n");
        assert!(text.contains("pro'iect") && text.contains("42") && text.contains("127.0.0.1"), "{text}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(far.join("main.py"))?.permissions().mode() & 0o777, 0o755);
        // The same file changed in both places: nothing is replaced.
        fs::write(far.join("src/a.py"), "def f(x):\n    return x + 100\n")?;
        fs::write(root.join("src/a.py"), "def f(x):\n    return x + 7\n")?;
        app.ssh_action("now")?;
        wait(&mut app)?;
        assert_eq!(app.ssh.conflicts.len(), 1);
        assert!(fs::read_to_string(far.join("src/a.py"))?.contains("100") && fs::read_to_string(root.join("src/a.py"))?.contains("+ 7"));
        app.ssh_action("theirs:0")?;
        assert!(app.pending.as_ref().unwrap().changes[0].after.as_ref().unwrap().contains("100"));
        app.pending = None;
        app.ssh_action("mine:0")?;
        wait(&mut app)?;
        assert!(app.ssh.conflicts.is_empty() && fs::read_to_string(far.join("src/a.py"))?.contains("+ 7"));
        // Without a connection the work continues here, and arrives later.
        drop(server);
        fs::write(root.join("nou.txt"), "scris fără legătură\n")?;
        app.ssh_action("now")?;
        wait(&mut app)?;
        assert!(app.ssh.offline.contains("nu răspunde") && root.join("nou.txt").exists());
        server = start()?;
        app.ssh.offline.clear();
        app.ssh_action("now")?;
        wait(&mut app)?;
        assert_eq!(fs::read_to_string(far.join("nou.txt"))?, "scris fără legătură\n");
        // Deleted there, it goes from here too. Deleted here, it waits for a choice.
        fs::remove_file(far.join("nou.txt"))?;
        fs::remove_file(root.join("-ciudat .txt"))?;
        app.ssh_action("now")?;
        wait(&mut app)?;
        assert!(!root.join("nou.txt").exists() && far.join("-ciudat .txt").exists());
        app.ssh_action("gone")?;
        wait(&mut app)?;
        assert!(!far.join("-ciudat .txt").exists());
        // Git and the language service of the other computer.
        app.remote_action("state")?;
        let begin = Instant::now();
        while app.remote.is_some() {
            app.remote_poll()?;
            ensure!(begin.elapsed() < Duration::from_secs(10), "Git");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.output_text().contains("## No commits yet on main"), "{}", app.output_text());
        app.open("src/a.py")?;
        app.doc_mut().replace_all_undo("def f(x):\n    return x + necunoscut\n".into(), 0);
        app.save(false)?;
        wait(&mut app)?;
        if let Some(s) = app.ssh.place.clone().unwrap().services.iter().find(|s| s.contains("pyright")) {
            app.language_command("start", s)?;
            let begin = Instant::now();
            loop {
                app.lang_tick()?;
                if app.lang.problem_text().contains("necunoscut") {
                    break;
                }
                ensure!(begin.elapsed() < Duration::from_secs(60), "Fără diagnostic");
                std::thread::sleep(Duration::from_millis(10));
            }
            println!("diagnostic primit prin SSH de la {s}");
        }
        drop(app);
        drop(server);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
