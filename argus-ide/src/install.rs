//! Puts ARGUS among the user's applications, and plans the night work with the
//! user's own systemd. Nothing here needs administrator rights, and removing
//! ARGUS keeps projects, models and voices.
use super::*;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
const MARK: &str = "X-Argus-Installed=true";
pub struct Places {
    data: PathBuf,
    config: PathBuf,
    bin: PathBuf,
}
impl Places {
    fn user() -> Result<Self> {
        let home = PathBuf::from(std::env::var_os("HOME").context("Lipsește HOME")?);
        let dir = |key: &str, other: &str| {
            std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(other))
        };
        Ok(Self {
            data: dir("XDG_DATA_HOME", ".local/share"),
            config: dir("XDG_CONFIG_HOME", ".config"),
            bin: home.join(".local/bin"),
        })
    }
    fn program(&self) -> PathBuf {
        self.data.join("argus-nativ/ARGUS")
    }
    fn previous(&self) -> PathBuf {
        self.data.join("argus-nativ/ARGUS.anterior")
    }
    fn entry(&self) -> PathBuf {
        self.data.join("applications/argus-nativ.desktop")
    }
    fn icon(&self) -> PathBuf {
        self.data.join("icons/hicolor/512x512/apps/argus-nativ.png")
    }
    fn link(&self) -> PathBuf {
        self.bin.join("argus")
    }
}
/// The value of an Exec key: quoted, with the characters both the desktop
/// entry and systemd give a meaning to escaped.
fn quoted(path: &Path) -> Result<String> {
    let s = path.to_str().context("Calea nu este UTF-8")?;
    ensure!(!s.chars().any(char::is_control), "Calea conține caractere de control");
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c)
            }
            '%' => out.push_str("%%"),
            c => out.push(c),
        }
    }
    out.push('"');
    Ok(out)
}
fn put(path: &Path, bytes: &[u8], mode: u32) -> Result<()> {
    let dir = path.parent().context("Cale fără director")?;
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!(".argus-{}", unique()));
    let mut f = fs::File::create_new(&temp)?;
    f.write_all(bytes)?;
    f.set_permissions(fs::Permissions::from_mode(mode))?;
    f.sync_all()?;
    fs::rename(&temp, path)?;
    Ok(())
}
fn entry(program: &Path) -> Result<String> {
    // In a desktop entry the string itself is escaped once more.
    let exec = quoted(program)?.replace('\\', "\\\\");
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=ARGUS IDE\nComment=Editor local cu agenți și voce\nExec={exec} --recent %f\nIcon=argus-nativ\nTerminal=false\nCategories=Development;IDE;\nMimeType=inode/directory;\nStartupNotify=false\n{MARK}\n"
    ))
}
pub fn install() -> Result<String> {
    let at = Places::user()?;
    let text = install_at(&at, &std::env::current_exe()?)?;
    let _ = std::process::Command::new("update-desktop-database").arg(at.data.join("applications")).output();
    Ok(text)
}
fn install_at(at: &Places, from: &Path) -> Result<String> {
    let bytes = fs::read(from)?;
    ensure!(bytes.starts_with(b"\x7fELF"), "Programul curent nu este un executabil Linux");
    let program = at.program();
    let link = at.link();
    ensure!(
        !fs::symlink_metadata(&link).is_ok() || fs::read_link(&link).is_ok_and(|p| p == program),
        "{} există și nu aparține ARGUS. Mută-l, apoi repetă instalarea",
        link.display()
    );
    let update = program.is_file();
    if update && fs::read(&program)? != bytes {
        // The version that worked stays beside the new one.
        fs::rename(&program, at.previous())?;
    }
    put(&program, &bytes, 0o755)?;
    ensure!(sha_file(&program)? == sha_file(from)?, "Copia instalată diferă de original");
    let mut icon = std::io::Cursor::new(vec![]);
    image::write_buffer_with_format(
        &mut icon,
        &Field::new(argus_particles::SEED).draw(512, 512, 5.7, View::Icon),
        512,
        512,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )?;
    put(&at.icon(), icon.get_ref(), 0o644)?;
    put(&at.entry(), entry(&program)?.as_bytes(), 0o644)?;
    // The package may be deleted after the installation.
    let (near, far) = (from.with_file_name(SUPPLIES), program.with_file_name(SUPPLIES));
    if near.is_dir() && near != far {
        fs::create_dir_all(&far)?;
        for f in fs::read_dir(&near)? {
            let f = f?;
            let (size, name) = (f.metadata()?.len(), f.file_name());
            if f.file_type()?.is_file() && supply_in(&far, &name.to_string_lossy(), size).is_none() {
                fs::copy(f.path(), far.join(name))?;
            }
        }
    }
    if fs::symlink_metadata(&link).is_err() {
        fs::create_dir_all(&at.bin)?;
        std::os::unix::fs::symlink(&program, &link)?;
    }
    Ok(format!(
        "{} · {}\nÎl găsești în meniul de aplicații ca „ARGUS IDE” sau în terminal cu {}",
        if update { "Actualizat" } else { "Instalat" },
        program.display(),
        link.display()
    ))
}
/// Models and voices delivered beside the program, so the first start works
/// without a network. Whoever uses a file still checks its SHA-256.
pub fn supply(name: &str, size: u64) -> Option<PathBuf> {
    let near = std::env::current_exe().ok()?.canonicalize().ok()?.parent()?.join(SUPPLIES);
    supply_in(&near, name, size)
}
const SUPPLIES: &str = "resurse";
fn supply_in(dir: &Path, name: &str, size: u64) -> Option<PathBuf> {
    let file = dir.join(name);
    fs::symlink_metadata(&file).is_ok_and(|m| m.is_file() && m.len() == size).then_some(file)
}
fn sha_file(path: &Path) -> Result<Vec<u8>> {
    use sha2::Digest;
    Ok(sha2::Sha256::digest(fs::read(path)?).to_vec())
}
pub fn revert() -> Result<String> {
    revert_at(&Places::user()?)
}
fn revert_at(at: &Places) -> Result<String> {
    ensure!(at.previous().is_file(), "Nu există o versiune anterioară instalată");
    let swap = at.program().with_extension("schimb");
    fs::rename(at.program(), &swap)?;
    fs::rename(at.previous(), at.program())?;
    fs::rename(&swap, at.previous())?;
    Ok("Am revenit la versiunea anterioară. Repetă comanda ca să mergi înapoi la cea nouă".into())
}
pub fn remove() -> Result<String> {
    remove_at(&Places::user()?)
}
fn remove_at(at: &Places) -> Result<String> {
    let mut n = 0;
    if fs::read_link(at.link()).is_ok_and(|p| p == at.program()) {
        fs::remove_file(at.link())?;
        n += 1;
    }
    if fs::read_to_string(at.entry()).is_ok_and(|s| s.contains(MARK)) {
        for p in [at.entry(), at.icon()] {
            n += fs::remove_file(p).is_ok() as usize;
        }
    }
    for p in [at.program(), at.previous()] {
        n += fs::remove_file(p).is_ok() as usize;
    }
    // Copies made by the installation. What is in use stays with the models.
    let _ = fs::remove_dir_all(at.program().with_file_name(SUPPLIES));
    let _ = fs::remove_dir(at.data.join("argus-nativ"));
    ensure!(n > 0, "ARGUS nu este instalat pentru acest utilizator");
    Ok(format!(
        "Dezinstalat · {n} fișiere. Proiectele nu au fost atinse, iar modelele, vocile și istoricul rămân în {}",
        recovery::base().display()
    ))
}
/// The units of one project's nightly run. The run leaves proposals and a
/// report; it never writes in the project by itself.
fn units(program: &Path, root: &Path, state: &Path, time: &str, goals: &[String], check: &str) -> Result<(String, String)> {
    let (h, m) = time.split_once(':').context("Scrie ora ca 02:30")?;
    ensure!(
        h.len() == 2 && m.len() == 2 && h.parse::<u8>().is_ok_and(|h| h < 24) && m.parse::<u8>().is_ok_and(|m| m < 60),
        "Scrie ora ca 02:30"
    );
    ensure!(!goals.is_empty(), "Scrie cel puțin un obiectiv");
    let mut exec = quoted(program)?.replace('$', "$$").replace("\\$$", "$$");
    for g in goals {
        let g = quoted(Path::new(g))?.replace("\\$", "$$").replace("\\`", "`");
        exec += &format!(" --noapte {g}");
    }
    if !check.is_empty() {
        exec += &format!(" {check}");
    }
    exec += &format!(" {}", quoted(root)?.replace("\\$", "$$").replace("\\`", "`"));
    let state = quoted(Path::new(&format!("XDG_STATE_HOME={}", state.to_str().context("Cale invalidă")?)))?
        .replace("\\$", "$")
        .replace("\\`", "`");
    let service = format!(
        "[Unit]\nDescription=ARGUS lucru peste noapte\n[Service]\nType=oneshot\nEnvironment={state}\nExecStart={exec}\nNice=10\nIOSchedulingClass=idle\nTimeoutStartSec=12h\nNoNewPrivileges=yes\n"
    );
    let timer = format!(
        "[Unit]\nDescription=ARGUS lucru peste noapte\n[Timer]\nOnCalendar=*-*-* {time}:00\nPersistent=false\nWakeSystem=no\n[Install]\nWantedBy=timers.target\n"
    );
    Ok((service, timer))
}
fn unit(root: &Path) -> String {
    format!("argus-noapte-{}", &sha(root.as_os_str().as_encoded_bytes())[..12])
}
fn systemctl(args: &[&str]) -> Result<String> {
    let out = std::process::Command::new("systemctl")
        .arg("--user")
        .args(args)
        .output()
        .context("Acest sistem nu are systemd. Folosește planificatorul lui cu argus --noapte „obiectiv” proiect")?;
    ensure!(out.status.success(), "systemd a refuzat · {}", String::from_utf8_lossy(&out.stderr).trim());
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}
pub fn schedule(root: &Path, time: &str, goals: &[String], check: &str) -> Result<String> {
    let at = Places::user()?;
    let program = if at.program().is_file() { at.program() } else { std::env::current_exe()? };
    let base = recovery::base();
    let (service, timer) = units(&program, root, base.parent().context("Stare invalidă")?, time, goals, check)?;
    let dir = at.config.join("systemd/user");
    let name = unit(root);
    put(&dir.join(format!("{name}.service")), service.as_bytes(), 0o644)?;
    put(&dir.join(format!("{name}.timer")), timer.as_bytes(), 0o644)?;
    systemctl(&["daemon-reload"])?;
    systemctl(&["enable", "--now", &format!("{name}.timer")])?;
    systemctl(&["restart", &format!("{name}.timer")])?;
    Ok(format!("Programat zilnic la {time} · {} obiective. Calculatorul trebuie să fie pornit la ora aceea", goals.len()))
}
pub fn scheduled(root: &Path) -> bool {
    Places::user().is_ok_and(|p| p.config.join("systemd/user").join(unit(root) + ".timer").is_file())
}
pub fn unschedule(root: &Path) -> Result<String> {
    let dir = Places::user()?.config.join("systemd/user");
    let name = unit(root);
    ensure!(dir.join(format!("{name}.timer")).is_file(), "Nu există lucru de noapte programat pentru acest proiect");
    let _ = systemctl(&["disable", "--now", &format!("{name}.timer")]);
    for end in ["service", "timer"] {
        fs::remove_file(dir.join(format!("{name}.{end}")))?;
    }
    let _ = systemctl(&["daemon-reload"]);
    Ok("Programarea de noapte a fost oprită".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_update_revert_and_remove() -> Result<()> {
        let base = std::env::temp_dir().join(format!("argus-instalare-{} $x", unique()));
        let at = Places { data: base.join("data"), config: base.join("config"), bin: base.join("bin") };
        let (one, two) = (base.join("unu"), base.join("doi"));
        fs::create_dir_all(&base)?;
        fs::write(&one, b"\x7fELF1")?;
        fs::write(&two, b"\x7fELF2")?;
        fs::create_dir(base.join(SUPPLIES))?;
        fs::write(base.join(SUPPLIES).join("voce.bin"), "voce")?;
        assert!(install_at(&at, &one)?.starts_with("Instalat"));
        assert!(revert_at(&at).is_err());
        let far = at.program().with_file_name(SUPPLIES);
        assert!(supply_in(&far, "voce.bin", 4).is_some() && supply_in(&far, "voce.bin", 5).is_none());
        assert!(install_at(&at, &two)?.starts_with("Actualizat"));
        assert_eq!(fs::read(at.link())?, b"\x7fELF2");
        revert_at(&at)?;
        assert_eq!(fs::read(at.link())?, b"\x7fELF1");
        assert!(image::open(at.icon()).is_ok());
        if let Ok(out) = std::process::Command::new("desktop-file-validate").arg(at.entry()).output() {
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        }
        // Another program's command is not replaced.
        fs::remove_file(at.link())?;
        fs::write(at.link(), "altul")?;
        assert!(install_at(&at, &one).is_err());
        remove_at(&at)?;
        assert!(!far.exists() && at.link().is_file() && !at.program().exists() && !at.entry().exists());
        assert!(remove_at(&at).is_err());
        fs::remove_dir_all(base)?;
        Ok(())
    }
    #[test]
    fn night_units_keep_the_goal_as_one_argument() -> Result<()> {
        let goals = ["Repară \"aria\" la 100% din $HOME".to_owned()];
        assert!(units(Path::new("/a"), Path::new("/p"), Path::new("/s"), "25:00", &goals, "").is_err());
        assert!(units(Path::new("/a"), Path::new("/p"), Path::new("/s"), "02:30", &["a\nExecStart=/rau".into()], "").is_err());
        let (service, timer) = units(Path::new("/bin/echo"), Path::new("/tmp/un proiect"), Path::new("/s"), "02:30", &goals, "--verifica-cargo")?;
        assert!(service.contains(r#"--noapte "Repară \"aria\" la 100%% din $$HOME" --verifica-cargo "/tmp/un proiect""#), "{service}");
        let dir = std::env::temp_dir().join(format!("argus-unitati-{}", unique()));
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("argus-t.service"), service)?;
        fs::write(dir.join("argus-t.timer"), timer)?;
        if let Ok(out) = std::process::Command::new("systemd-analyze").args(["verify", "--user"]).arg(dir.join("argus-t.timer")).output() {
            let text = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(!text.contains("argus-t."), "{text}");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
