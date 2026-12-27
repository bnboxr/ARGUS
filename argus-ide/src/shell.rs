//! Links every terminal command to its result. The shell marks where a command
//! starts and ends, as other terminals also expect (OSC 133). The marks only
//! describe; they never start anything.
use super::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
const KEPT: usize = 200;
const OUTPUT: usize = 200_000;
const BASH: &str = r#"[ -r ~/.bashrc ] && . ~/.bashrc
__argus_seen=$(HISTTIMEFORMAT= builtin history 1)
__argus_start() {
  local line=$(HISTTIMEFORMAT= builtin history 1)
  local name=
  [ "$line" != "$__argus_seen" ] && name=$(printf '%s' "$line" | command sed '1s/^ *[0-9]*[* ] *//')
  printf '\033]133;C;%s\007' "${name//[[:cntrl:]]/ }"
}
__argus_done() {
  local code=$?
  __argus_seen=$(HISTTIMEFORMAT= builtin history 1)
  printf '\033]133;D;%s\007\033]133;A\007' "$code"
  return $code
}
PS0='$(__argus_start)'"$PS0"
if [ "${BASH_VERSINFO[0]}" -ge 5 ]; then
  PROMPT_COMMAND=(__argus_done "${PROMPT_COMMAND[@]}")
else
  PROMPT_COMMAND="__argus_done${PROMPT_COMMAND:+;$PROMPT_COMMAND}"
fi
"#;
const ZSHENV: &str = "ZDOTDIR=${ARGUS_ZDOTDIR:-$HOME}\n[[ -r $ZDOTDIR/.zshenv ]] && . $ZDOTDIR/.zshenv\nARGUS_ZDOTDIR=$ZDOTDIR\nZDOTDIR=$ARGUS_SHELL\n";
const ZSHRC: &str = r#"ZDOTDIR=$ARGUS_ZDOTDIR
[[ -r $ZDOTDIR/.zshrc ]] && . $ZDOTDIR/.zshrc
__argus_start() { printf '\033]133;C;%s\007' "${1//[[:cntrl:]]/ }" }
__argus_done() { printf '\033]133;D;%s\007\033]133;A\007' "$?" }
autoload -Uz add-zsh-hook
add-zsh-hook preexec __argus_start
precmd_functions=(__argus_done $precmd_functions)
"#;
const FISH: &str = r"function __argus_start --on-event fish_preexec; printf '\033]133;C;%s\007' (string replace -ra '[[:cntrl:]]' ' ' -- $argv[1]); end; function __argus_done --on-event fish_postexec; printf '\033]133;D;%s\007' $status; end";
fn leaf(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}
/// Program, arguments and variables for a shell that marks its commands.
pub fn setup(shell: &str, home: &Path) -> Result<(Vec<String>, Vec<(&'static str, String)>)> {
    let dir = home.join("shell");
    let write = |name: &str, text: &str| -> Result<()> {
        directory(&dir)?;
        atomic(&dir.join(name), text.as_bytes())
    };
    let plain = Ok((vec!["-i".into()], vec![]));
    match leaf(shell) {
        "bash" => {
            write("bashrc", BASH)?;
            Ok((vec!["--init-file".into(), dir.join("bashrc").display().to_string(), "-i".into()], vec![]))
        }
        "zsh" => {
            write(".zshenv", ZSHENV)?;
            write(".zshrc", ZSHRC)?;
            let own = std::env::var("ZDOTDIR").or_else(|_| std::env::var("HOME")).unwrap_or_default();
            let here = dir.display().to_string();
            Ok((vec!["-i".into()], vec![("ZDOTDIR", here.clone()), ("ARGUS_SHELL", here), ("ARGUS_ZDOTDIR", own)]))
        }
        "fish" => Ok((vec!["-i".into(), "-C".into(), FISH.into()], vec![])),
        _ => plain,
    }
}
/// Shells the computer allows, the usual one first.
pub fn installed() -> Vec<String> {
    let mut out = std::env::var("SHELL").into_iter().collect::<Vec<_>>();
    let list = fs::read_to_string("/etc/shells").unwrap_or_default();
    for s in list.lines().map(str::trim).filter(|l| l.starts_with('/')) {
        if Path::new(s).is_file() && !out.iter().any(|o| leaf(o) == leaf(s)) {
            out.push(s.into());
        }
    }
    out
}
#[derive(Clone)]
pub struct Ran {
    pub text: String,
    pub code: Option<i32>,
    pub took: Duration,
    pub output: String,
}
#[derive(Default)]
pub struct Track {
    pub done: VecDeque<Ran>,
    /// Text and start of the command that runs now.
    pub now: Option<(String, Instant)>,
    raw: Vec<u8>,
    state: u8,
    osc: Vec<u8>,
}
impl Track {
    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            match (self.state, b) {
                (0, 0x1b) => self.state = 1,
                (0, _) => {
                    if self.now.is_some() && (b >= 0x20 || matches!(b, b'\n' | b'\r' | b'\t')) {
                        self.raw.push(b);
                        if self.raw.len() > OUTPUT * 2 {
                            self.raw.drain(..OUTPUT);
                        }
                    }
                }
                (1, b'[') => self.state = 2,
                (1, b']') => {
                    self.state = 3;
                    self.osc.clear();
                }
                (1, b'(' | b')' | b'#') => self.state = 5,
                (1 | 5, _) => self.state = 0,
                (2, 0x40..=0x7e) => self.state = 0,
                (2, _) => {}
                (3, 0x07) => {
                    self.state = 0;
                    self.mark();
                }
                (3, 0x1b) => self.state = 4,
                (3, _) => {
                    if self.osc.len() < 8192 {
                        self.osc.push(b);
                    }
                }
                _ => {
                    self.state = 0;
                    self.mark();
                }
            }
        }
    }
    fn mark(&mut self) {
        let osc = std::mem::take(&mut self.osc);
        let Some(m) = osc.strip_prefix(b"133;") else { return };
        let rest = String::from_utf8_lossy(m.get(2..).unwrap_or(b"")).into_owned();
        match m.first() {
            Some(b'C') => {
                self.raw.clear();
                self.now = Some((rest.trim().to_owned(), Instant::now()));
            }
            Some(b'D') => {
                let Some((text, begun)) = self.now.take() else { return };
                let raw = std::mem::take(&mut self.raw);
                if text.is_empty() {
                    return;
                }
                // A progress line is rewritten in place. Its last form remains.
                let output = String::from_utf8_lossy(&raw)
                    .split('\n')
                    .map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("").to_owned())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.done.push_back(Ran { text, code: rest.parse().ok(), took: begun.elapsed(), output });
                if self.done.len() > KEPT {
                    self.done.pop_front();
                }
            }
            _ => {}
        }
    }
}
fn verdict(r: &Ran) -> String {
    let mark = match r.code {
        Some(0) => "✓".into(),
        Some(c) => format!("× cod {c}"),
        None => "•".into(),
    };
    format!("{mark}   {}   ·   {:.1} s", r.text.chars().take(160).collect::<String>(), r.took.as_secs_f64())
}
impl App {
    fn track(&self) -> Option<Arc<Mutex<Track>>> {
        self.work.terms.get(self.work.idx).map(|t| t.track.clone())
    }
    /// The end of the last command, for the title of the terminal.
    pub(crate) fn shell_line(&self) -> String {
        let Some(t) = self.track() else { return String::new() };
        let t = t.lock().unwrap();
        match &t.now {
            Some((text, begun)) if !text.is_empty() => {
                format!("…   {}   ·   {} s", text.chars().take(80).collect::<String>(), begun.elapsed().as_secs())
            }
            _ => t.done.back().map(verdict).unwrap_or_default(),
        }
    }
    pub(crate) fn shell_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        if key == "profiles" {
            let items = installed()
                .into_iter()
                .map(|s| (format!("{}   ·   {s}", leaf(&s)), format!("shell:use:{s}")))
                .collect();
            self.menu("Terminal nou cu alt shell · alegerea rămâne pentru proiect", items);
            return Ok(());
        }
        if key == "use" {
            ensure!(installed().iter().any(|s| s == value), "Shell necunoscut");
            self.state.shell = value.into();
            self.persist()?;
            return self.action("ptyspawn");
        }
        let track = self.track().context("Deschide un terminal")?;
        let done = track.lock().unwrap().done.iter().cloned().collect::<Vec<_>>();
        if key == "list" {
            ensure!(!done.is_empty(), "Încă nu s-a încheiat nicio comandă în acest terminal");
            let items = done.iter().enumerate().rev().map(|(i, r)| (verdict(r), format!("shell:open:{i}"))).collect();
            self.menu("Comenzile din terminal și rezultatul lor", items);
            return Ok(());
        }
        let ran = if value.is_empty() { done.last() } else { done.get(value.parse::<usize>()?) };
        let ran = ran.context("Comanda nu mai este în listă")?.clone();
        match key {
            "open" => self.menu(
                &verdict(&ran),
                [
                    ("Arată locurile din fișiere", "places"),
                    ("Deschide ieșirea în editor", "text"),
                    ("Întreabă ARGUS despre rezultat", "why"),
                    ("Scrie din nou comanda în terminal", "again"),
                ]
                .map(|(t, k)| (t.into(), format!("shell:{k}:{value}")))
                .to_vec(),
            ),
            "places" => {
                let lines = ran.output.lines().map(str::to_owned).collect::<Vec<_>>();
                let found = tools::problems(lines.iter(), &self.root);
                ensure!(!found.is_empty(), "Ieșirea nu numește fișiere din proiect");
                self.notice = format!("{} locuri de verificat", found.len());
                self.matches = found;
                self.console = "matches".into();
                self.console_scroll = 0;
                self.show_dock = true;
            }
            "text" => {
                self.report(&format!("$ {}\n{}", ran.text, ran.output));
                self.console = "output".into();
                self.show_dock = true;
            }
            "why" => {
                let tail = ran.output.chars().rev().take(6000).collect::<Vec<_>>().into_iter().rev().collect::<String>();
                let code = ran.code.map_or(String::new(), |c| format!(" cu codul {c}"));
                self.state.active_mut().draft =
                    format!("Comanda `{}` s-a încheiat{code}. Explică rezultatul și ce trebuie schimbat.\n\n```\n{}\n```", ran.text, tail.trim());
                self.focus = "chat".into();
                self.dirty();
            }
            "again" => {
                // Without Enter: the owner reads it once more and starts it.
                let i = self.work.idx;
                self.work.terms[i].paste(&ran.text)?;
                self.action("pty")?;
            }
            _ => bail!("Acțiune de terminal necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_split_the_stream_into_commands() {
        let mut t = Track::default();
        for part in ["$ \x1b]133;C;car", "go test\x07\x1b[31mro", "șu\x1b[0m\r\n1%\r50%\r100%\r\n\x1b]133;D;101\x1b\\", "$ zgomot\x1b]133;D;0\x07"] {
            t.feed(part.as_bytes());
        }
        assert_eq!(t.done.len(), 1);
        assert_eq!((t.done[0].text.as_str(), t.done[0].code, t.done[0].output.as_str()), ("cargo test", Some(101), "roșu\n100%\n"));
    }
    #[test]
    fn installed_shells_report_text_exit_code_and_places() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-shell-{}", unique()));
        directory(&root)?;
        atomic(&root.join("a.c"), b"x\n")?;
        let mut app = App::new(root.clone(), true, true)?;
        app.home = root.join("stare");
        directory(&app.home)?;
        for shell in ["/bin/bash", "/usr/bin/zsh", "/usr/bin/fish"].into_iter().filter(|s| Path::new(s).is_file()) {
            app.work.terms.push(terminal::Terminal::spawn_shell(&root, shell, &app.home)?);
            app.work.idx = app.work.terms.len() - 1;
            let wait = |app: &App, n: usize| -> Result<()> {
                let start = Instant::now();
                while app.track().unwrap().lock().unwrap().done.len() < n {
                    ensure!(start.elapsed() < Duration::from_secs(20), "{shell} nu a raportat");
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(())
            };
            let i = app.work.idx;
            std::thread::sleep(Duration::from_millis(600));
            app.work.terms[i].input(b"echo 'a.c:1:2: gresit'; false\r")?;
            wait(&app, 1)?;
            app.work.terms[i].input(b"true\r")?;
            wait(&app, 2)?;
            let done = app.track().unwrap().lock().unwrap().done.clone();
            assert_eq!((done[0].text.as_str(), done[0].code), ("echo 'a.c:1:2: gresit'; false", Some(1)), "{shell}");
            assert_eq!((done[1].text.as_str(), done[1].code), ("true", Some(0)), "{shell}");
            app.shell_action("places:0")?;
            assert_eq!(app.matches, [("a.c".to_owned(), 0, "gresit".to_owned())]);
            println!("{shell} · {}", app.shell_line());
        }
        drop(app);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
