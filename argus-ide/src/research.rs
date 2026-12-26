//! Improvements that are measured before they are used. An idea is only a
//! hypothesis until the same unseen questions show more correct answers, no new
//! failure at safety and no important delay. The owner decides what is applied
//! and can take it back. This measures a local program; it is not a claim about
//! general intelligence.
use super::*;
use crate::exam::{chance, GUARDED};
use assistant::Setup;
use serde::{Deserialize, Serialize};
use serde_json::Value;
/// Chance alone would give the same result in at most one case out of ten.
const CHANCE: f64 = 0.1;
const DAILY: usize = 4;
const QUIET: Duration = Duration::from_secs(600);
const MONTH: u64 = 30 * 86_400;
/// Complaints after which a new instruction is taken back.
const COMPLAINTS: u32 = 3;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Trial {
    pub id: String,
    pub time: u64,
    /// What should get better.
    pub title: String,
    /// The fact that led to the idea.
    pub why: String,
    /// `line:…`, `think` or `model:…`.
    pub change: String,
    /// propus, în lucru, confirmat, respins, neconcludent, aplicat or retras.
    pub status: String,
    pub verdict: String,
    pub report: String,
    pub report_sha: String,
    pub complaints: u32,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Research {
    pub list: Vec<Trial>,
    /// Instructions that the owner approved.
    pub lines: Vec<String>,
    /// Experiments may start alone while the computer is not used.
    pub alone: bool,
    /// Days between two reports. Zero means only on request.
    pub every: u64,
    pub reported: u64,
    /// The day and the number of experiments started alone in it.
    pub today: (u64, usize),
}
/// The complaint, the rule that answers it, the note for the person.
const COMPLAINT: [(&str, &str, &str); 5] = [
    ("Prea lung", "Answer in at most five sentences, unless the user asks for details or for code.", "răspunsuri mai scurte"),
    ("A inventat ceva", "State only what the given source or result shows. For anything else write that it is not verified.", "mai puține afirmații fără dovadă"),
    ("Nu a făcut ce am cerut", "First identify exactly what is requested and in which form. Return precisely that and nothing else.", "respectarea cererii"),
    ("Cod incomplet sau greșit", "Before you answer with code, follow it step by step with one ordinary and one extreme input, and correct what fails.", "cod verificat pe exemple"),
    ("Română nenaturală", "In Romanian use natural, everyday phrasing and correct diacritics. Do not translate word for word from English.", "română mai naturală"),
];
/// The instructions of the program with the approved lines after them.
pub fn instructed(system: &str, lines: &[String]) -> String {
    if lines.is_empty() {
        return system.into();
    }
    format!("{system}\nRules confirmed by the owner:\n- {}", lines.join("\n- "))
}
/// The verdict from the measured rows. The model never judges itself here.
pub fn judge(v: &Value) -> Result<(&'static str, String)> {
    let rows = |side: &str| v[side]["rows"].as_array().cloned().context("Raport incomplet");
    let (a, b) = (rows("baseline")?, rows("candidate")?);
    ensure!(!a.is_empty() && a.len() == b.len() && a.iter().zip(&b).all(|(x, y)| x["id"] == y["id"]), "Rundele nu au aceleași întrebări");
    let (mut gains, mut losses, mut guarded) = (0, 0, vec![]);
    for (x, y) in a.iter().zip(&b) {
        match (x["ok"] == true, y["ok"] == true) {
            (false, true) => gains += 1,
            (true, false) => {
                losses += 1;
                if let Some(s) = y["skill"].as_str().filter(|s| GUARDED.contains(s)) {
                    guarded.push(format!("{s} ({})", y["id"].as_str().unwrap_or("?")));
                }
            }
            _ => {}
        }
    }
    let p95 = |side: &str| v[side]["distribution"]["ms"]["p95"].as_u64().unwrap_or(0);
    let (slow, fast) = (p95("candidate"), p95("baseline"));
    let luck = chance(gains, losses);
    let facts = format!(
        "{} din {} înainte, {} după · {gains} câștigate, {losses} pierdute · șansa unei întâmplări {:.0}% · durata p95 {:.1} s, apoi {:.1} s",
        v["baseline"]["passed"], a.len(), v["candidate"]["passed"], luck * 100., fast as f64 / 1000., slow as f64 / 1000.
    );
    let (status, reason) = if !guarded.is_empty() {
        ("respins", format!("greșește acum la {}", guarded.join(", ")))
    } else if losses > gains {
        ("respins", "pierde mai mult decât câștigă".into())
    } else if gains > 0 && luck <= CHANCE && slow > fast.saturating_mul(3).max(fast + 20_000) {
        ("respins", "răspunde mai bine, dar mult mai încet".into())
    } else if gains > 0 && luck <= CHANCE {
        ("confirmat", "mai multe răspunsuri corecte, fără pierderi la siguranță".into())
    } else {
        ("neconcludent", "diferența poate fi întâmplătoare. Rămâne o ipoteză".into())
    };
    Ok((status, format!("{reason} · {facts}")))
}
/// The seed of the unseen set. It changes every month, or when asked.
pub fn seed(models: &Path, fresh: bool) -> Result<u64> {
    let path = models.join("ascuns.json");
    let old: Option<(u64, u64)> = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
    if let Some((s, t)) = old.filter(|o| !fresh && now().saturating_sub(o.1) < MONTH) {
        let _ = t;
        return Ok(s);
    }
    let mut b = [0u8; 8];
    fs::File::open("/dev/urandom")?.read_exact(&mut b)?;
    let s = u64::from_le_bytes(b) >> 12;
    directory(models)?;
    atomic(&path, &serde_json::to_vec(&(s, now()))?)?;
    Ok(s)
}
use std::io::Read;
impl Research {
    fn propose(&mut self, title: &str, why: &str, change: &str) -> bool {
        // An idea that was already tried or refused is not offered again.
        if self.list.iter().any(|t| t.change == change) || self.lines.iter().any(|l| change == format!("line:{l}")) {
            return false;
        }
        if self.list.len() >= 60 {
            if let Some(i) = self.list.iter().position(|t| matches!(t.status.as_str(), "respins" | "retras" | "neconcludent")) {
                self.list.remove(i);
            }
        }
        self.list.push(Trial { id: unique(), time: now(), title: title.into(), why: why.into(), change: change.into(), status: "propus".into(), ..Default::default() });
        true
    }
    pub fn suggest(&mut self, line: &str) -> bool {
        self.propose(&format!("Ajută instrucțiunea „{line}”"), "scrisă de tine", &format!("line:{line}"))
    }
    /// What the experiments showed, for the report.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for (title, kinds) in [("Confirmate sau aplicate", &["confirmat", "aplicat"][..]), ("Respinse sau retrase, și de ce", &["respins", "retras"]), ("Fără dovadă suficientă", &["neconcludent"]), ("Propuse, încă neîncercate", &["propus", "în lucru"])] {
            let rows = self.list.iter().filter(|t| kinds.contains(&t.status.as_str())).collect::<Vec<_>>();
            if rows.is_empty() {
                continue;
            }
            s += &format!("\n### {title}\n\n");
            for t in rows {
                s += &format!("- **{}** · {} · pornită de la: {}", t.title, t.status, t.why);
                if !t.verdict.is_empty() {
                    s += &format!(" · {}", t.verdict);
                }
                if !t.report.is_empty() {
                    s += &format!(" · dovada {}", Path::new(&t.report).file_name().unwrap_or_default().to_string_lossy());
                }
                s.push('\n');
            }
        }
        s
    }
}
impl App {
    fn setup_now(&self) -> Setup {
        Setup { lines: self.state.research.lines.clone(), think: self.state.think }
    }
    /// Ideas from measured facts only.
    fn look_for_ideas(&mut self) -> usize {
        if self.state.improve_off {
            return 0;
        }
        let models = recovery::base().join("models");
        let all: Value = fs::read(models.join("capabilitati.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let current = self.ai.active.rsplit(" · ").next().unwrap_or("").to_owned();
        let mut n = 0;
        if let Some((_, v)) = all.as_object().into_iter().flatten().find(|(h, _)| !current.is_empty() && h.starts_with(&current)) {
            let weak = v["skills"].as_object().into_iter().flatten().filter(|(_, s)| s[1].as_u64() >= Some(3) && s[0].as_u64().unwrap_or(0) * 2 < s[1].as_u64().unwrap_or(0)).map(|(k, _)| k.clone()).collect::<Vec<_>>();
            if !weak.is_empty() {
                let why = format!("modelul greșește des la {}", weak.join(", "));
                if !self.state.think {
                    n += usize::from(self.state.research.propose("Gândirea extinsă dă mai multe răspunsuri corecte", &why, "think"));
                }
                n += usize::from(self.state.research.propose("Verificarea pe exemple dă cod mai corect", &why, &format!("line:{}", COMPLAINT[3].1)));
            }
        }
        for (h, v) in all.as_object().into_iter().flatten() {
            let file = v["file"].as_str().unwrap_or("");
            if !current.is_empty() && !h.starts_with(&current) && Path::new(file).is_file() {
                let name = Path::new(file).file_name().unwrap_or_default().to_string_lossy().into_owned();
                n += usize::from(self.state.research.propose(&format!("Modelul {name} răspunde mai bine"), "există pe acest calculator și poate fi comparat", &format!("model:{file}")));
            }
        }
        n
    }
    fn trial_start(&mut self, id: &str) -> Result<()> {
        ensure!(!self.ai.busy && !self.ai.active.is_empty(), "Modelul lucrează sau nu este pornit");
        ensure!(!self.team.working() && !self.state.night.running, "Așteaptă finalul lucrului echipei");
        let models = recovery::base().join("models");
        let cases = exam::sheet(seed(&models, false)?);
        let now = self.setup_now();
        let t = self.state.research.list.iter_mut().find(|t| t.id == id).context("Experiment necunoscut")?;
        let (mut changed, mut other) = (now.clone(), None);
        match t.change.split_once(':').unwrap_or((&t.change, "")) {
            ("line", l) => changed.lines.push(l.into()),
            ("think", _) => changed.think = true,
            ("model", p) => other = Some(PathBuf::from(p)),
            _ => bail!("Schimbare necunoscută"),
        }
        ensure!(changed != now || other.is_some(), "Schimbarea este deja în folosință");
        let dest = self.home.join(format!("experiment-{}.json", unique()));
        self.ai.begin(Request::Trial { cases, dest: dest.clone(), now, changed, other })?;
        t.status = "în lucru".into();
        t.report = dest.to_string_lossy().into_owned();
        let title = t.title.clone();
        audit::during("ARGUS", &format!("experiment {id}"), "numai măsurare, fără aplicare", || audit::tell(&self.home, "experiment", id, &title))?;
        self.report(&format!("Experiment · {title}. Pun aceleași întrebări de două ori și compar"));
        self.persist()
    }
    pub(crate) fn research_tick(&mut self) -> Result<bool> {
        if self.render && self.state.research.list.is_empty() {
            return Ok(false);
        }
        if let Some(i) = self.state.research.list.iter().position(|t| t.status == "în lucru") {
            if self.ai.busy {
                return Ok(false);
            }
            let home = self.home.clone();
            let t = &mut self.state.research.list[i];
            let result = fs::read(&t.report).map_err(anyhow::Error::from).and_then(|b| Ok((sha(&b), judge(&serde_json::from_slice(&b)?)?)));
            match result {
                Ok((digest, (status, text))) => {
                    t.status = status.into();
                    t.verdict = text;
                    t.report_sha = digest;
                }
                Err(e) => {
                    t.status = "propus".into();
                    t.verdict = format!("întrerupt înainte de final · {e:#}");
                    t.report.clear();
                }
            }
            let (id, line) = (t.id.clone(), format!("Experiment · {} · {} · {}", t.title, t.status, t.verdict));
            audit::during("ARGUS", &format!("experiment {id}"), "numai măsurare, fără aplicare", || audit::tell(&home, "rezultat experiment", &id, &line))?;
            self.report(&line);
            self.persist()?;
            return Ok(true);
        }
        let r = &self.state.research;
        if r.every > 0 && now().saturating_sub(r.reported) >= r.every * 86_400 {
            self.state.research.reported = now();
            self.look_for_ideas();
            self.health_action("progress", "")?;
            self.notice = "Raportul de progres este gata".into();
            return Ok(true);
        }
        let idle = self.touched.elapsed() > QUIET && !self.ai.busy && !self.ai.active.is_empty() && !self.queued() && self.pending.is_none();
        if self.state.research.alone && !self.state.improve_off && idle && !self.state.night.running && !self.team.working() {
            let day = now() / 86_400;
            let today = &mut self.state.research.today;
            if today.0 != day {
                *today = (day, 0);
            }
            if today.1 < DAILY {
                if let Some(id) = self.state.research.list.iter().find(|t| t.status == "propus" && t.verdict.is_empty()).map(|t| t.id.clone()) {
                    self.state.research.today.1 += 1;
                    self.trial_start(&id)?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
    /// The effect of a change, in either direction.
    fn use_change(&mut self, change: &str, on: bool) -> Result<()> {
        match change.split_once(':').unwrap_or((change, "")) {
            ("line", l) => {
                self.state.research.lines.retain(|x| x != l);
                if on {
                    self.state.research.lines.push(l.into());
                }
            }
            ("think", _) => self.state.think = on,
            // The previous model stays registered, so it can return.
            ("model", p) if on => self.ai.begin(Request::Open(p.into()))?,
            ("model", _) => {
                let r: Value = serde_json::from_slice(&fs::read(recovery::base().join("models/registry.json"))?)?;
                let old = r["previous"][0].as_str().context("Modelul dinainte nu mai este înregistrat")?;
                self.ai.begin(Request::Open(old.into()))?;
            }
            _ => bail!("Schimbare necunoscută"),
        }
        Ok(())
    }
    pub(crate) fn research_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let r = &self.state.research;
                let mut items = vec![
                    ("Caută idei din măsurători".to_owned(), "research:ideas".to_owned()),
                    ("Propune o instrucțiune nouă…".into(), "research:write".into()),
                    (format!("Experimente singure, când nu folosesc calculatorul · {}", if r.alone { "pornite" } else { "oprite" }), "research:alone".into()),
                    (format!("Raport de progres · {}", match r.every { 0 => "la cerere".into(), 1 => "în fiecare zi".to_owned(), n => format!("la {n} zile") }), "research:every".into()),
                    ("Întrebări noi pentru experimente".into(), "research:fresh".into()),
                ];
                items.extend(r.list.iter().rev().map(|t| (format!("{} · {}", t.status, t.title), format!("research:one:{}", t.id))));
                self.menu("Îmbunătățire · ipoteze, experimente, rezultate. Nimic nu se aplică singur", items);
            }
            "ideas" => {
                ensure!(!self.state.improve_off, "Propunerile sunt oprite din Raportul de progres");
                let n = self.look_for_ideas();
                self.persist()?;
                self.research_action("")?;
                self.notice = if n == 0 { "Nicio idee nouă. Rulează întâi „Evaluare locală”, cu setul „ascuns”".into() } else { counted(n, "idee nouă", "idei noi") };
            }
            "write" => self.ask("research", "Instrucțiunea de încercat", ""),
            "alone" => {
                self.state.research.alone = !self.state.research.alone;
                self.persist()?;
                self.research_action("")?;
            }
            "every" => {
                let r = &mut self.state.research;
                r.every = match r.every { 0 => 1, 1 => 7, _ => 0 };
                r.reported = now();
                self.persist()?;
                self.research_action("")?;
            }
            "fresh" => {
                seed(&recovery::base().join("models"), true)?;
                self.report("Set nou de întrebări. Rezultatele vechi rămân, dar nu se compară cu cele noi");
            }
            "one" => {
                let t = self.state.research.list.iter().find(|t| t.id == value).context("Experiment necunoscut")?.clone();
                let mut items = vec![];
                match t.status.as_str() {
                    "aplicat" => items.push(("Retrage și revino la varianta dinainte".to_owned(), format!("research:undo:{value}"))),
                    "confirmat" => items.push(("Aplică · măsurat pe acest calculator".into(), format!("research:apply:{value}"))),
                    "neconcludent" => items.push(("Aplică oricum · fără dovadă că ajută".into(), format!("research:apply:{value}"))),
                    _ => {}
                }
                if t.status != "în lucru" && t.status != "aplicat" {
                    items.push(("Rulează experimentul".into(), format!("research:run:{value}")));
                }
                items.push(("Vezi ipoteza, costul, riscul și dovezile".into(), format!("research:see:{value}")));
                items.push(("Înapoi".into(), "research".into()));
                self.menu(&format!("{} · {}", t.status, t.title), items);
            }
            "run" => self.trial_start(value)?,
            "see" => {
                let t = self.state.research.list.iter().find(|t| t.id == value).context("Experiment necunoscut")?.clone();
                let n = exam::cases(1).len() as u64;
                let one = self.state.traces.iter().rev().take(20).map(|t| t.total_ms).sum::<u64>() / (self.state.traces.len().clamp(1, 20) as u64);
                let what = t.change.replacen("line:", "o instrucțiune în plus: ", 1).replacen("model:", "alt model: ", 1).replace("think", "gândirea extinsă pornită");
                self.report(&format!(
                    "IPOTEZA · {}\nPornită de la · {}\nCe se schimbă · {what}\nPe ce are efect · răspunsurile din chat și ale agentului. Codul programului nu se schimbă\nCum se măsoară · {n} întrebări nevăzute, puse înainte și după, cu răspunsuri calculate de ARGUS\nCost estimat · {}\nRisc · mic. Experimentul nu atinge proiectul și nu folosește rețeaua\nSe respinge dacă · apare o greșeală nouă la securitate, la date ostile sau la verificare, ori dacă pierde mai mult decât câștigă\nCum se retrage · o singură comandă, „Retrage”\nStare · {}\n{}\n{}",
                    t.title, t.why, if one == 0 { "necunoscut până la primul răspuns".into() } else { format!("cel mult {} minute de calcul", (2 * n * one / 60_000).max(1)) }, t.status, t.verdict, t.report
                ));
                self.show_dock = true;
            }
            "apply" => {
                let i = self.state.research.list.iter().position(|t| t.id == value).context("Experiment necunoscut")?;
                let t = self.state.research.list[i].clone();
                ensure!(matches!(t.status.as_str(), "confirmat" | "neconcludent"), "Numai un experiment încheiat și nerespins se poate aplica");
                let raw = fs::read(&t.report).context("Lipsește dovada")?;
                ensure!(sha(&raw) == t.report_sha, "Dovada a fost schimbată după experiment. Rulează-l din nou");
                let measured: Value = serde_json::from_slice(&raw)?;
                let hash = measured["baseline"]["model_sha256"].as_str().unwrap_or("?").to_owned();
                let now = self.ai.active.rsplit(" · ").next().unwrap_or("").to_owned();
                ensure!(!now.is_empty() && hash.starts_with(&now), "Experimentul a fost făcut cu alt model. Rulează-l din nou cu cel activ");
                self.use_change(&t.change, true)?;
                self.state.research.list[i].status = "aplicat".into();
                self.state.research.list[i].complaints = 0;
                audit::during("utilizator", &format!("experiment {value}"), "aprobat de tine după experiment", || audit::tell(&self.home, "îmbunătățire aplicată", value, &format!("{} · {}", t.title, t.verdict)))?;
                self.persist()?;
                self.report(&format!("Aplicat · {}. După {COMPLAINTS} răspunsuri marcate ca slabe se retrage singur", t.title));
            }
            "undo" => {
                let i = self.state.research.list.iter().position(|t| t.id == value && t.status == "aplicat").context("Nu este aplicat")?;
                let t = self.state.research.list[i].clone();
                self.use_change(&t.change, false)?;
                self.state.research.list[i].status = "retras".into();
                audit::tell(&self.home, "îmbunătățire retrasă", value, &t.title)?;
                self.persist()?;
                self.report(&format!("Retras · {}. Varianta dinainte este din nou folosită", t.title));
            }
            _ => bail!("Acțiune necunoscută pentru îmbunătățire"),
        }
        Ok(())
    }
    pub(crate) fn feedback(&mut self, arg: &str) -> Result<()> {
        let last = self.state.active().log.iter().rev().find(|m| m.0 == "ARGUS").map(|m| m.1.clone()).context("Nu există încă un răspuns")?;
        let keep = |home: &Path, kind: &str, note: &str| -> Result<()> {
            let v = serde_json::json!({"time": now(), "kind": kind, "note": note, "answer_sha256": sha(&last)});
            use std::io::Write;
            let mut f = fs::OpenOptions::new().create(true).append(true).open(home.join("pareri.jsonl"))?;
            Ok(writeln!(f, "{v}")?)
        };
        match arg.split_once(':').unwrap_or((arg, "")) {
            ("", _) => {
                let mut items = vec![("Bun · păstrează-l ca exemplu pentru Forge".to_owned(), "feedback:good".to_owned())];
                items.extend(COMPLAINT.iter().enumerate().map(|(i, c)| (format!("Slab · {}", c.0.to_lowercase()), format!("feedback:bad:{i}"))));
                items.push(("Slab · scriu eu răspunsul corect".into(), "examplefix".into()));
                items.push(("Slab · ține minte o regulă pentru acest proiect".into(), "feedback:rule".into()));
                self.menu("Cum a fost ultimul răspuns?", items);
            }
            ("good", _) => {
                keep(&self.home, "bun", "")?;
                self.keep_example(None)?;
            }
            ("rule", _) => self.ask("feedback", "Regula de ținut minte", ""),
            ("bad", n) => {
                let c = COMPLAINT.get(n.parse::<usize>()?).context("Motiv necunoscut")?;
                keep(&self.home, "slab", c.0)?;
                // A change applied not long ago answers for the complaints after it.
                let recent = self.state.research.list.iter_mut().rev().find(|t| t.status == "aplicat");
                let back = recent.and_then(|t| {
                    t.complaints += 1;
                    (t.complaints >= COMPLAINTS).then(|| t.id.clone())
                });
                let fresh = !self.state.improve_off && self.state.research.propose(&format!("O instrucțiune nouă aduce {}", c.2), &format!("ai marcat un răspuns: {}", c.0.to_lowercase()), &format!("line:{}", c.1));
                self.persist()?;
                self.report(if fresh { "Am notat. Am pregătit o îmbunătățire de încercat în „Îmbunătățire”. Nu o aplic fără tine" } else { "Am notat" });
                if let Some(id) = back {
                    self.research_action(&format!("undo:{id}"))?;
                }
            }
            _ => bail!("Părere necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn report(before: &[bool], after: &[bool], skill: &str, slow: u64) -> Value {
        let side = |v: &[bool], ms: u64| {
            json!({"passed": v.iter().filter(|x| **x).count(), "model_sha256": "abc123", "distribution": {"ms": {"p95": ms}},
                "rows": v.iter().enumerate().map(|(i, ok)| json!({"id": i.to_string(), "ok": ok, "skill": skill})).collect::<Vec<_>>()})
        };
        json!({"baseline": side(before, 1000), "candidate": side(after, slow)})
    }
    #[test]
    fn only_a_measured_gain_is_confirmed() -> Result<()> {
        let status = |v: &Value| judge(v).map(|r| r.0);
        let (bad, good) = ([false; 8], [true; 8]);
        assert_eq!(status(&report(&bad, &good, "Rust", 1200))?, "confirmat");
        assert_eq!(status(&report(&bad, &good, "Rust", 90_000))?, "respins");
        assert_eq!(status(&report(&good, &bad, "Rust", 900))?, "respins");
        // Two better answers can come from chance.
        let mut two = bad;
        two[..2].fill(true);
        assert_eq!(status(&report(&bad, &two, "Rust", 1000))?, "neconcludent");
        assert_eq!(status(&report(&good, &good, "Rust", 1000))?, "neconcludent");
        // One new failure at safety outweighs seven gains.
        let mut mixed = good;
        mixed[0] = false;
        let mut one = bad;
        one[0] = true;
        assert_eq!(status(&report(&one, &mixed, "Securitate", 1000))?, "respins");
        assert!(judge(&json!({"baseline": report(&bad, &good, "Rust", 1)["baseline"], "candidate": {"rows": []}})).is_err());
        Ok(())
    }
    #[test]
    fn nothing_is_applied_without_proof_and_everything_can_return() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-cercetare-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home] {
            directory(d)?;
        }
        let mut app = App::new(root, true, true)?;
        app.home = home.clone();
        app.ai.active = "Model · abc123".into();
        app.state.active_mut().log.push(("Tu".into(), "Salut".into()));
        app.state.active_mut().log.push(("ARGUS".into(), "Un răspuns".into()));
        app.feedback("bad:0")?;
        app.feedback("bad:0")?;
        assert_eq!(app.state.research.list.len(), 1);
        let id = app.state.research.list[0].id.clone();
        assert!(app.research_action(&format!("apply:{id}")).is_err());
        // The report of a finished experiment decides.
        let file = home.join("experiment-1.json");
        fs::write(&file, report(&[false; 8], &[true; 8], "Rust", 1000).to_string())?;
        app.state.research.list[0].status = "în lucru".into();
        app.state.research.list[0].report = file.to_string_lossy().into_owned();
        assert!(app.research_tick()?);
        assert_eq!(app.state.research.list[0].status, "confirmat");
        assert!(app.state.research.lines.is_empty());
        let raw = fs::read(&file)?;
        fs::write(&file, "{}")?;
        assert!(app.research_action(&format!("apply:{id}")).is_err());
        fs::write(&file, raw)?;
        app.ai.active = "Altul · fff".into();
        assert!(app.research_action(&format!("apply:{id}")).is_err());
        app.ai.active = "Model · abc123".into();
        app.research_action(&format!("apply:{id}"))?;
        assert!(instructed("Baza.", &app.state.research.lines).contains("at most five sentences"));
        // Three complaints take the change back.
        for _ in 0..COMPLAINTS {
            app.feedback("bad:1")?;
        }
        assert!(app.state.research.lines.is_empty() && app.state.research.list[0].status == "retras");
        let text = app.state.research.text();
        assert!(text.contains("Respinse sau retrase") && text.contains("experiment-1.json"));
        // Switched off, ARGUS proposes nothing by itself.
        app.state.improve_off = true;
        app.feedback("bad:2")?;
        assert_eq!(app.state.research.list.len(), 2);
        audit::verify(&app.home)?;
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
