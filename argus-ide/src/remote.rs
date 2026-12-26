//! Git with other computers: the installed git program brings the owner's keys
//! and helpers. Nothing is sent before the exact commits were shown, history is
//! never forced, and the window does not wait for the network.
use super::*;
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
    Arc,
};
const LIMIT: Duration = Duration::from_secs(600);
type After = fn(&mut App, String) -> Result<()>;
pub struct Task {
    name: &'static str,
    rx: Receiver<Result<String>>,
    stop: Arc<AtomicBool>,
    after: After,
}
impl Drop for Task {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
fn drain(src: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut out = vec![];
        let _ = src.take(4_000_000).read_to_end(&mut out);
        String::from_utf8_lossy(&out).into_owned()
    })
}
pub(crate) fn git(root: &Path, args: &[String], stop: &AtomicBool) -> Result<(String, String)> {
    let mut command = Command::new("git");
    command.args(["-c", "core.fsmonitor=false", "-c", "color.ui=false", "--no-pager"]).args(args);
    run(command, root, stop)
}
fn run(mut command: Command, root: &Path, stop: &AtomicBool) -> Result<(String, String)> {
    let mut child = command
        .current_dir(root)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_SSH_COMMAND", "ssh -oBatchMode=yes")
        .env("LC_ALL", "C.UTF-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0)
        .spawn()
        .context("Programul git nu este instalat")?;
    let (out, err) = (drain(child.stdout.take().unwrap()), drain(child.stderr.take().unwrap()));
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if stop.load(Ordering::Acquire) || start.elapsed() > LIMIT {
            unsafe { libc::kill(-(child.id() as i32), libc::SIGTERM) };
            let _ = child.wait();
            bail!("Operația Git a fost oprită");
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    ensure!(status.success(), "{}", explain(&err));
    Ok((out.trim().to_owned(), err.trim().to_owned()))
}
fn explain(err: &str) -> String {
    let hint = if err.contains("could not read Username") || err.contains("Permission denied") || err.contains("Authentication failed") {
        "Contul nu este conectat în git. Configurează o cheie SSH sau un credential helper în terminal."
    } else if err.contains("Not possible to fast-forward") || err.contains("Need to specify how to reconcile") || err.contains("divergent") {
        "Ramura locală și cea de pe server au mers în direcții diferite. Alege Unește ramura de pe server."
    } else if err.contains("non-fast-forward") || err.contains("fetch first") {
        "Pe server există lucruri noi. Adu-le întâi, apoi trimite din nou."
    } else if err.contains("Could not resolve host") || err.contains("Connection timed out") {
        "Serverul nu răspunde. Verifică rețeaua."
    } else if err.contains("would be overwritten") {
        "Ai modificări locale în aceleași fișiere. Fă commit sau pune-le deoparte."
    } else {
        ""
    };
    let last = err
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(6)
        .collect::<Vec<_>>()
        .join("\n");
    format!("{hint}\n{last}").trim().to_owned()
}
fn own(args: &[&str]) -> Vec<String> {
    args.iter().map(|s| (*s).to_owned()).collect()
}
/// The page that opens a pull request, for the common hosts.
fn request_page(remote: &str, branch: &str) -> Option<String> {
    let address = remote.trim().trim_end_matches(".git");
    let place = match address.split_once("://") {
        Some((kind, rest)) => {
            let rest = rest.rsplit_once('@').map_or(rest, |p| p.1);
            matches!(kind, "https" | "ssh").then(|| rest.to_owned())?
        }
        None => address.split_once('@')?.1.replacen(':', "/", 1),
    };
    let clean = |s: &str| s.chars().all(|c| c.is_alphanumeric() || "-_./#+".contains(c));
    if !clean(&place) || !clean(branch) || branch.contains("..") {
        return None;
    }
    let branch = branch.replace('#', "%23").replace('+', "%2B");
    let host = place.split('/').next()?;
    Some(if host.contains("gitlab") {
        format!("https://{place}/-/merge_requests/new?merge_request%5Bsource_branch%5D={branch}")
    } else {
        format!("https://{place}/compare/{branch}?expand=1")
    })
}
impl App {
    fn remote_run(&mut self, name: &'static str, steps: Vec<Vec<String>>, after: After) -> Result<()> {
        ensure!(self.remote.is_none(), "Altă operație Git este în curs");
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (root, flag, there) = (self.root.clone(), stop.clone(), self.ssh.place.clone());
        std::thread::spawn(move || {
            let run = || -> Result<String> {
                let mut out = vec![];
                let mut told = String::new();
                for s in &steps {
                    let (text, note) = match &there {
                        Some(p) => {
                            let mut c = Command::new("ssh");
                            c.args(p.git(s));
                            run(c, &root, &flag)?
                        }
                        None => git(&root, s, &flag)?,
                    };
                    out.push(text);
                    told = note;
                }
                // Git tells the outcome of a transfer on its second channel.
                Ok(if out.iter().all(String::is_empty) { told } else { out.join("\u{1}") })
            };
            let _ = tx.send(run());
        });
        self.notice = format!("{name}…");
        self.remote = Some(Task {
            name,
            rx,
            stop,
            after,
        });
        Ok(())
    }
    pub(crate) fn remote_poll(&mut self) -> Result<bool> {
        let Some(t) = &self.remote else {
            return Ok(false);
        };
        let Ok(result) = t.rx.try_recv() else {
            return Ok(false);
        };
        let (name, after) = (t.name, t.after);
        self.remote = None;
        self.ssh_changed();
        match result.and_then(|text| after(self, text)) {
            Ok(()) => log(&self.home, "git-remote", name)?,
            Err(e) => {
                self.report(&format!("{name}\n{e}"));
                self.notice = format!("{name} · nereușit");
                self.show_dock = true;
            }
        }
        Ok(true)
    }
    fn remote_done(&mut self, text: String) -> Result<()> {
        self.report(text.replace('\u{1}', "\n").trim());
        self.show_dock = true;
        self.notice = "Git · încheiat".into();
        self.rescan();
        if self.pane == "git" {
            self.action("side:git")?;
        }
        Ok(())
    }
    fn settled(&self) -> Result<()> {
        ensure!(
            !self.docs.iter().any(Doc::dirty) && self.pending.is_none(),
            "Salvează fișierele și încheie diferența deschisă"
        );
        Ok(())
    }
    pub(crate) fn remote_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => self.menu(
                "Git la distanță",
                [
                    ("Stare față de server", "state"),
                    ("Verifică ce este nou, fără să schimbi fișiere", "fetch"),
                    ("Adu modificările de pe server", "pull"),
                    ("Unește ramura de pe server", "merge"),
                    ("Trimite commiturile tale", "push"),
                    ("Deschide pagina pentru pull request", "request"),
                    ("Istoric commituri", "log"),
                    ("Pune deoparte modificările", "stash"),
                    ("Readu modificările puse deoparte", "unstash"),
                    ("Conectează un server", "add"),
                    ("Copii de lucru separate (worktree)", "trees"),
                    ("Copie de lucru nouă", "tree"),
                ]
                .iter()
                .map(|(t, k)| ((*t).into(), format!("remote:{k}")))
                .collect(),
            ),
            "stop" => {
                self.remote = None;
                self.notice = "Operația Git a fost oprită".into();
            }
            "state" => self.remote_run("Stare Git", vec![own(&["status", "--short", "--branch"]), own(&["remote", "-v"])], |a, t| {
                a.remote_done(t)
            })?,
            "fetch" => self.remote_run(
                "Verificare server",
                vec![own(&["fetch", "--prune"]), own(&["status", "--short", "--branch", "--untracked-files=no"])],
                |a, t| a.remote_done(t.split('\u{1}').nth(1).unwrap_or("").into()),
            )?,
            "pull" => {
                self.settled()?;
                self.remote_run("Aducere de pe server", vec![own(&["pull", "--ff-only"])], App::remote_done)?
            }
            "merge" => {
                self.settled()?;
                self.remote_run(
                    "Unire cu serverul",
                    vec![own(&["fetch"]), own(&["merge", "--no-edit", "@{upstream}"])],
                    App::remote_done,
                )?
            }
            "push" => self.remote_run(
                "Pregătire trimitere",
                vec![
                    own(&["symbolic-ref", "--short", "HEAD"]),
                    own(&["rev-parse", "HEAD"]),
                    own(&["remote"]),
                    // Only what no server branch holds yet.
                    own(&["log", "--oneline", "--max-count=40", "HEAD", "--not", "--remotes"]),
                ],
                |a, t| {
                    let part = t.split('\u{1}').collect::<Vec<_>>();
                    let (branch, head) = (part[0], part[1]);
                    let remotes = part[2].lines().collect::<Vec<_>>();
                    ensure!(!remotes.is_empty(), "Niciun server conectat. Alege Conectează un server.");
                    let list = part.get(3).copied().unwrap_or("");
                    if list.is_empty() {
                        a.notice = "Serverul are deja toate commiturile".into();
                        return Ok(());
                    }
                    a.report(&format!("Commituri care vor fi trimise din {branch}\n{list}"));
                    a.show_dock = true;
                    let n = list.lines().count();
                    let mut items = vec![("Renunță".into(), "dismiss".into())];
                    items.extend(remotes.iter().map(|r| (format!("Trimite {n} commituri · {branch} pe {r}"), format!("remote:send:{r}:{head}:{branch}"))));
                    a.menu("Trimiterea este vizibilă celor care au acces la server", items);
                    Ok(())
                },
            )?,
            "send" => {
                let part = value.splitn(3, ':').collect::<Vec<_>>();
                ensure!(
                    part.len() == 3 && part[1].len() >= 40 && part[1].bytes().all(|b| b.is_ascii_hexdigit()) && !part[0].starts_with('-'),
                    "Trimitere invalidă"
                );
                // The confirmed commit is sent even if the branch moved since.
                let target = format!("{}:refs/heads/{}", part[1], part[2]);
                self.remote_run(
                    "Trimitere pe server",
                    vec![
                        own(&["push", "--porcelain", part[0], &target]),
                        own(&["branch", &format!("--set-upstream-to={}/{}", part[0], part[2]), part[2]]),
                    ],
                    App::remote_done,
                )?
            }
            "request" => self.remote_run(
                "Pagină pull request",
                vec![own(&["symbolic-ref", "--short", "HEAD"]), own(&["remote", "get-url", "origin"])],
                |a, t| {
                    let (branch, url) = t.split_once('\u{1}').context("Lipsește serverul origin")?;
                    let page = request_page(url, branch).context("Adresa serverului nu are o pagină cunoscută")?;
                    a.report(&format!("Pull request · {page}"));
                    let mut child = Command::new("xdg-open").arg(&page).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
                    std::thread::spawn(move || child.wait());
                    Ok(())
                },
            )?,
            "log" => self.remote_run(
                "Istoric Git",
                vec![own(&["log", "--graph", "--all", "--max-count=300", "--date=short", "--format=%h %ad %an%d · %s"])],
                App::remote_done,
            )?,
            "stash" => {
                self.settled()?;
                self.remote_run("Modificări puse deoparte", vec![own(&["stash", "push", "--include-untracked"])], App::remote_done)?
            }
            "unstash" => {
                self.settled()?;
                self.remote_run("Modificări readuse", vec![own(&["stash", "pop"])], App::remote_done)?
            }
            "add" => self.ask("remote", "Adresa serverului Git (https sau git@…)", ""),
            "connect" => {
                let url = value.trim();
                ensure!(
                    (url.starts_with("https://") || url.starts_with("ssh://") || url.starts_with("git@") || Path::new(url).is_absolute())
                        && !url.chars().any(|c| c.is_control() || c.is_whitespace()),
                    "Folosește o adresă https, ssh sau git@"
                );
                self.remote_run("Conectare server", vec![own(&["remote", "add", "origin", url]), own(&["fetch", "origin"])], App::remote_done)?
            }
            "trees" => self.remote_run("Copii de lucru", vec![own(&["worktree", "list"])], App::remote_done)?,
            "tree" => self.ask("remotetree", "Numele ramurii pentru copia nouă", ""),
            "newtree" => {
                let name = value.trim();
                ensure!(
                    !name.is_empty() && name.len() <= 100 && !name.starts_with(['-', '.', '/']) && !name.contains("..")
                        && name.chars().all(|c| c.is_alphanumeric() || "-_./".contains(c)),
                    "Folosește litere, cifre, liniuță și /"
                );
                let base = self.root.file_name().context("Director fără nume")?.to_string_lossy().into_owned();
                let dir = self.root.with_file_name(format!("{base}-{}", name.replace('/', "-")));
                ensure!(!dir.exists(), "{} există deja", dir.display());
                let path = dir.to_str().context("Cale fără UTF-8")?.to_owned();
                self.remote_run("Copie de lucru", vec![own(&["worktree", "add", "-b", name, &path])], App::remote_done)?
            }
            _ => bail!("Operație Git necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(root: &Path, args: &[&str]) -> Result<String> {
        Ok(git(root, &own(args), &AtomicBool::new(false))?.0)
    }
    fn wait(app: &mut App) -> Result<()> {
        let start = Instant::now();
        while app.remote.is_some() {
            ensure!(start.elapsed() < Duration::from_secs(20), "Blocaj");
            app.remote_poll()?;
            std::thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
    #[test]
    fn send_receive_and_diverge_with_a_real_server() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-remote-{}", unique()));
        let (server, one, two, home) = (dir.join("server.git"), dir.join("unu"), dir.join("doi"), dir.join("state"));
        for d in [&dir, &server, &one, &home] {
            directory(d)?;
        }
        run(&server, &["init", "--bare", "-b", "main"])?;
        run(&one, &["init", "-b", "main"])?;
        let identity = |d: &Path| -> Result<()> {
            run(d, &["config", "user.name", "Test"])?;
            run(d, &["config", "user.email", "test@localhost"])?;
            Ok(())
        };
        identity(&one)?;
        let save = |d: &Path, file: &str, text: &str| -> Result<()> {
            atomic(&d.join(file), text.as_bytes())?;
            run(d, &["add", "."])?;
            run(d, &["commit", "-m", text.trim()])?;
            Ok(())
        };
        save(&one, "a.txt", "primul\n")?;
        let mut app = App::new(one.clone(), true, true)?;
        app.home = home;
        app.remote_action("push")?;
        wait(&mut app)?;
        assert!(app.notice.contains("nereușit"));
        app.remote_action(&format!("connect:{}", server.display()))?;
        wait(&mut app)?;
        app.remote_action("push")?;
        wait(&mut app)?;
        // Nothing leaves before the owner confirms the listed commits.
        assert!(run(&server, &["rev-parse", "main"]).is_err());
        let send = app.query.take().context("Meniu")?.items.pop().unwrap();
        let head = run(&one, &["rev-parse", "HEAD"])?;
        assert_eq!(send.1, format!("remote:send:origin:{head}:main"));
        app.action(&send.1)?;
        wait(&mut app)?;
        assert_eq!(run(&server, &["rev-parse", "main"])?, head);
        run(&dir, &["clone", server.to_str().unwrap(), "doi"])?;
        identity(&two)?;
        save(&two, "b.txt", "al doilea\n")?;
        run(&two, &["push"])?;
        app.remote_action("pull")?;
        wait(&mut app)?;
        assert!(one.join("b.txt").is_file() && app.files.contains(&"b.txt".to_owned()));
        // Both sides move: the refused step names the way out, then merges.
        save(&two, "c.txt", "al treilea\n")?;
        run(&two, &["push"])?;
        save(&one, "d.txt", "al patrulea\n")?;
        app.remote_action("pull")?;
        wait(&mut app)?;
        assert!(app.notice.contains("nereușit") && !one.join("c.txt").exists());
        app.remote_action("merge")?;
        wait(&mut app)?;
        assert!(one.join("c.txt").is_file() && one.join("d.txt").is_file());
        app.remote_action("newtree:proba/noua")?;
        wait(&mut app)?;
        assert!(dir.join("unu-proba-noua/a.txt").is_file());
        assert!(app.remote_action("newtree:../rau").is_err());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn request_pages() {
        let page = |r, b| request_page(r, b);
        assert_eq!(page("git@github.com:a/b.git", "x/y").unwrap(), "https://github.com/a/b/compare/x/y?expand=1");
        assert_eq!(page("https://user:secret@github.com/a/b.git", "m").unwrap(), "https://github.com/a/b/compare/m?expand=1");
        assert!(page("https://gitlab.com/a/b", "m").unwrap().contains("merge_requests/new"));
        assert_eq!(page("file:///tmp/x", "m"), None);
        assert_eq!(page("https://github.com/a/b?x=1", "m"), None);
    }
}
