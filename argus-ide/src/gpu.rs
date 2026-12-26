//! Finds out what this computer has and uses it. A video card of any maker is
//! tried in a separate process against the processor, on the owner's own model.
//! It is used only when it is faster and gives the same words. A driver that
//! breaks cannot take ARGUS with it: the processor goes on.
use super::*;
use crate::hardware::{self, MIB};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::{c_char, c_void, CString};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
extern "C" {
    fn arg_gpu_open() -> i32;
    fn arg_gpu_count() -> i32;
    fn arg_gpu_info(i: i32, name: *mut c_char, size: i32, free: *mut u64, total: *mut u64, shared: *mut i32) -> i32;
    fn arg_gpu_use(i: i32, keep: u64, tokens: u64);
    fn arg_gpu_trial(path: *const c_char, index: i32, threads: i32, keep: u64, tokens: u64, out: *mut f64) -> i32;
    fn arg_gpu_layers(m: *const c_void, of: *mut i32) -> i32;
}
const PATIENCE: Duration = Duration::from_secs(240);
/// How much faster the card must be to be worth it.
const GAIN: f64 = 1.15;
/// Different arithmetic may change a word now and then, not more.
const AGREE: f64 = 0.8;
static FAULT: AtomicBool = AtomicBool::new(false);
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Trial {
    pub name: String,
    pub index: i32,
    pub shared: bool,
    pub free: u64,
    pub total: u64,
    /// Words read and written each second, on the processor and on the card.
    pub cpu: [f64; 2],
    pub gpu: [f64; 2],
    pub same: f64,
    pub layers: i32,
    pub of: i32,
    /// Empty when the card may be used.
    pub why: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub off: bool,
    /// The cards, their drivers and the edition of ARGUS.
    pub key: String,
    /// Results for each model.
    pub models: BTreeMap<String, Vec<Trial>>,
    /// Loads on the card that did not end properly, in a row.
    pub open: u32,
}
fn file(home: &Path) -> PathBuf {
    home.join("placa.json")
}
pub fn record(home: &Path) -> Record {
    let mut r: Record = fs::read(file(home)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let key = key(Path::new("/"));
    if r.key != key {
        r = Record { off: r.off, key, ..Record::default() };
    }
    r
}
fn keep(home: &Path, r: &Record) -> Result<()> {
    atomic(&file(home), &serde_json::to_vec_pretty(r)?)
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub maker: &'static str,
    pub name: String,
    pub driver: String,
    pub memory: Option<u64>,
}
fn line(p: PathBuf) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_owned()
}
/// What the kernel shows, without opening any driver.
pub fn cards(at: &Path) -> Vec<Card> {
    let mut list = fs::read_dir(at.join("sys/bus/pci/devices")).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    list.sort();
    let names = ["usr/share/hwdata/pci.ids", "usr/share/misc/pci.ids"].iter().map(|p| line(at.join(p))).find(|s| !s.is_empty()).unwrap_or_default();
    list.iter()
        .filter(|d| line(d.join("class")).starts_with("0x03"))
        .map(|d| {
            let (vendor, device) = (line(d.join("vendor")), line(d.join("device")));
            let maker = match vendor.as_str() {
                "0x10de" => "NVIDIA",
                "0x1002" | "0x1022" => "AMD",
                "0x8086" => "Intel",
                _ => "alt producător",
            };
            let known = names
                .split(&format!("\n{}  ", vendor.trim_start_matches("0x")))
                .nth(1)
                .and_then(|s| s.lines().skip(1).take_while(|l| l.starts_with('\t') || l.starts_with('#')).find_map(|l| l.strip_prefix(&format!("\t{}  ", device.trim_start_matches("0x")))));
            Card {
                maker,
                name: known.map_or(format!("{vendor}:{device}"), str::to_owned),
                driver: fs::read_link(d.join("driver")).ok().and_then(|p| Some(p.file_name()?.to_string_lossy().into_owned())).unwrap_or_default(),
                memory: line(d.join("mem_info_vram_total")).parse().ok(),
            }
        })
        .collect()
}
/// Changes when a card, a driver or ARGUS changes, so the trial is repeated.
fn key(at: &Path) -> String {
    let mut s = format!("{} {}\n", env!("CARGO_PKG_VERSION"), line(at.join("proc/driver/nvidia/version")));
    for c in cards(at) {
        s += &format!("{c:?}\n");
    }
    for dir in ["usr/share/vulkan/icd.d", "etc/vulkan/icd.d"] {
        let mut v = fs::read_dir(at.join(dir))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| Some(format!("{:?} {:?}\n", e.path(), e.metadata().ok()?.modified().ok()?)))
            .collect::<Vec<_>>();
        v.sort();
        s += &v.concat();
    }
    s += &std::env::var("GGML_VK_VISIBLE_DEVICES").unwrap_or_default();
    sha(&s)
}
fn present() -> bool {
    std::env::var_os("GGML_VK_VISIBLE_DEVICES").is_some() || !cards(Path::new("/")).is_empty()
}
/// Memory of the card that stays free, for the screen and for calculations.
fn spare(shared: bool) -> u64 {
    if shared { hardware::RESERVE + 1024 * MIB } else { 900 * MIB }
}
/// The part of the trial that runs in its own process.
pub fn child(model: &Path) -> Result<()> {
    let state = unsafe { arg_gpu_open() };
    let mut out = std::io::stdout();
    if state != 1 {
        writeln!(out, "{}", serde_json::json!({"state": state}))?;
        return Ok(());
    }
    let path = CString::new(model.as_os_str().as_encoded_bytes())?;
    for i in 0..unsafe { arg_gpu_count() } {
        let mut t = Trial { index: i, ..Trial::default() };
        let (mut name, mut shared) = ([0 as c_char; 256], 0);
        if unsafe { arg_gpu_info(i, name.as_mut_ptr(), 256, &mut t.free, &mut t.total, &mut shared) } != 0 {
            continue;
        }
        t.name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned();
        t.shared = shared != 0;
        // Written before the work, so a crash still says which card it was.
        t.why = "driverul s-a oprit în timpul probei".into();
        writeln!(out, "{}", serde_json::to_string(&t)?)?;
        out.flush()?;
        if model.as_os_str().is_empty() {
            continue;
        }
        let mut v = [0f64; 8];
        let code = unsafe { arg_gpu_trial(path.as_ptr(), i, hardware::workers(), spare(t.shared), crate::master::planning(), v.as_mut_ptr()) };
        (t.cpu, t.gpu, t.same, t.layers, t.of) = ([v[0], v[1]], [v[2], v[3]], v[4], v[5] as i32, v[6] as i32);
        t.why = judge(&t, code);
        writeln!(out, "{}", serde_json::to_string(&t)?)?;
        out.flush()?;
    }
    Ok(())
}
/// Time for a usual request: much to read, less to write.
fn time(v: [f64; 2]) -> f64 {
    2000. / v[0].max(0.001) + 300. / v[1].max(0.001)
}
fn judge(t: &Trial, code: i32) -> String {
    match code {
        0 if t.same < AGREE => format!("rezultate diferite de procesor, {:.0}% la fel", t.same * 100.),
        0 if time(t.cpu) < time(t.gpu) * GAIN => "procesorul este la fel de rapid sau mai rapid".into(),
        0 => String::new(),
        -2 => "memoria plăcii nu ajunge pentru acest model".into(),
        n => format!("proba nu a reușit, cod {n}"),
    }
}
fn parse(text: &str) -> Vec<Trial> {
    let mut out: Vec<Trial> = vec![];
    for t in text.lines().filter_map(|l| serde_json::from_str::<Trial>(l).ok()).filter(|t| !t.name.is_empty()) {
        out.retain(|o| o.index != t.index);
        out.push(t);
    }
    out
}
fn measure(exe: &Path, model: &Path, stop: &AtomicBool) -> Result<Vec<Trial>> {
    let mut c = Command::new(exe).arg("--proba-placii").arg(model).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let mut pipe = c.stdout.take().context("Proba nu are ieșire")?;
    let reader = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = std::io::Read::read_to_string(&mut pipe, &mut s);
        s
    });
    let start = Instant::now();
    while c.try_wait()?.is_none() {
        if stop.load(Ordering::Acquire) || start.elapsed() > PATIENCE {
            let _ = c.kill();
            let _ = c.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let text = reader.join().unwrap_or_default();
    ensure!(!stop.load(Ordering::Acquire), "Încărcare anulată");
    Ok(parse(&text))
}
fn best(v: &[Trial]) -> Option<&Trial> {
    v.iter().filter(|t| t.why.is_empty() && t.layers > 0).min_by(|a, b| time(a.gpu).total_cmp(&time(b.gpu)))
}
/// Decides where the next model works. Gives the part of the model that stays
/// in the memory of the computer, from 0 to 1.
pub fn prepare(home: &Path, model: &Path, hash: &str, say: &dyn Fn(&str), stop: &AtomicBool) -> Result<f64> {
    unsafe { arg_gpu_use(-1, 0, 0) };
    let mut r = record(home);
    if r.off || !present() || cfg!(test) {
        return Ok(1.);
    }
    if r.open >= 2 {
        // Two loads in a row ended together with ARGUS.
        for t in r.models.values_mut().flatten().filter(|t| t.why.is_empty()) {
            t.why = "ARGUS s-a oprit de două ori cu modelul pe placă".into();
        }
        r.open = 0;
        keep(home, &r)?;
    }
    if !r.models.contains_key(hash) {
        say("Probez placa video, o singură dată pentru acest model");
        let v = measure(&std::env::current_exe()?, model, stop)?;
        r.models.insert(hash.into(), v);
        keep(home, &r)?;
    }
    let Some(t) = best(&r.models[hash]).cloned() else {
        return Ok(1.);
    };
    if unsafe { arg_gpu_open() } != 1 {
        return Ok(1.);
    }
    r.open += 1;
    keep(home, &r)?;
    unsafe { arg_gpu_use(t.index, spare(t.shared), crate::master::planning()) };
    say(&format!("Placa video · {}", t.name));
    // A card that shares the memory of the computer saves nothing.
    Ok(if t.shared { 1. } else { 1. - f64::from(t.layers) / f64::from(t.of.max(1)) })
}
/// The model was released or the program ended as it should.
pub fn closed(home: &Path) {
    let mut r = record(home);
    if r.open > 0 {
        r.open = 0;
        let _ = keep(home, &r);
    }
}
pub fn processor_only() {
    unsafe { arg_gpu_use(-1, 0, 0) };
}
pub fn layers(m: *const c_void) -> (i32, i32) {
    let mut of = 0;
    (unsafe { arg_gpu_layers(m, &mut of) }, of)
}
/// Called when a request failed for a reason that is not its own.
pub fn fault(m: *const c_void, code: i32) {
    if matches!(code, -2 | -6 | -9) && !m.is_null() && layers(m).0 > 0 {
        FAULT.store(true, Ordering::Release);
    }
}
/// The biggest separate card that is not known to fail, for choosing a model.
pub fn dedicated(home: &Path) -> Option<u64> {
    let r = record(home);
    if r.off || r.models.values().flatten().any(|t| !t.why.is_empty() && !t.why.starts_with("memoria")) {
        return None;
    }
    let known = r.models.values().flatten().filter(|t| !t.shared).map(|t| t.total).max();
    known.or_else(|| cards(Path::new("/")).iter().filter(|c| c.maker != "Intel").filter_map(|c| c.memory).max())
}
fn speed(v: [f64; 2]) -> String {
    format!("citește {:.0} și scrie {:.1} tokeni pe secundă", v[0], v[1])
}
impl App {
    pub(crate) fn gpu_tick(&mut self) -> Result<bool> {
        if self.ai.busy || !FAULT.swap(false, Ordering::AcqRel) {
            return Ok(false);
        }
        let mut r = record(&self.models_dir());
        for t in r.models.values_mut().flatten().filter(|t| t.why.is_empty()) {
            t.why = "a dat o eroare în timpul lucrului".into();
        }
        r.open = 0;
        keep(&self.models_dir(), &r)?;
        log(&self.home, "placă video", "oprită după eroare")?;
        self.ai.begin(assistant::Request::Reload)?;
        self.report("Placa video a dat o eroare. Trec modelul pe procesor și poți relua cererea");
        Ok(true)
    }
    /// The whole computer, as ARGUS sees and uses it.
    pub(crate) fn computer(&self) -> String {
        let root = Path::new("/");
        let cpu = hardware::processor(root);
        let (total, free) = hardware::memory();
        let mut s = format!(
            "# Calculatorul tău\n\n**Procesor:** {}\n- {} nuclee, {} fire{}\n- instrucțiuni folosite: {}\n- ARGUS lucrează cu {} fire pentru AI\n\n**Memorie:** {} MiB, liberă {} MiB\n",
            cpu.name,
            cpu.cores,
            cpu.threads,
            if cpu.fast < cpu.cores { format!(", din care {} rapide", cpu.fast) } else { String::new() },
            hardware::kernel(),
            hardware::workers(),
            total / MIB,
            free / MIB
        );
        if let Ok(d) = hardware::disk(&self.home) {
            s += &format!("**Disc liber:** {} MiB\n", d / MIB);
        }
        s += &format!("**Energie:** {}\n\n**Plăci video**\n", self.power_text());
        let (cards, r) = (cards(root), record(&self.models_dir()));
        for c in &cards {
            s += &format!("- {} {}, {}\n", c.maker, c.name, if c.driver.is_empty() { "fără driver".into() } else { format!("driver {}", c.driver) });
        }
        if cards.is_empty() {
            s += "- nicio placă găsită, AI lucrează pe procesor\n";
        }
        let active = &self.ai.active;
        let trials = r.models.iter().find(|(h, _)| active.ends_with(&h[..12.min(h.len())])).map(|m| m.1.as_slice()).unwrap_or_default();
        for t in trials {
            s += &format!("\n**{}** · {}\n- procesorul {}\n", t.name, if t.why.is_empty() { format!("folosită pentru {} din {} straturi", t.layers, t.of) } else { format!("nefolosită: {}", t.why) }, speed(t.cpu));
            if t.gpu[0] > 0. {
                s += &format!("- placa {}, cu {:.0}% aceleași cuvinte\n", speed(t.gpu), t.same * 100.);
            }
        }
        if r.off {
            s += "\nPlaca video este oprită de tine.\n";
        } else if trials.is_empty() && !cards.is_empty() {
            s += match unsafe { arg_gpu_open() } {
                -1 => "\nLipsește biblioteca Vulkan. Pe Ubuntu instalează `libvulkan1` și driverul plăcii: `mesa-vulkan-drivers` pentru AMD și Intel sau driverul NVIDIA.\n",
                -2 => "\nDriverul instalat nu oferă Vulkan pentru această placă. Pe Ubuntu instalează `mesa-vulkan-drivers` pentru AMD și Intel sau driverul NVIDIA.\n",
                -3 => "\nAceastă ediție este compilată numai pentru procesor.\n",
                _ => "\nPlaca va fi probată la următoarea încărcare a modelului.\n",
            };
        }
        s + &format!("\nGrafica ferestrei se adaptează singură. Acum este {}.\n", if self.pace.eco { "economică" } else { "completă" })
    }
    pub(crate) fn hardware_action(&mut self, arg: &str) -> Result<()> {
        match arg {
            "" => {
                let off = record(&self.models_dir()).off;
                self.menu(
                    "Calculatorul tău",
                    vec![
                        ("Vezi ce am găsit și ce folosesc".into(), "hardware:show".into()),
                        (if off { "Folosește placa video când ajută" } else { "Folosește numai procesorul" }.into(), "hardware:switch".into()),
                        ("Probează din nou placa video".into(), "hardware:again".into()),
                    ],
                );
            }
            "show" => {
                let text = self.computer();
                self.report(&text);
                self.show_dock = true;
            }
            "switch" | "again" => {
                ensure!(!self.ai.busy && !self.team.working(), "Așteaptă să se termine lucrul modelului");
                let mut r = record(&self.models_dir());
                if arg == "switch" {
                    r.off = !r.off;
                } else {
                    r.models.clear();
                }
                r.open = 0;
                keep(&self.models_dir(), &r)?;
                if self.ai.active.is_empty() {
                    self.report("Se aplică la încărcarea modelului");
                } else {
                    self.ai.begin(assistant::Request::Reload)?;
                }
            }
            _ => bail!("Acțiune necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn put(at: &Path, path: &str, text: &str) -> Result<()> {
        let p = at.join(path);
        fs::create_dir_all(p.parent().unwrap())?;
        Ok(fs::write(p, format!("{text}\n"))?)
    }
    #[test]
    fn cards_of_any_maker_are_named() -> Result<()> {
        let at = std::env::temp_dir().join(format!("argus-placi-{}", unique()));
        fs::create_dir_all(&at)?;
        assert!(cards(&at).is_empty());
        let before = key(&at);
        for (slot, vendor, device, class) in [("0000:00:02.0", "0x8086", "0x9a49", "0x030000"), ("0000:01:00.0", "0x10de", "0x2684", "0x030000"), ("0000:03:00.0", "0x1002", "0x73df", "0x038000"), ("0000:04:00.0", "0x144d", "0xa80a", "0x010802")] {
            for (f, t) in [("vendor", vendor), ("device", device), ("class", class)] {
                put(&at, &format!("sys/bus/pci/devices/{slot}/{f}"), t)?;
            }
        }
        put(&at, "sys/bus/pci/devices/0000:03:00.0/mem_info_vram_total", "12868124672")?;
        std::os::unix::fs::symlink("../../drivers/nvidia", at.join("sys/bus/pci/devices/0000:01:00.0/driver"))?;
        put(&at, "usr/share/misc/pci.ids", "# listă\n10de  NVIDIA Corporation\n\t2684  AD102 [GeForce RTX 4090]\n\t\t1043 88e2  Placă\n8086  Intel Corporation\n\t9a49  TigerLake-LP GT2 [Iris Xe Graphics]")?;
        let v = cards(&at);
        assert_eq!(v.iter().map(|c| (c.maker, c.name.as_str())).collect::<Vec<_>>(), [("Intel", "TigerLake-LP GT2 [Iris Xe Graphics]"), ("NVIDIA", "AD102 [GeForce RTX 4090]"), ("AMD", "0x1002:0x73df")]);
        assert_eq!((v[1].driver.as_str(), v[2].memory), ("nvidia", Some(12868124672)));
        // A new card is tried again.
        assert_ne!(key(&at), before);
        fs::remove_dir_all(at)?;
        Ok(())
    }
    #[test]
    fn a_card_is_used_only_when_it_is_faster_and_right() {
        let t = Trial { name: "a".into(), cpu: [40., 8.], gpu: [900., 60.], same: 1., layers: 37, of: 37, ..Trial::default() };
        assert_eq!(judge(&t, 0), "");
        assert!(judge(&Trial { same: 0.2, ..t.clone() }, 0).contains("diferite"));
        assert!(judge(&Trial { gpu: [41., 8.], ..t.clone() }, 0).contains("procesorul"));
        assert!(judge(&t, -2).contains("memoria") && judge(&t, -9).contains("-9"));
        // The process ended after it announced the second card.
        let slow = Trial { index: 1, gpu: [100., 10.], ..t.clone() };
        let dead = Trial { index: 2, why: "driverul s-a oprit".into(), ..Trial { name: "c".into(), ..Trial::default() } };
        let text = [&Trial { why: "x".into(), ..t.clone() }, &t, &slow, &dead].map(|t| serde_json::to_string(t).unwrap()).join("\n") + "\n{\"index\":";
        let v = parse(&text);
        assert_eq!(v.len(), 3);
        assert_eq!(best(&v).unwrap().index, 0);
        assert!(best(&v[2..]).is_none());
    }
    /// With `GGML_VK_VISIBLE_DEVICES=0`, a software driver, `ARGUS_EXE` and `ARGUS_GGUF`.
    #[test]
    #[ignore = "cere un driver Vulkan și un model"]
    fn the_whole_path_works_with_a_driver() -> Result<()> {
        let (exe, model) = (PathBuf::from(std::env::var("ARGUS_EXE")?), PathBuf::from(std::env::var("ARGUS_GGUF")?));
        let v = measure(&exe, &model, &AtomicBool::new(false))?;
        println!("{v:#?}");
        ensure!(v.len() == 1 && v[0].same >= AGREE && v[0].layers == v[0].of && v[0].gpu[1] > 0., "{v:?}");
        Ok(())
    }
}
