//! Installed language tools: services over standard streams, tasks for projects
//! without Cargo, and the places named in their output.
use super::*;
type Server = (&'static str, &'static [&'static str], &'static [&'static str]);
/// Program, arguments and the file types it serves; the best choice is first.
const SERVERS: [Server; 15] = [
    ("rust-analyzer", &[], &["rs"]),
    ("clangd", &["--background-index=false"], &["c", "h", "cc", "cpp", "cxx", "hpp"]),
    ("basedpyright-langserver", &["--stdio"], &["py"]),
    ("pyright-langserver", &["--stdio"], &["py"]),
    ("pylsp", &[], &["py"]),
    // TypeScript 7 answers by itself. Older versions need the separate service.
    ("tsc", &["--lsp", "--stdio"], &["ts", "tsx", "js", "jsx", "mjs"]),
    ("typescript-language-server", &["--stdio"], &["ts", "tsx", "js", "jsx", "mjs"]),
    ("gopls", &[], &["go"]),
    ("zls", &[], &["zig"]),
    ("lua-language-server", &[], &["lua"]),
    ("bash-language-server", &["start"], &["sh", "bash"]),
    ("vscode-html-language-server", &["--stdio"], &["html"]),
    ("vscode-css-language-server", &["--stdio"], &["css", "scss"]),
    ("vscode-json-language-server", &["--stdio"], &["json"]),
    ("jdtls", &[], &["java"]),
];
#[derive(Default)]
pub struct Tools {
    /// Services that ended by themselves are not started again and again.
    tried: BTreeSet<String>,
    /// The task that runs first, and what is debugged after it.
    pub launch: Option<(String, vscode::Launch)>,
}
pub fn service_names() -> Vec<&'static str> {
    SERVERS.iter().map(|s| s.0).collect()
}
pub fn which(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(home.iter().flat_map(|h| [".cargo/bin", ".local/bin", "go/bin"].map(|d| h.join(d))))
        .filter(|d| d.is_absolute())
        .map(|d| d.join(name))
        .find(|p| {
            use std::os::unix::fs::PermissionsExt;
            p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}
/// Program and arguments, wherever it is installed.
pub fn service(name: &str) -> Result<(&'static str, &'static [&'static str])> {
    SERVERS.iter().find(|s| s.0 == name).map(|s| (s.0, s.1)).context("Serviciu necunoscut")
}
pub fn server(name: &str) -> Result<(PathBuf, &'static [&'static str])> {
    let (exe, args, _) = SERVERS
        .iter()
        .find(|s| s.0 == name)
        .context("Serviciu necunoscut")?;
    let path = which(exe).with_context(|| format!("{name} nu este instalat"))?;
    // Rustup installs a launcher even when the component is absent.
    if name == "rust-analyzer" && path.parent().is_some_and(|d| d.ends_with(".cargo/bin")) {
        let probe = std::process::Command::new(&path).arg("--version").output()?;
        ensure!(
            probe.status.success(),
            "Rulează în terminal: rustup component add rust-analyzer"
        );
    }
    ensure!(name != "tsc" || modern(), "Este nevoie de TypeScript 7 sau de typescript-language-server");
    Ok((path, args))
}
/// Whether the installed compiler is also a service. Asked once.
fn modern() -> bool {
    static ANSWER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ANSWER.get_or_init(|| {
        let text = which("tsc").and_then(|p| std::process::Command::new(p).arg("--version").output().ok());
        let text = text.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        text.trim().trim_start_matches("Version ").split('.').next().and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n >= 7)
    })
}
fn ready(name: &str) -> bool {
    which(name).is_some() && (name != "tsc" || modern())
}
fn suffix(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |p| p.1)
}
fn fitting(file: &str) -> Vec<&'static str> {
    SERVERS.iter().filter(|s| s.2.contains(&suffix(file))).map(|s| s.0).collect()
}
/// Build and test commands that match the files of the project.
pub fn tasks(root: &Path) -> Vec<String> {
    let has = |f: &str| root.join(f).exists();
    let mut out: Vec<String> = vec![];
    if has("package.json") {
        let v: serde_json::Value = fs::read(root.join("package.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        for s in ["build", "test", "lint", "typecheck"] {
            if v["scripts"][s].is_string() {
                out.push(format!("npm run {s}"));
            }
        }
    }
    if has("tsconfig.json") {
        out.push("npx --no-install tsc --noEmit --pretty false".into());
    }
    if has("go.mod") {
        out.extend(["go build ./...".into(), "go test ./...".into(), "go vet ./...".into()]);
    }
    if has("pyproject.toml") || has("setup.py") || has("requirements.txt") || has("tests") {
        let python = if has(".venv/bin/python") { ".venv/bin/python" } else { "python3" };
        out.push(format!("{python} -m pytest -q"));
        out.push(format!("{python} -m unittest discover"));
    }
    if has("CMakeLists.txt") {
        out.push("cmake -B build && cmake --build build -j2".into());
        out.push("ctest --test-dir build --output-on-failure".into());
    }
    if has("Makefile") || has("makefile") {
        out.extend(["make".into(), "make test".into()]);
    }
    if has("pom.xml") {
        out.push("mvn -q test".into());
    }
    if has("gradlew") {
        out.push("./gradlew build".into());
    }
    out
}
/// Finds `file:line`, `file(line,column)` and Python traces that name project files.
pub fn problems<'a>(lines: impl Iterator<Item = &'a String>, root: &Path) -> Vec<(String, usize, String)> {
    let mut out: Vec<(String, usize, String)> = vec![];
    let base = root.to_string_lossy().into_owned();
    let mut waiting: Option<usize> = None;
    for l in lines {
        let t = l.trim();
        let hit = if let Some(rest) = t.strip_prefix("File \"") {
            rest.split_once("\", line ").and_then(|(f, n)| {
                let n = n.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()?;
                Some((f, n, ""))
            })
        } else {
            t.split_whitespace().next().and_then(|_| {
                let stop = t.find([':', '('])?;
                let (file, rest) = (&t[..stop], &t[stop + 1..]);
                let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
                let n = rest[..digits].parse::<usize>().ok()?;
                let text = rest[digits..].trim_start_matches(|c: char| c.is_ascii_digit() || ":,) ".contains(c));
                Some((file, n, text))
            })
        };
        let Some((file, n, text)) = hit else {
            // A Python trace names its error after the places.
            if let Some(i) = waiting {
                if !l.starts_with(' ') && t.contains(": ") {
                    out[i].2 = t.chars().take(160).collect();
                    waiting = None;
                }
            }
            continue;
        };
        let rel = file.strip_prefix(&base).unwrap_or(file).trim_start_matches(['/', ' ']).trim_start_matches("./");
        if n == 0 || (file.starts_with('/') && !file.starts_with(&base)) || !safe(root, rel).is_ok_and(|p| p.is_file()) {
            continue;
        }
        let item = (rel.to_owned(), n - 1, text.chars().take(160).collect::<String>());
        if out.len() < 500 && !out.contains(&item) {
            if text.is_empty() {
                waiting = Some(out.len());
            }
            out.push(item);
        }
    }
    out
}
impl App {
    /// Installed here, or on the server of an SSH project.
    fn service_ready(&self, name: &str) -> bool {
        match &self.ssh.place {
            Some(p) => p.services.iter().any(|s| s == name),
            None => ready(name),
        }
    }
    pub(crate) fn tools_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "language" => {
                let name = self.doc().name.clone();
                let fit = fitting(&name);
                ensure!(!fit.is_empty(), "Nu cunosc un serviciu pentru acest tip de fișier");
                let found = fit.iter().copied().filter(|s| self.service_ready(s)).collect::<Vec<_>>();
                ensure!(!found.is_empty(), "Instalează unul dintre: {}", fit.join(", "));
                let mut items = vec![("Renunță".into(), "dismiss".into())];
                for s in found {
                    items.push((format!("Pornește {s} acum"), format!("tools:start:{s}")));
                    items.push((format!("Pornește {s} automat în acest proiect"), format!("tools:always:{s}")));
                }
                if self.state.language_start {
                    items.push(("Oprește pornirea automată".into(), "tools:manual".into()));
                }
                self.menu("Serviciul citește sursele și poate rula scripturile proiectului", items);
            }
            "start" | "always" => {
                self.tools.tried.clear();
                if key == "always" {
                    self.state.language_start = true;
                    self.persist()?;
                }
                self.language_command("start", value)?;
            }
            "manual" => {
                self.state.language_start = false;
                self.persist()?;
            }
            "tasks" => {
                let file = self.doc().name.clone();
                let mut items = vscode::tasks(&self.root, &file)?
                    .into_iter()
                    .map(|(name, c)| match c {
                        Ok(c) => (format!("{name}   ·   {c}"), format!("preview:once:{c}")),
                        Err(e) => (format!("{name}   ·   indisponibilă: {e}"), "dismiss".into()),
                    })
                    .collect::<Vec<_>>();
                items.extend(tasks(&self.root).into_iter().map(|c| (c.clone(), format!("preview:once:{c}"))));
                items.push(("Altă comandă…".into(), "tools:other".into()));
                self.menu("Sarcini · comenzile rulează cu drepturile tale", items);
            }
            "launch" if value.is_empty() => self.launch_menu()?,
            "launch" => self.launch_start(value.parse()?)?,
            "other" => self.ask("tasks", "Comandă de build sau de test", ""),
            _ => bail!("Unealtă necunoscută"),
        }
        Ok(())
    }
    /// Starts the allowed service for the open file, once.
    pub(crate) fn tools_tick(&mut self) -> Result<bool> {
        if self.launch_tick()? {
            return Ok(true);
        }
        if !self.state.language_start || self.render || self.lang.connected() {
            return Ok(false);
        }
        let Some(name) = fitting(&self.doc().name).into_iter().find(|s| self.service_ready(s)) else {
            return Ok(false);
        };
        if !self.tools.tried.insert(name.into()) {
            return Ok(false);
        }
        self.language_command("start", name)?;
        Ok(true)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn places_are_read_from_common_tools() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-tools-{}", unique()));
        directory(&root)?;
        directory(&root.join("src"))?;
        for f in ["src/a.py", "src/b.ts", "m.go", "c.c"] {
            atomic(&root.join(f), b"x\n")?;
        }
        let abs = root.join("c.c");
        let text = [
            "Traceback (most recent call last):".to_owned(),
            "  File \"src/a.py\", line 7, in x".into(),
            "    y()".into(),
            "NameError: name 'y' is not defined".into(),
            "src/b.ts(3,14): error TS2322: Type".into(),
            "./m.go:9:2: undefined: z".into(),
            format!("{}:4:1: error: expected ;", abs.display()),
            "/usr/include/stdio.h:4:1: note".into(),
            "ok: 12 passed".into(),
            "lipsa.go:1:1: x".into(),
        ];
        let found = problems(text.iter(), &root);
        let short = found.iter().map(|(f, n, t)| (f.as_str(), *n, t.as_str())).collect::<Vec<_>>();
        assert_eq!(
            short,
            [
                ("src/a.py", 6, "NameError: name 'y' is not defined"),
                ("src/b.ts", 2, "error TS2322: Type"),
                ("m.go", 8, "undefined: z"),
                ("c.c", 3, "error: expected ;"),
            ]
        );
        fs::remove_dir_all(root)?;
        Ok(())
    }
    /// Uses the services installed on this computer.
    fn talk(server_name: &str, file: &str, text: &str, extra: &[(&str, &str)]) -> Result<()> {
        if which(server_name).is_none() {
            println!("{server_name} nu este instalat");
            return Ok(());
        }
        let dir = std::env::temp_dir().join(format!("argus-lsp-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home, &root.join("src")] {
            directory(d)?;
        }
        for (f, t) in extra.iter().chain([&(file, text)]) {
            atomic(&root.join(f), t.as_bytes())?;
        }
        let mut app = App::new(root, true, true)?;
        app.home = home;
        app.open(file)?;
        app.tools_action(&format!("start:{server_name}"))?;
        let start = Instant::now();
        let mut errors = vec![];
        // A service that does not name versions is shown, but is not evidence.
        while errors.is_empty() && app.matches.is_empty() {
            ensure!(start.elapsed() < Duration::from_secs(60), "Fără diagnostice · {}", app.notice);
            app.lang_tick()?;
            errors = app.lang.evidence(app.doc());
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{server_name}: {:?}", start.elapsed());
        // Colours come later, after the service has read the project.
        let began = Instant::now();
        let colours = |app: &App| text.lines().filter(|l| !app.lang.marks(file, l).is_empty()).count();
        while app.lang.paints() && colours(&app) == 0 {
            ensure!(began.elapsed() < Duration::from_secs(30), "Fără culori · {}", app.notice);
            app.lang_tick()?;
            std::thread::sleep(Duration::from_millis(20));
        }
        println!("{server_name}: {} linii colorate", colours(&app));
        drop(app);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    #[ignore = "are nevoie de rust-analyzer instalat"]
    fn rust_service_reports_errors() -> Result<()> {
        talk("rust-analyzer", "src/lib.rs", "pub fn f() -> u32 { \n", &[("Cargo.toml", "[package]\nname=\"p\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")])
    }
    #[test]
    #[ignore = "are nevoie de pyright instalat"]
    fn python_service_reports_errors() -> Result<()> {
        talk("pyright-langserver", "a.py", "def f() -> int:\n    return 'x' + 1\n", &[])
    }
    #[test]
    #[ignore = "are nevoie de clangd, gopls și serviciile Node instalate"]
    fn other_services_report_errors() -> Result<()> {
        talk("clangd", "src/a.cpp", "struct Punct { int x; };\nint suma(Punct p) {\n  return p.y;\n}\n", &[])?;
        talk("gopls", "a.go", "package main\n\nfunc main() {\n\tvar x int = \"a\"\n\t_ = x\n}\n", &[("go.mod", "module proba\n\ngo 1.21\n")])?;
        talk("tsc", "src/a.ts", "export function f(numar: number) {\n  const text: string = numar;\n  return text;\n}\n", &[("tsconfig.json", "{}")])?;
        talk("vscode-json-language-server", "a.json", "{\"a\": }\n", &[])?;
        Ok(())
    }
    #[test]
    #[ignore = "are nevoie de gdb și gcc instalate"]
    fn debugger_stops_at_a_breakpoint_and_shows_values() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-gdb-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home] {
            directory(d)?;
        }
        atomic(&root.join("a.c"), b"int dublu(int numar) {\n  int rezultat = numar * 2;\n  return rezultat;\n}\nint main(void) {\n  return dublu(21) - 42;\n}\n")?;
        let ok = std::process::Command::new("gcc").args(["-g", "-O0", "a.c", "-o", "proba"]).current_dir(&root).status()?;
        ensure!(ok.success(), "gcc");
        let mut app = App::new(root, true, true)?;
        app.home = home;
        app.open("a.c")?;
        app.goto(2);
        app.debug_command("break", "")?;
        app.goto(0);
        app.debug_command("gdb", "")?;
        let wait = |app: &mut App, what: &str| -> Result<()> {
            let start = Instant::now();
            while !app.output.iter().any(|l| l.contains(what)) && !app.notice.contains(what) {
                ensure!(start.elapsed() < Duration::from_secs(20), "Lipsește {what} · {} · {:?}", app.notice, app.output);
                app.debug_tick()?;
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(())
        };
        wait(&mut app, "conectat")?;
        app.debug_command("launch", "proba")?;
        let start = Instant::now();
        // The first stop is the start of main; the next is the chosen line.
        while app.doc().pos(app.doc().cursor).0 != 2 {
            wait(&mut app, "main")?;
            app.query = None;
            app.debug_tick()?;
            ensure!(start.elapsed() < Duration::from_secs(20), "Fără oprire · {:?}", app.output);
            if app.output.iter().filter(|l| l.contains("oprire")).count() == 1 && !app.output.iter().any(|l| l.contains("continuat")) {
                app.report("continuat");
                app.debug_command("continue", "")?;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        app.query = None;
        wait(&mut app, "rezultat  42")?;
        app.debug_command("eval", "numar + rezultat")?;
        wait(&mut app, "Evaluare · 63")?;
        app.debug_command("stop", "")?;
        drop(app);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
