//! A watch over what ARGUS did, apart from the models and the agents. It reads
//! the chained activity log and the machine's free memory. When the log was
//! changed, or the owner stops everything, nothing can run until the owner
//! allows it again. No model can call these functions.
use super::*;
use std::sync::mpsc::{channel, Receiver};
const PAUSE: Duration = Duration::from_secs(45);
/// Refusals in ten minutes after which the agents stop.
const REFUSALS: usize = 8;
#[derive(Default)]
pub struct Watch {
    check: Option<Receiver<std::result::Result<(), String>>>,
    last: Option<Instant>,
    size: u64,
    refused: std::collections::VecDeque<Instant>,
}
/// Commands that start a program, a model or an agent.
fn runs(key: &str, arg: &str) -> bool {
    match key {
        "send" | "ptyspawn" | "ptysplit" | "trainbytes" | "compile" | "replay8" | "eval" | "compare" | "evalbuilt" => true,
        "team" => matches!(arg.split(':').next(), Some("start" | "run" | "verify" | "native")),
        "night" => arg.starts_with("go") || arg.starts_with("at"),
        "lora" => matches!(arg, "kept") || arg.starts_with("path"),
        "preview" => arg.starts_with("run") || arg.starts_with("once"),
        "shell" => arg.starts_with("use:"),
        "tools" => arg.starts_with("launch:"),
        "mcp" => arg.starts_with("start") || arg.starts_with("always"),
        "debug" => arg.starts_with("launch") || arg.starts_with("gdb"),
        k => k.starts_with("grant") || k.starts_with("checks8"),
    }
}
impl App {
    pub(crate) fn allowed(&self, key: &str, arg: &str) -> Result<()> {
        ensure!(
            !self.guarded || self.warden.is_some() || !runs(key, arg),
            "Procesul care supraveghează ARGUS nu rulează. Repornește programul"
        );
        ensure!(
            self.state.locked.is_empty() || !runs(key, arg),
            "ARGUS este oprit de siguranță · {}. Îl pornești din „Siguranță · stare și repornire”",
            self.state.locked
        );
        Ok(())
    }
    pub(crate) fn emergency(&mut self, why: &str) -> Result<()> {
        self.state.locked = why.into();
        self.training = None;
        self.guard = None;
        self.work.terms.iter().filter_map(|t| t.pid()).for_each(|pid| unsafe {
            // The shell leads its own group. Its programs stop with it.
            libc::kill(-(pid as i32), libc::SIGKILL);
        });
        self.stop_local()?;
        self.report(&format!("Oprire de urgență · {why}. Fișierele tale sunt neatinse"));
        Ok(())
    }
    /// Called when a rule or the owner refuses something an agent wanted.
    pub(crate) fn refused_step(&mut self) -> Result<()> {
        let now = Instant::now();
        self.safety.refused.push_back(now);
        while self.safety.refused.front().is_some_and(|t| now - *t > Duration::from_secs(600)) {
            self.safety.refused.pop_front();
        }
        if self.safety.refused.len() >= REFUSALS && self.state.locked.is_empty() {
            self.safety.refused.clear();
            self.emergency("agentul a cerut de prea multe ori lucruri refuzate")?;
        }
        Ok(())
    }
    pub(crate) fn safety_poll(&mut self) -> Result<()> {
        if self.render {
            return Ok(());
        }
        if let Some(r) = &self.safety.check {
            match r.try_recv() {
                Ok(Err(e)) if self.state.locked.is_empty() => {
                    self.safety.check = None;
                    return self.emergency(&e);
                }
                Ok(_) | Err(std::sync::mpsc::TryRecvError::Disconnected) => self.safety.check = None,
                _ => {}
            }
            return Ok(());
        }
        if self.safety.last.is_some_and(|t| t.elapsed() < PAUSE) {
            return Ok(());
        }
        self.safety.last = Some(Instant::now());
        // A training that would push the machine into swap gives way first.
        if self.training.is_some() && hardware::available().1 < hardware::RESERVE / 3 {
            self.training = None;
            self.report("Antrenarea a fost oprită · memoria liberă era aproape epuizată. Tura cea mai bună este salvată");
        }
        let size = fs::metadata(self.home.join("events.jsonl")).map_or(0, |m| m.len());
        if size == self.safety.size && size > 0 {
            return Ok(());
        }
        if size < self.safety.size {
            return if self.state.locked.is_empty() { self.emergency("jurnalul de activitate a fost scurtat") } else { Ok(()) };
        }
        self.safety.size = size;
        if size == 0 {
            return Ok(());
        }
        let (tx, rx) = channel();
        let home = self.home.clone();
        std::thread::spawn(move || {
            let _ = tx.send(audit::verify(&home).map(|_| ()).map_err(|e| e.to_string()));
        });
        self.safety.check = Some(rx);
        Ok(())
    }
    pub(crate) fn safety_action(&mut self, arg: &str) -> Result<()> {
        match arg {
            "" => {
                let log = audit::verify(&self.home).unwrap_or_else(|e| e.to_string());
                let mut items = vec![];
                if self.state.locked.is_empty() {
                    items.push(("Oprește tot acum · agenți, modele, antrenare, programe și terminale".into(), "safety:stop".into()));
                } else {
                    items.push((format!("Oprit · {}", self.state.locked), "safety".into()));
                    items.push(("Pornește din nou".into(), "safety:start".into()));
                }
                items.push((log, "auditcheck".into()));
                let base = self.home.parent().unwrap_or(&self.home);
                items.push((warden::verify(base, &self.home).unwrap_or_else(|e| e.to_string()), "auditcheck".into()));
                items.push(("Vezi activitatea locală".into(), "events".into()));
                self.menu("Siguranță · stare și repornire", items);
            }
            "stop" => self.emergency("cerută de tine")?,
            "start" => {
                let base = self.home.parent().unwrap_or(&self.home).to_owned();
                let sealed = warden::verify(&base, &self.home).is_ok();
                let guarded = self.warden.take().is_some() || self.guarded;
                if (audit::verify(&self.home).is_err() || !sealed) && self.home.join("events.jsonl").exists() {
                    // The broken log is kept as evidence and a new one begins.
                    fs::rename(self.home.join("events.jsonl"), self.home.join(format!("events-rupt-{}.jsonl", now())))?;
                    let _ = fs::remove_file(self.home.join("events.head"));
                    let _ = fs::rename(self.home.join("seals.jsonl"), self.home.join(format!("sigilii-rupte-{}.jsonl", now())));
                }
                let why = std::mem::take(&mut self.state.locked);
                self.safety = Default::default();
                log(&self.home, "repornire după oprire", &why)?;
                if guarded {
                    self.wardens = 0;
                    self.warden_restart()?;
                }
                self.persist()?;
                self.report("ARGUS poate rula din nou. Lucrările oprite se reiau numai la cererea ta");
            }
            _ => bail!("Acțiune de siguranță necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_changed_log_locks_until_the_owner_returns() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-siguranta-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        fs::create_dir_all(&root)?;
        directory(&home)?;
        let mut app = App::new(root, true, true)?;
        app.home = home.clone();
        app.render = false;
        for i in 0..3 {
            log(&home, "test", &i.to_string())?;
        }
        let settle = |app: &mut App| -> Result<()> {
            app.safety.last = None;
            app.safety_poll()?;
            let start = Instant::now();
            while app.safety.check.is_some() && start.elapsed() < Duration::from_secs(5) {
                app.safety_poll()?;
                std::thread::sleep(Duration::from_millis(2));
            }
            Ok(())
        };
        settle(&mut app)?;
        assert!(app.state.locked.is_empty());
        let raw = fs::read_to_string(home.join("events.jsonl"))?;
        fs::write(home.join("events.jsonl"), raw.replacen("test", "altceva", 1))?;
        settle(&mut app)?;
        assert!(app.state.locked.contains("modificat"), "{}", app.state.locked);
        assert!(app.action("ptyspawn").is_err() && app.work.terms.is_empty());
        app.action("safety:start")?;
        assert!(app.state.locked.is_empty() && audit::verify(&home).is_ok());
        assert_eq!(fs::read_dir(&home)?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("events-rupt")).count(), 1);
        for _ in 0..REFUSALS {
            app.refused_step()?;
        }
        assert!(!app.state.locked.is_empty());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
#[cfg(test)]
mod every_command {
    use super::*;
    /// Each command of the palette, in a new project and in one with files,
    /// answers with a result or a message, never with a crash.
    #[test]
    fn answers_without_crashing() -> Result<()> {
        // These leave the test: a shell, a program, another window, a download.
        const OUTSIDE: [&str; 8] = ["ptyspawn", "ptysplit", "install", "quit", "close", "setup", "auto", "recommend"];
        for files in [false, true] {
            let dir = std::env::temp_dir().join(format!("argus-comenzi-{}", unique()));
            let (root, home) = (dir.join("project"), dir.join("state"));
            fs::create_dir_all(root.join("src"))?;
            directory(&home)?;
            if files {
                fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")?;
                fs::write(root.join("src/main.rs"), "fn main() {\n    println!(\"țară 🙂\");\n}\n")?;
            }
            let mut app = App::new(root, true, true)?;
            app.home = home;
            let mut said = 0;
            for (title, key) in input::commands() {
                if OUTSIDE.contains(&key.split(':').next().unwrap_or("")) {
                    continue;
                }
                let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let r = app.action(&key);
                    let _ = app.tick();
                    // The answer of a question that was left empty, or odd.
                    if let Some(q) = &mut app.query {
                        if q.kind != "choose" {
                            q.text = "țară => 🙂 : 99999999999999999999".into();
                            let _ = app.submit();
                        }
                    }
                    app.query = None;
                    app.pending = None;
                    app.state.locked.clear();
                    r
                }));
                let r = got.map_err(|_| anyhow::anyhow!("Comanda „{title}” ({key}) a căzut"))?;
                if let Err(e) = r {
                    said += 1;
                    let text = format!("{e:#}");
                    ensure!(!text.trim().is_empty() && !text.contains("Acțiune necunoscută"), "Comanda „{title}” ({key}) · {text}");
                    println!("{key} · {text}");
                }
            }
            println!("{said} comenzi au cerut altceva întâi");
            app.stop_local()?;
            drop(app);
            // Background work may still finish writing here.
            let _ = fs::remove_dir_all(dir);
        }
        Ok(())
    }
}
#[cfg(test)]
mod monkey {
    use super::*;
    /// Keys, clicks and commands in random order, each followed by a drawing.
    /// `ARGUS_SEED` repeats a run. Needs a display, for example xvfb-run.
    #[test]
    #[ignore = "cere un ecran X11"]
    fn random_use_does_not_crash() -> Result<()> {
        let mut seed = std::env::var("ARGUS_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(hardware::now());
        let steps = std::env::var("ARGUS_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(3000);
        println!("ARGUS_SEED={seed}");
        let mut random = move |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n.max(1) as u64) as usize
        };
        const OUTSIDE: [&str; 10] = ["ptyspawn", "ptysplit", "install", "quit", "close", "auto", "recommend", "security", "candidate", "import"];
        let dir = std::env::temp_dir().join(format!("argus-hazard-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        fs::create_dir_all(root.join("src"))?;
        directory(&home)?;
        fs::write(root.join("Cargo.toml"), "[package]\nname=\"x\"\nversion=\"0.1.0\"\nedition=\"2021\"\n")?;
        fs::write(root.join("src/main.rs"), "fn main() {\n    if true {\n        println!(\"țară 🙂 e\u{301}\");\n    }\n}\n".repeat(40))?;
        fs::write(root.join("GHID.md"), "# Titlu\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```rust\nfn x() {}\n```\n")?;
        fs::write(root.join("date.csv"), "a,b\n1,\"doi, trei\"\n")?;
        let mut desktop = Desktop::open(true)?;
        let mut app = App::new(root, true, true)?;
        app.home = home;
        let keys = [0xff1b, 0xff0d, 0xff08, 0xffff, 0xff09, 0xff51, 0xff52, 0xff53, 0xff54, 0xff50, 0xff57, 0xff55, 0xff56, 0xffbe, 0xffc3, 0xffc5];
        let texts = ["a", "{", "(", "\"", "ț", "🙂", " ", "\n", "=>", "0", "/"];
        let mut trail: std::collections::VecDeque<String> = Default::default();
        for step in 0..steps {
            let (w, h) = [(1440, 900), (900, 560), (640, 420), (1920, 1080), (320, 240)][if step % 200 < 160 { 0 } else { random(5) }];
            let mods = [0, 0, 0, 1, 4, 5, 8][random(7)];
            let mut did = String::new();
            let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let r = match random(12) {
                    0..=2 => {
                        let all = input::commands();
                        let key = all[random(all.len())].1;
                        did = format!("comanda {key}");
                        if OUTSIDE.contains(&key.split(':').next().unwrap()) { Ok(()) } else { app.action(key) }
                    }
                    3..=5 => {
                        let e = (random(w) as f64, random(h) as f64, [1, 1, 1, 3, 4, 5][random(6)]);
                        // Aim at something that answers.
                        let (x, y) = if app.hit.is_empty() || random(4) == 0 { (e.0, e.1) } else {
                            let r = &app.hit[random(app.hit.len())];
                            if OUTSIDE.iter().any(|o| r.1.starts_with(o)) { (0., 0.) } else { (r.0 .0 + r.0 .2 / 2., r.0 .1 + r.0 .3 / 2.) }
                        };
                        did = format!("clic {x:.0} {y:.0} buton {} mod {mods}", e.2);
                        app.input(&mut desktop, Event::Click(x, y, e.2, mods))
                    }
                    6 => {
                        did = "mișcare".into();
                        app.input(&mut desktop, Event::Move(random(w) as f64, random(h) as f64, random(2) == 0)).and_then(|_| app.input(&mut desktop, Event::Up))
                    }
                    7 => {
                        did = "lipire".into();
                        app.input(&mut desktop, Event::Paste("rând ț\n\tdoi\n🙂".into()))
                    }
                    8 | 9 => {
                        let k = keys[random(keys.len())];
                        did = format!("tasta {k:x} mod {mods}");
                        app.input(&mut desktop, Event::Key(k, String::new(), mods))
                    }
                    _ => {
                        let t = texts[random(texts.len())];
                        did = format!("text {t:?} mod {mods}");
                        app.input(&mut desktop, Event::Key(t.chars().next().unwrap() as u32, t.into(), mods))
                    }
                };
                let _ = r;
                let _ = app.tick();
                app.state.locked.clear();
                desktop.begin(step as f64 / 30., -1., -1.);
                app.draw(w as f64, h as f64, step as f64 / 30., false);
                desktop.end(None)
            }));
            trail.push_back(did);
            if trail.len() > 12 {
                trail.pop_front();
            }
            match ok {
                Ok(r) => r?,
                Err(_) => bail!("Căzut la pasul {step} după {trail:#?}"),
            }
            app.closing = false;
        }
        app.stop_local()?;
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
