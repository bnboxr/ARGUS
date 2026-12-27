//! Work that does not stop with the lid. While ARGUS has something to do, the
//! computer is asked to stay awake, also with the lid closed. On a low battery
//! or when it gets hot, the request is given back: the computer sleeps, the work
//! waits in memory and on disk, and goes on by itself after waking.
use super::*;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
const LOOK: Duration = Duration::from_secs(3);
/// Below this charge, without a charger, the computer may sleep.
const CHARGE: u64 = 20;
/// Enough again. The space between them avoids changes back and forth.
const ENOUGH: u64 = 25;
const HOT: i64 = 92;
const COOL: i64 = 80;
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    /// `None` on computers without a lid.
    pub closed: Option<bool>,
    /// `None` when it cannot be told. Desktops count as connected.
    pub plugged: Option<bool>,
    pub charge: Option<u64>,
    pub heat: Option<i64>,
}
fn text(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_owned()
}
fn inside(p: &Path) -> Vec<PathBuf> {
    let mut v = fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    v.sort();
    v
}
/// Reads what the kernel shows below `at`, which is `/` outside of tests.
pub fn read_at(at: &Path) -> Reading {
    let closed = inside(&at.join("proc/acpi/button/lid")).iter().map(|d| text(&d.join("state"))).find(|s| !s.is_empty()).map(|s| s.contains("closed"));
    let (mut mains, mut charge, mut discharging) = (None::<bool>, None::<u64>, false);
    for d in inside(&at.join("sys/class/power_supply")) {
        // The battery of a mouse says nothing about the computer.
        if text(&d.join("scope")) == "Device" {
            continue;
        }
        match text(&d.join("type")).as_str() {
            "Battery" => {
                if let Ok(n) = text(&d.join("capacity")).parse::<u64>() {
                    charge = Some(charge.map_or(n, |c| c.max(n)));
                }
                discharging |= text(&d.join("status")) == "Discharging";
            }
            "Mains" | "USB" => {
                if let Ok(n) = text(&d.join("online")).parse::<u8>() {
                    mains = Some(mains.unwrap_or(false) || n > 0);
                }
            }
            _ => {}
        }
    }
    let plugged = if discharging { Some(false) } else { mains.or(charge.map(|_| true)).or(Some(true)) };
    let heat = inside(&at.join("sys/class/thermal"))
        .iter()
        .filter(|d| {
            let kind = text(&d.join("type")).to_lowercase();
            ["pkg", "cpu", "soc", "acpitz", "k10temp", "tctl"].iter().any(|k| kind.contains(k))
        })
        .filter_map(|d| text(&d.join("temp")).parse::<i64>().ok())
        .map(|t| t / 1000)
        .filter(|t| (1..150).contains(t))
        .max();
    Reading { closed, plugged, charge, heat }
}
/// Time in which the computer slept since it started, in seconds.
fn slept() -> f64 {
    let read = |id| {
        let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
        unsafe { libc::clock_gettime(id, &mut t) };
        t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
    };
    read(libc::CLOCK_BOOTTIME) - read(libc::CLOCK_MONOTONIC)
}
/// The request to stay awake. It ends with this value or with ARGUS.
struct Hold(Child);
impl Hold {
    fn take() -> Option<Self> {
        let mut c = Command::new("systemd-inhibit");
        c.args(["--what=idle:sleep:handle-lid-switch", "--mode=block", "--who=ARGUS", "--why=ARGUS are de lucru", "sleep", "infinity"])
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // A crash of ARGUS must not keep the computer awake for ever.
        unsafe {
            c.pre_exec(|| {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            })
        };
        c.spawn().ok().map(Self)
    }
    fn alive(&mut self) -> bool {
        matches!(self.0.try_wait(), Ok(None))
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        unsafe { libc::kill(-(self.0.id() as i32), libc::SIGTERM) };
        let _ = self.0.wait();
    }
}
pub struct Power {
    pub at: PathBuf,
    pub now: Reading,
    hold: Option<Hold>,
    /// The system refused, so it is not asked again and again.
    refused: Option<Instant>,
    resting: bool,
    last: Option<Instant>,
    slept: f64,
}
impl Default for Power {
    fn default() -> Self {
        Self { at: "/".into(), now: Reading::default(), hold: None, refused: None, resting: false, last: None, slept: slept() }
    }
}
/// Whether the computer may stay awake for work.
fn fit(r: Reading, resting: bool) -> bool {
    let (charge, heat) = if resting { (ENOUGH, COOL) } else { (CHARGE, HOT) };
    let energy = r.plugged != Some(false) || r.charge.is_none_or(|c| c >= charge);
    // With the lid open the fans have air and the person decides.
    let cool = r.closed != Some(true) || r.heat.is_none_or(|h| h < heat);
    energy && cool
}
impl App {
    pub(crate) fn has_work(&self) -> bool {
        self.state.night.running || self.team.working() || self.training.is_some() || self.ai.busy || self.agent.is_some()
    }
    pub(crate) fn power_tick(&mut self) -> Result<bool> {
        if self.power.last.is_some_and(|t| t.elapsed() < LOOK) {
            return Ok(false);
        }
        self.power.last = Some(Instant::now());
        let total = slept();
        let away = total - self.power.slept;
        self.power.slept = total;
        let before = self.power.now;
        self.power.now = read_at(&self.power.at);
        let mut changed = false;
        if before.closed == Some(false) && self.power.now.closed == Some(true) {
            // Whatever comes next, sleep or an empty battery, finds it on disk.
            self.persist()?;
            log(&self.home, "clapă închisă", if self.has_work() { "lucrează" } else { "liber" })?;
        }
        if away > 5. {
            self.woke(away as u64)?;
            changed = true;
        }
        let resting = !fit(self.power.now, self.power.resting);
        if resting != self.power.resting {
            self.power.resting = resting;
            if self.has_work() {
                self.report(if resting {
                    "Bateria este aproape goală sau laptopul s-a încălzit. Las calculatorul să doarmă, iar lucrul continuă singur la trezire"
                } else {
                    "Pot lucra din nou și cu clapa închisă"
                });
                changed = true;
            }
        }
        let want = self.has_work() && !resting && !self.state.lid_sleeps;
        if !want {
            self.power.hold = None;
        } else if self.power.hold.as_mut().is_some_and(|h| !h.alive()) {
            self.power.hold = None;
            self.power.refused = Some(Instant::now());
        } else if self.power.hold.is_none() && self.power.refused.is_none_or(|t| t.elapsed() > Duration::from_secs(300)) {
            self.power.hold = Hold::take();
            if self.power.hold.is_none() {
                self.power.refused = Some(Instant::now());
            }
        }
        Ok(changed)
    }
    /// The computer slept. The work goes on from the same place.
    fn woke(&mut self, seconds: u64) -> Result<()> {
        // Hours asked for a night are hours of work.
        if self.state.night.running && self.state.night.until > 0 {
            self.state.night.until += seconds;
        }
        self.power.refused = None;
        log(&self.home, "trezire", &seconds.to_string())?;
        if self.has_work() {
            let time = if seconds < 120 { format!("{seconds} s") } else { format!("{} min", seconds / 60) };
            self.report(&format!("Calculatorul a dormit {time}. Continui de unde am rămas"));
        }
        self.persist()
    }
    pub(crate) fn power_text(&self) -> String {
        let r = self.power.now;
        let mut s = match (r.plugged, r.charge) {
            (Some(false), Some(c)) => format!("baterie {c}%"),
            (_, Some(c)) => format!("la priză, baterie {c}%"),
            _ => "la priză".into(),
        };
        if let Some(h) = r.heat {
            s += &format!(", {h} °C");
        }
        s + match (r.closed, self.state.lid_sleeps, self.power.hold.is_some(), self.power.refused.is_some()) {
            (None, ..) => "",
            (_, true, ..) => " · cu clapa închisă fac pauză",
            (_, _, true, _) => " · lucrez și cu clapa închisă",
            (_, _, _, true) => " · sistemul nu m-a lăsat să țin laptopul pornit, continui la trezire",
            _ => " · când am de lucru, continui și cu clapa închisă",
        }
    }
    pub(crate) fn lid_action(&mut self) -> Result<()> {
        self.state.lid_sleeps = !self.state.lid_sleeps;
        self.power.last = None;
        self.persist()?;
        self.report(if self.state.lid_sleeps {
            "Cu clapa închisă, ARGUS ia pauză odată cu laptopul și continuă singur la trezire"
        } else {
            "Cu clapa închisă, ARGUS lucrează mai departe cât are de lucru, bateria ajunge și laptopul nu se încinge"
        });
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
    fn any_computer_is_read() -> Result<()> {
        let at = std::env::temp_dir().join(format!("argus-putere-{}", unique()));
        fs::create_dir_all(&at)?;
        // A desktop has no battery and no lid.
        assert_eq!(read_at(&at), Reading { closed: None, plugged: Some(true), charge: None, heat: None });
        let supply = "sys/class/power_supply";
        for (p, t) in [("BAT0/type", "Battery"), ("BAT0/capacity", "57"), ("BAT0/status", "Discharging"), ("AC/type", "Mains"), ("AC/online", "0"), ("mouse/type", "Battery"), ("mouse/scope", "Device"), ("mouse/capacity", "99")] {
            put(&at, &format!("{supply}/{p}"), t)?;
        }
        put(&at, "proc/acpi/button/lid/LID0/state", "state:      closed")?;
        put(&at, "sys/class/thermal/thermal_zone3/type", "x86_pkg_temp")?;
        put(&at, "sys/class/thermal/thermal_zone3/temp", "61000")?;
        assert_eq!(read_at(&at), Reading { closed: Some(true), plugged: Some(false), charge: Some(57), heat: Some(61) });
        fs::remove_dir_all(at)?;
        Ok(())
    }
    #[test]
    fn low_battery_and_heat_let_the_computer_sleep() {
        let r = Reading { closed: Some(true), plugged: Some(false), charge: Some(60), heat: Some(70) };
        assert!(fit(r, false));
        assert!(!fit(Reading { charge: Some(19), ..r }, false));
        assert!(fit(Reading { charge: Some(5), plugged: Some(true), ..r }, false));
        assert!(!fit(Reading { heat: Some(95), ..r }, false) && fit(Reading { heat: Some(95), closed: Some(false), ..r }, false));
        // It does not switch back and forth around the limit.
        assert!(!fit(Reading { charge: Some(22), ..r }, true) && fit(Reading { charge: Some(26), ..r }, true));
        assert!(fit(Reading::default(), false));
    }
    #[test]
    fn work_goes_on_after_closing_and_after_waking() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-clapa-{}", unique()));
        let (root, home, at) = (dir.join("project"), dir.join("state"), dir.join("sys"));
        for d in [&dir, &root, &home, &at] {
            directory(d)?;
        }
        let mut app = App::new(root, true, true)?;
        app.render = false;
        app.home = home.clone();
        app.power.at = at.clone();
        put(&at, "proc/acpi/button/lid/LID0/state", "state: open")?;
        app.state.night.running = true;
        app.state.night.until = now() + 60;
        app.power_tick()?;
        put(&at, "proc/acpi/button/lid/LID0/state", "state: closed")?;
        app.power.last = None;
        app.power_tick()?;
        assert!(home.join("session.json").is_file() && app.state.night.running);
        assert!(audit::events(&home)?.iter().any(|e| e.action == "clapă închisă"));
        // Two hours of sleep do not shorten the night.
        let until = app.state.night.until;
        app.power.slept -= 7200.;
        app.power.last = None;
        assert!(app.power_tick()?);
        assert!(app.state.night.until.abs_diff(until + 7200) <= 1 && app.output.last().unwrap().contains("120 min"));
        // A night cut by an empty battery starts again. One stopped by the owner does not.
        app.persist()?;
        assert!(State::load(&home, false)?.night.cut);
        app.state.night.held = true;
        app.persist()?;
        assert!(!State::load(&home, false)?.night.cut);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
