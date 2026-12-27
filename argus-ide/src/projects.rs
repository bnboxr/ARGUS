//! The projects opened on this computer. Each one keeps its own window and
//! process, so a problem in one cannot take the others with it.
use super::*;
const KEPT: usize = 30;
fn list(base: &Path) -> Vec<PathBuf> {
    let list: Vec<PathBuf> = fs::read(base.join("proiecte.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.into_iter().filter(|p| p.is_dir()).collect()
}
pub fn remember(root: &Path) -> Result<()> {
    remember_in(&recovery::base(), root)
}
fn remember_in(base: &Path, root: &Path) -> Result<()> {
    let mut all = list(base);
    all.retain(|p| p != root);
    all.insert(0, root.into());
    all.truncate(KEPT);
    directory(base)?;
    let temp = base.join(format!(".proiecte-{}", unique()));
    fs::write(&temp, serde_json::to_vec(&all)?)?;
    fs::rename(temp, base.join("proiecte.json"))?;
    Ok(())
}
/// What the applications menu opens: the last project, or a first empty one.
pub fn last() -> Result<PathBuf> {
    if let Some(p) = list(&recovery::base()).into_iter().next() {
        return Ok(p);
    }
    let p = PathBuf::from(std::env::var_os("HOME").context("Lipsește HOME")?).join("Proiecte ARGUS/Primul proiect");
    fs::create_dir_all(&p)?;
    Ok(p)
}
fn full(text: &str) -> Result<PathBuf> {
    let text = text.trim();
    let p = match text.strip_prefix("~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            PathBuf::from(std::env::var_os("HOME").context("Lipsește HOME")?).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(text),
    };
    ensure!(p.is_absolute(), "Scrie calea completă, de exemplu ~/proiecte/aplicatie");
    Ok(p)
}
impl App {
    pub(crate) fn projects_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let mut items = vec![("+    Deschide sau creează un director…".to_owned(), "projects:path".to_owned())];
                for p in list(&recovery::base()).into_iter().filter(|p| *p != self.root) {
                    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    items.push((format!("{name} · {}", p.display()), format!("projects:open:{}", p.display())));
                }
                self.menu("Proiecte · se deschid în altă fereastră", items);
            }
            "path" => self.ask("projects", "Calea proiectului", "~/"),
            "open" => {
                let path = full(value)?;
                if !path.exists() {
                    self.menu(
                        &format!("{} nu există", path.display()),
                        vec![("Creează directorul și deschide-l".into(), format!("projects:make:{}", path.display()))],
                    );
                    return Ok(());
                }
                return self.open_window(&path);
            }
            "make" => {
                let path = full(value)?;
                fs::create_dir_all(&path)?;
                return self.open_window(&path);
            }
            _ => bail!("Acțiune necunoscută pentru proiecte"),
        }
        Ok(())
    }
    pub(crate) fn open_window(&mut self, path: &Path) -> Result<()> {
        ensure!(path.is_dir(), "{} nu este un director", path.display());
        let path = path.canonicalize()?;
        ensure!(path != self.root, "Acest proiect este deja deschis aici");
        let log = self.home.join("fereastra.log");
        let mut child = std::process::Command::new(std::env::current_exe()?)
            .arg(&path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(fs::File::create(&log)?)
            .spawn()?;
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.report(&format!("Deschid {name} în altă fereastră"));
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let start = Instant::now();
            let failed = child.wait().is_ok_and(|s| !s.success());
            if failed && start.elapsed() < Duration::from_secs(20) {
                let why = fs::read_to_string(log).unwrap_or_default();
                let _ = send.send(format!("{name} nu s-a deschis · {}", why.lines().next().unwrap_or("motiv necunoscut")));
            }
        });
        self.opening = Some(receive);
        Ok(())
    }
    pub(crate) fn projects_poll(&mut self) {
        if let Some(text) = self.opening.as_ref().and_then(|r| r.try_recv().ok()) {
            self.opening = None;
            self.report(&text);
            self.show_dock = true;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recent_projects_keep_order_and_forget_missing() -> Result<()> {
        let base = std::env::temp_dir().join(format!("argus-proiecte-{}", unique()));
        let dirs = (0..3).map(|i| base.join(i.to_string())).collect::<Vec<_>>();
        for d in &dirs {
            fs::create_dir_all(d)?;
            remember_in(&base, d)?;
        }
        remember_in(&base, &dirs[0])?;
        fs::remove_dir(&dirs[1])?;
        assert_eq!(list(&base), [dirs[0].clone(), dirs[2].clone()]);
        assert!(full("relativ/cale").is_err());
        assert!(full("~/x")?.is_absolute());
        fs::remove_dir_all(base)?;
        Ok(())
    }
}
