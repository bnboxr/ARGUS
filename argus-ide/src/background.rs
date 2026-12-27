//! Work that outlives the window. Closing during a plan can hand it over to a
//! process without a window; opening the project again takes it back.
use super::*;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
const PID: &str = "fundal.pid";
const LOG: &str = "fundal.log";
/// The process that works on this project without a window.
fn worker(home: &Path) -> Option<i32> {
    let pid = fs::read_to_string(home.join(PID)).ok()?.trim().parse::<i32>().ok()?;
    let line = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    // The number may belong to another program by now.
    line.split(|b| *b == 0).any(|a| a == b"--fundal").then_some(pid)
}
pub fn announce(home: &Path) -> Result<()> {
    atomic(&home.join(PID), std::process::id().to_string().as_bytes())
}
pub fn launch(exe: &Path, root: &Path, home: &Path, job: &str) -> Result<u32> {
    let log = fs::File::create(home.join(LOG))?;
    let mut c = Command::new(exe);
    c.arg(root).args([job, "--fundal"]).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    // Its own session, so closing a terminal does not end it.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    Ok(c.spawn()?.id())
}
/// Ends the background work with everything saved. Returns what to tell.
pub fn recall(home: &Path) -> Option<String> {
    let known = home.join(PID).exists();
    if let Some(pid) = worker(home) {
        unsafe { libc::kill(pid, libc::SIGTERM) };
        let start = Instant::now();
        while worker(home).is_some() {
            if start.elapsed() > Duration::from_secs(30) {
                return Some("Lucrul din fundal nu s-a oprit încă. Încearcă din nou peste un minut.".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = fs::remove_file(home.join(PID));
        return Some("Am preluat lucrul din fundal. Tot ce era gata este păstrat. Îl continui din Echipă sau din Peste noapte.".into());
    }
    let _ = fs::remove_file(home.join(PID));
    known.then(|| {
        let text = fs::read_to_string(home.join(LOG)).unwrap_or_default();
        let last = text.lines().rfind(|l| !l.trim().is_empty()).unwrap_or("");
        format!("Lucrul din fundal s-a încheiat.\n{last}")
    })
}
impl App {
    fn at_work(&self) -> bool {
        self.team.working() || self.state.night.running
    }
    /// Asks once. Closing again closes.
    pub(crate) fn close(&mut self) {
        if !self.at_work() || self.query.as_ref().is_some_and(|q| q.title.starts_with("ARGUS lucrează")) {
            self.closing = true;
            return;
        }
        self.pending = None;
        self.menu(
            "ARGUS lucrează la un plan. Ce facem?",
            vec![
                ("Continuă fără fereastră · găsești propunerile la întoarcere".into(), "background:go".into()),
                ("Oprește și închide · se poate relua".into(), "background:quit".into()),
                ("Rămân aici".into(), "dismiss".into()),
            ],
        );
    }
    pub(crate) fn background_action(&mut self, arg: &str) -> Result<()> {
        match arg {
            "go" => {
                ensure!(!self.docs.iter().any(Doc::dirty), "Salvează întâi fișierele deschise");
                self.detach = Some(if self.state.night.running { "--continua-noaptea" } else { "--continua" }.into());
                self.closing = true;
            }
            "quit" => {
                self.state.night.held = true;
                self.closing = true;
            }
            _ => bail!("Acțiune necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_reused_number_is_not_our_worker() -> Result<()> {
        let home = std::env::temp_dir().join(format!("argus-fundal-{}", unique()));
        directory(&home)?;
        assert!(recall(&home).is_none());
        announce(&home)?;
        assert!(worker(&home).is_none());
        fs::write(home.join(LOG), "ceva\nEchipă · încheiată\n\n")?;
        assert!(recall(&home).unwrap().ends_with("Echipă · încheiată"));
        assert!(!home.join(PID).exists());
        // A real one is asked to stop and awaited.
        let mut child = Command::new("/bin/sh").args(["-c", "sleep 30; :", "--fundal"]).spawn()?;
        fs::write(home.join(PID), child.id().to_string())?;
        std::thread::sleep(Duration::from_millis(50));
        assert!(worker(&home).is_some());
        let reaper = std::thread::spawn(move || child.wait());
        assert!(recall(&home).unwrap().contains("preluat"));
        let _ = reaper.join();
        fs::remove_dir_all(home)?;
        Ok(())
    }
}
