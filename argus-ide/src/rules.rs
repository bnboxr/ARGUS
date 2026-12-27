//! What the commands of a project may touch. The limits are set by the system
//! before the command starts and also hold for every program it starts.
use super::*;
use serde::{Deserialize, Serialize};
use std::ffi::{c_char, c_int, CString};
use std::os::unix::process::CommandExt;
use std::process::Command;
extern "C" {
    fn arg_confine(write: *const *const c_char, w: usize, read: *const *const c_char, r: usize, network: c_int) -> c_int;
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Rules {
    /// Files outside the project stay unseen and unchanged.
    pub closed: bool,
    pub network: bool,
    /// Limits for the whole tree of programs. Zero means none.
    pub memory_mb: u64,
    pub minutes: u64,
    pub programs: usize,
}
impl Default for Rules {
    fn default() -> Self {
        Self { closed: true, network: true, memory_mb: 0, minutes: 0, programs: 600 }
    }
}
/// Places in the home directory that build tools read, and those they fill.
const READ: &[&str] = &[
    ".cargo/bin", ".cargo/config.toml", ".cargo/env", ".rustup", ".nvm", ".local/bin", ".local/lib", ".pyenv", ".bun", ".deno", ".sdkman", ".gitconfig",
    ".bashrc", ".profile", ".bash_profile", ".zshrc", ".fvm",
];
const WRITE: &[&str] = &[
    ".cargo/registry", ".cargo/git", ".cargo/.package-cache", ".cargo/.package-cache-mutate", ".cargo/.global-cache", ".cache", ".npm", ".gradle/caches", ".gradle/wrapper", ".gradle/daemon",
    ".m2/repository", "go", ".pub-cache",
];
fn places(root: &Path) -> (Vec<PathBuf>, Vec<PathBuf>) {
    let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| h.is_absolute());
    let private = home.as_ref().and_then(|h| h.iter().nth(1).map(|n| Path::new("/").join(n)));
    let mut read = fs::read_dir("/")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        // Homes, other disks and the session of the desktop stay closed.
        .filter(|p| !["/home", "/root", "/mnt", "/media", "/run", "/proc", "/lost+found"].iter().any(|x| p == Path::new(x)) && private.as_ref() != Some(p))
        .collect::<Vec<_>>();
    // The system leaves the environment of other programs readable in /proc, so
    // only what describes the machine and the command itself is opened.
    read.push("/proc/self".into());
    let numbered = |e: &fs::DirEntry| e.file_name().as_encoded_bytes()[0].is_ascii_digit();
    read.extend(fs::read_dir("/proc").into_iter().flatten().flatten().filter(|e| !numbered(e) && e.file_type().is_ok_and(|t| !t.is_symlink())).map(|e| e.path()));
    read.extend(["/run/systemd/resolve", "/run/resolvconf", "/run/NetworkManager/resolv.conf"].map(PathBuf::from));
    let mut write = vec![root.to_owned(), std::env::temp_dir(), "/tmp".into(), "/dev/null".into(), "/dev/zero".into(), "/dev/tty".into(), "/dev/ptmx".into(), "/dev/pts".into(), "/dev/shm".into()];
    if let Some(h) = home {
        read.extend(READ.iter().map(|p| h.join(p)));
        write.extend(WRITE.iter().map(|p| h.join(p)));
    }
    (write, read)
}
impl Rules {
    /// Prepares a command that has not started. Fails closed: without the
    /// protection of the system the command does not run.
    pub fn apply(&self, command: &mut Command, root: &Path) -> Result<()> {
        if !self.closed {
            ensure!(self.network, "Fără rețea se poate rula numai împreună cu protecția fișierelor");
            return Ok(());
        }
        let text = |v: Vec<PathBuf>| v.iter().map(|p| CString::new(p.as_os_str().as_encoded_bytes())).collect::<std::result::Result<Vec<_>, _>>();
        let (write, read) = places(root);
        let (write, read, network) = (text(write)?, text(read)?, c_int::from(self.network));
        // Nothing may be allocated between fork and exec.
        let lists = (write.iter().map(|p| p.as_ptr() as usize).collect::<Vec<_>>(), read.iter().map(|p| p.as_ptr() as usize).collect::<Vec<_>>());
        unsafe {
            command.pre_exec(move || {
                let _keep = (&write, &read);
                if arg_confine(lists.0.as_ptr().cast(), lists.0.len(), lists.1.as_ptr().cast(), lists.1.len(), network) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        Ok(())
    }
    /// The same protection for programs that something else starts.
    pub fn wrap(&self, root: &Path, exe: &str, args: Vec<String>) -> Result<(String, Vec<String>)> {
        let mut all = vec!["--izolat".to_owned(), root.display().to_string(), u8::from(self.network).to_string(), exe.into()];
        // Only bash knows the option that leaves its own files unread.
        let bash = Path::new(exe).file_name().is_some_and(|n| n == "bash");
        all.extend(args.into_iter().filter(|a| bash || a != "--norc"));
        Ok((std::env::current_exe()?.display().to_string(), all))
    }
    /// The limit that a running tree has passed.
    pub fn broken(&self, pid: i32, since: Instant) -> Option<String> {
        if self.minutes > 0 && since.elapsed() > Duration::from_secs(self.minutes * 60) {
            return Some(format!("a depășit {} minute", self.minutes));
        }
        let tree = warden::descendants(pid);
        let used = (tree.iter().map(|p| p.1).sum::<u64>() + warden::memory(pid)) >> 20;
        if self.memory_mb > 0 && used > self.memory_mb {
            return Some(format!("a folosit {used} MB, peste limita de {} MB", self.memory_mb));
        }
        (self.programs > 0 && tree.len() > self.programs).then(|| format!("a pornit {} programe, peste limita de {}", tree.len(), self.programs))
    }
    pub fn text(&self) -> String {
        let limit = |n: u64, unit: &str| if n == 0 { "fără limită".into() } else { format!("{n} {unit}") };
        format!(
            "{} · {} · memorie {} · timp {}",
            if self.closed { "protejat" } else { "acces la toate fișierele tale" },
            if self.network { "cu rețea" } else { "fără rețea" },
            limit(self.memory_mb, "MB"),
            limit(self.minutes, "minute")
        )
    }
}
/// `--izolat <proiect> <rețea> <program> [argumente]`
pub fn enter(mut args: impl Iterator<Item = String>) -> Result<()> {
    let root = PathBuf::from(args.next().context("Lipsește proiectul")?).canonicalize()?;
    let network = args.next().context("Lipsește rețeaua")? == "1";
    let mut command = Command::new(args.next().context("Lipsește programul")?);
    command.args(args).current_dir(&root).env("ARGUS_IZOLAT", "1").env("PS1", "[protejat] \\w $ ");
    Rules { network, ..Rules::default() }.apply(&mut command, &root)?;
    Err(command.exec()).context("Programul nu a pornit protejat")
}
impl App {
    pub(crate) fn rules_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        let r = &mut self.state.rules;
        match key {
            "" => {}
            "closed" => {
                r.closed = !r.closed;
                r.network |= !r.closed;
            }
            "network" => {
                r.network = !r.network;
                r.closed |= !r.network;
            }
            "memory" => r.memory_mb = value.parse()?,
            "minutes" => r.minutes = value.parse()?,
            _ => bail!("Regulă necunoscută"),
        }
        let r = r.clone();
        if !key.is_empty() {
            log(&self.home, "rules", &r.text())?;
            self.persist()?;
        }
        let next = |list: &[u64], now: u64| list.iter().copied().find(|n| *n > now).unwrap_or(0);
        let show = |n: u64, unit: &str| if n == 0 { "fără limită".to_owned() } else { format!("{n} {unit}") };
        self.menu(
            "Reguli pentru comenzile acestui proiect",
            vec![
                (format!("Fișiere · {}", if r.closed { "numai proiectul și uneltele de build" } else { "toate fișierele tale" }), "rules:closed".into()),
                (format!("Rețea · {}", if r.network { "permisă" } else { "oprită" }), "rules:network".into()),
                (format!("Memorie · {}", show(r.memory_mb, "MB")), format!("rules:memory:{}", next(&[1024, 2048, 4096, 8192, 16384], r.memory_mb))),
                (format!("Timp · {}", show(r.minutes, "minute")), format!("rules:minutes:{}", next(&[5, 15, 60, 240], r.minutes))),
                ("Gata".into(), "dismiss".into()),
            ],
        );
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn run(rules: &Rules, root: &Path, script: &str) -> Result<(bool, String)> {
        let mut c = Command::new("/bin/sh");
        c.args(["-c", script]).current_dir(root);
        rules.apply(&mut c, root)?;
        let o = c.output()?;
        Ok((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr)))
    }
    #[test]
    fn a_command_stays_in_its_project() -> Result<()> {
        // Outside of the temporary directory, which stays open to commands.
        let home = PathBuf::from(std::env::var("HOME")?);
        let dir = home.join(format!(".argus-proba-{}", unique()));
        let root = dir.join("proiect");
        fs::create_dir_all(&root)?;
        fs::write(dir.join("secret"), "parola mea")?;
        let r = Rules::default();
        let (ok, text) = run(&r, &root, "echo da > fisier && cat fisier && ls /usr/bin >/dev/null")?;
        assert!(ok && text == "da\n", "{text}");
        for bad in ["cat ../secret", "echo x > ../secret", "rm ../secret", "ln ../secret copie", "(cat ../secret &) ; sleep 0.1; cat ../secret", "ls ~", "cat /proc/$PPID/environ | grep -c .", "cat /proc/$PPID/maps | grep -c .", "ls /proc/$PPID/fd", "mount -t tmpfs x /tmp"] {
            let (ok, text) = run(&r, &root, bad)?;
            assert!(!ok && !text.contains("parola"), "{bad} a trecut");
        }
        assert_eq!(fs::read_to_string(dir.join("secret"))?, "parola mea");
        // The network is a separate choice.
        let port = std::net::TcpListener::bind("127.0.0.1:0")?;
        let ask = format!("python3 -c \"import socket; socket.create_connection(('127.0.0.1',{}),2)\"", port.local_addr()?.port());
        assert!(run(&r, &root, &ask)?.0);
        assert!(!run(&Rules { network: false, ..Rules::default() }, &root, &ask)?.0);
        assert!(run(&Rules { network: false, ..Rules::default() }, &root, "python3 -c 'import socket; socket.socketpair()'")?.0);
        assert!(run(&Rules { closed: false, ..Rules::default() }, &root, "cat ../secret")?.0);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    /// The usual tools must still work inside the limits.
    #[test]
    #[ignore = "Cere uneltele instalate"]
    fn everyday_tools_work_inside() -> Result<()> {
        let root = PathBuf::from(std::env::var("HOME")?).join(format!(".argus-unelte-{}", unique()));
        fs::create_dir_all(root.join("src"))?;
        fs::write(root.join("Cargo.toml"), "[package]\nname=\"proba\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")?;
        fs::write(root.join("src/main.rs"), "fn main(){println!(\"rust\")}\n#[test] fn t(){}\n")?;
        fs::write(root.join("A.java"), "class A{public static void main(String[] a){System.out.println(\"java\");}}")?;
        fs::write(root.join("a.c"), "#include <stdio.h>\nint main(){puts(\"c\");}")?;
        fs::write(root.join("a.go"), "package main\nfunc main(){println(\"go\")}")?;
        let r = Rules { network: false, ..Rules::default() };
        let mut bad = vec![];
        for (name, script) in [
            ("cargo", "cargo test --offline && cargo run --offline"),
            ("node", "node -e 'require(\"child_process\").execSync(\"node -e 1\"); console.log(1)'"),
            ("npm", "npm --version"),
            ("python", "python3 -m venv v && v/bin/python -c 'import subprocess,multiprocessing as m; subprocess.run([\"true\"],check=True); m.Pool(2).map(abs,[1,2])'"),
            ("java", "javac A.java && java A"),
            ("cc", "cc a.c -o a && ./a"),
            ("go", "go run a.go"),
            ("git", "git init -q . && git add a.c && git -c user.name=a -c user.email=a@a -c commit.gpgsign=false commit -qm a"),
            ("bash", "bash -c 'cat <(echo da) && kill -0 $$ && set -m; sleep 5 & kill %1'"),
        ] {
            let (ok, text) = run(&r, &root, script)?;
            if !ok {
                bad.push(format!("{name}: {}", &text[text.floor_char_boundary(text.len().saturating_sub(500))..]));
            }
        }
        fs::remove_dir_all(root)?;
        ensure!(bad.is_empty(), "{}", bad.join("\n---\n"));
        Ok(())
    }
    #[test]
    fn a_tree_is_measured_as_a_whole() -> Result<()> {
        let since = Instant::now();
        let mut c = Command::new("/bin/sh").args(["-c", "python3 -c 'import time; x=bytearray(90_000_000); time.sleep(20)' & wait"]).process_group(0).spawn()?;
        let r = Rules { memory_mb: 60, ..Rules::default() };
        let told = loop {
            if let Some(w) = r.broken(c.id() as i32, since) {
                break w;
            }
            ensure!(since.elapsed() < Duration::from_secs(10), "Limita nu a fost văzută");
            std::thread::sleep(Duration::from_millis(20));
        };
        assert!(told.contains("60 MB"));
        assert!(Rules::default().broken(c.id() as i32, since).is_none());
        unsafe { libc::kill(-(c.id() as i32), libc::SIGKILL) };
        c.wait()?;
        Ok(())
    }
}
