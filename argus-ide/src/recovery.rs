//! Project-local recovery. A slot contains a complete session and all unsaved buffers.
//! Only ARGUS state is restored, never the project files themselves.
use super::*;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
const SLOTS: [&str; 5] = ["auto0", "auto1", "auto2", "auto3", "manual"];
const MAX: u64 = 128 * 1024 * 1024;
static PANICS: AtomicBool = AtomicBool::new(false);
pub fn allow(enabled: bool) {
    PANICS.store(enabled, Ordering::Release)
}
pub fn hook(home: PathBuf, enabled: bool) {
    allow(enabled);
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if PANICS.load(Ordering::Acquire) {
            let line = p.location().map_or(0, |x| x.line());
            let body = format!(
                "{{\"version\":\"{}\",\"time\":{},\"kind\":\"panic\",\"line\":{line}}}\n",
                env!("CARGO_PKG_VERSION"),
                now()
            );
            let _ = atomic(&home.join("last-panic.json"), body.as_bytes());
        } else {
            default(p)
        }
    }));
}
pub fn base() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state")
        })
        .join("argus-nativ")
}
pub fn home_for(base: &Path, root: &Path) -> PathBuf {
    base.join(sha(root.as_os_str().as_encoded_bytes()))
}
pub fn lock(home: &Path) -> Result<fs::File> {
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(home.join("session.lock"))?;
    ensure!(f.metadata()?.is_file()&&unsafe{libc::flock(f.as_raw_fd(),libc::LOCK_EX|libc::LOCK_NB)}==0,"Există deja o sesiune ARGUS pentru acest proiect. Închide fereastra înainte de recuperare.");
    Ok(f)
}
fn local_read(path: &Path) -> Result<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = f.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX,
        "Copie incompatibilă sau prea mare"
    );
    let mut bytes = Vec::new();
    f.take(MAX + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX, "Limita copiei a fost depășită");
    Ok(bytes)
}
fn slot(home: &Path, name: &str) -> Result<PathBuf> {
    ensure!(SLOTS.contains(&name), "Nume de copie invalid");
    Ok(home.join(format!("snapshot-{name}.argus")))
}
#[derive(serde::Deserialize, serde::Serialize)]
struct Snapshot {
    format: u8,
    stamp: u64,
    session: State,
    drafts: Vec<Change>,
}
fn unpack(raw: &[u8]) -> Result<Snapshot> {
    ensure!(
        raw.len() > 65 && raw[64] == b'\n' && sha(&raw[65..]).as_bytes() == &raw[..64],
        "Copie deteriorată"
    );
    let data: Snapshot = serde_json::from_slice(&raw[65..])?;
    ensure!(data.format == 1, "Format de copie incompatibil");
    Ok(data)
}
fn encode(session: &State, drafts: &[Change], stamp: u64) -> Result<Vec<u8>> {
    #[derive(serde::Serialize)]
    struct Borrowed<'a> {
        format: u8,
        stamp: u64,
        session: &'a State,
        drafts: &'a [Change],
    }
    let body = serde_json::to_vec(&Borrowed {
        format: 1,
        stamp,
        session,
        drafts,
    })?;
    ensure!(
        body.len() + 65 <= MAX as usize,
        "Starea depășește 128 MiB. Copia suplimentară nu a fost creată."
    );
    let mut out = sha(&body).into_bytes();
    out.push(b'\n');
    out.extend(body);
    Ok(out)
}
pub fn backup(home: &Path, session: &State, drafts: &[Change], manual: bool) -> Result<String> {
    let stamp = now();
    let id = if manual {
        "manual"
    } else {
        SLOTS[((stamp / 300) % 4) as usize]
    };
    let data = encode(session, drafts, stamp)?;
    atomic(&slot(home, id)?, &data)?;
    Ok(id.to_string())
}
/// When the newest copy was written, in seconds.
pub fn newest(home: &Path) -> Option<u64> {
    SLOTS
        .iter()
        .filter_map(|n| slot(home, n).ok()?.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .max()
}
pub fn list_backups(home: &Path) -> Result<String> {
    let mut rows = Vec::new();
    for name in SLOTS {
        let p = slot(home, name)?;
        if !p.try_exists()? {
            continue;
        }
        match local_read(&p).and_then(|b| unpack(&b)) {
            Ok(v) => rows.push((
                v.stamp,
                format!(
                    "{name} · timp Unix {} · {} conversații · {} ciorne",
                    v.stamp,
                    v.session.chats.len(),
                    v.drafts.len()
                ),
            )),
            Err(_) => rows.push((0, format!("{name} · copie nevalidă"))),
        }
    }
    ensure!(!rows.is_empty(), "Nu există încă puncte de recuperare");
    rows.sort_by(|a, b| b.cmp(a));
    Ok(rows
        .into_iter()
        .map(|(_, x)| x)
        .collect::<Vec<_>>()
        .join("\n"))
}
// The marker is written only on an explicit restore. Replaying a partial restore is idempotent.
pub fn resume(home: &Path) -> Result<()> {
    let path = home.join("restore.pending");
    if !path.try_exists()? {
        return Ok(());
    }
    let snapshot = unpack(&local_read(&path)?)?;
    atomic(
        &home.join("drafts.json"),
        &serde_json::to_vec(&snapshot.drafts)?,
    )?;
    atomic(
        &home.join("session.json"),
        &serde_json::to_vec(&snapshot.session)?,
    )?;
    fs::remove_file(path)?;
    fs::File::open(home)?.sync_all()?;
    Ok(())
}
pub fn restore(home: &Path, name: &str) -> Result<String> {
    let _lock = lock(home)?;
    resume(home)?;
    let bytes = local_read(&slot(home, name)?)?;
    let snap = unpack(&bytes)?;
    let prev = home.join(format!("inainte-{}", unique()));
    directory(&prev)?;
    for file in ["session.json", "drafts.json"] {
        let p = home.join(file);
        if p.try_exists()? {
            atomic(&prev.join(file), &local_read(&p)?)?;
        }
    }
    atomic(&home.join("restore.pending"), &bytes)?;
    resume(home)?;
    Ok(format!("Sesiune recuperată din {name} · {} ciorne. Versiunea anterioară se află în {}. Fișierele proiectului au rămas intacte.",snap.drafts.len(),prev.display()))
}
impl App {
    pub fn backup_now(&mut self) -> Result<()> {
        self.persist()?;
        let drafts = self
            .docs
            .iter()
            .filter(|d| d.dirty())
            .map(Doc::change)
            .collect::<Vec<_>>();
        backup(&self.home, &self.state, &drafts, true)?;
        self.report("Punctul manual a fost salvat. Cu ARGUS închis, folosește --recupereaza manual pentru acest proiect.");
        self.show_dock = true;
        Ok(())
    }
    pub fn backups(&mut self) -> Result<()> {
        let msg = list_backups(&self.home)?;
        self.report(&msg);
        self.show_dock = true;
        Ok(())
    }
    pub fn panic_menu(&mut self) {
        let state = if self.state.panic_report {
            "activ"
        } else {
            "oprit"
        };
        self.menu(
            &format!("Raport local de panică · {state}"),
            vec![
                (
                    "Activează · versiune, secundă și linie, fără conținut".into(),
                    "consent9:on".into(),
                ),
                ("Dezactivează".into(), "consent9:off".into()),
                ("Vezi ultimul raport local".into(), "consent9:read".into()),
                (
                    "Șterge ultimul raport local".into(),
                    "consent9:clear".into(),
                ),
            ],
        );
    }
    pub fn panic_action(&mut self, s: &str) -> Result<()> {
        let path = self.home.join("last-panic.json");
        match s {
            "on" | "off" => {
                self.state.panic_report = s == "on";
                allow(self.state.panic_report);
                self.persist()?;
                self.notice = if self.state.panic_report {
                    "Raport local activ".into()
                } else {
                    "Raport local dezactivat".into()
                }
            }
            "read" => {
                let data = local_read(&path).context("Nu există raport")?;
                ensure!(data.len() <= 512, "Raport nevalid");
                let v: serde_json::Value = serde_json::from_slice(&data)?;
                self.report(&format!(
                    "ARGUS {} · timp Unix {} · panică la linia {}",
                    v["version"], v["time"], v["line"]
                ));
                self.show_dock = true;
            }
            "clear" => {
                if path.try_exists()? {
                    fs::remove_file(path)?
                }
                self.notice = "Raport local șters".into()
            }
            _ => bail!("Opțiune invalidă"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_pair_and_corruption() {
        let mut raw = encode(
            &State::default(),
            &[Change {
                path: "a".into(),
                before: None,
                after: Some("text".into()),
            }],
            20,
        )
        .unwrap();
        assert_eq!(
            unpack(&raw).unwrap().drafts[0].after.as_deref(),
            Some("text")
        );
        raw[72] ^= 1;
        assert!(unpack(&raw).is_err());
        assert!(unpack(&raw[..48]).is_err());
        assert!(slot(Path::new("/"), "../other").is_err())
    }
}
