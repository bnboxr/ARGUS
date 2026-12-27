//! Work while the owner is away. Goals run one after another, every result
//! stays a proposal, and the report states only what the program observed.
use super::*;
use serde::{Deserialize, Serialize};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Goal {
    pub text: String,
    /// așteaptă, planificare, în lucru, gata, parțial or oprit.
    pub status: String,
    pub plan: String,
    pub started: u64,
    pub ended: u64,
    pub attempts: u32,
    /// What the first plan did not reach. Read by the second one.
    pub lesson: String,
    /// The plan, the note and the facts of the first attempt.
    pub first: Option<(String, String, serde_json::Value)>,
    pub note: String,
    pub facts: serde_json::Value,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Night {
    pub goals: Vec<Goal>,
    pub running: bool,
    /// It was running when the program ended, and nobody stopped it.
    pub cut: bool,
    /// The owner closed ARGUS and chose to stop the work.
    pub held: bool,
    pub since: u64,
    pub until: u64,
    /// run, native or verify, the permission given at the start.
    pub checks: String,
    pub report: String,
}
fn duration(s: u64) -> String {
    match (s / 3600, s / 60 % 60) {
        (0, 0) => format!("{s} s"),
        (0, m) => format!("{m} min"),
        (h, m) => format!("{h} h {m} min"),
    }
}
impl Night {
    pub fn text(&self) -> String {
        let done = self.goals.iter().filter(|g| g.status == "gata").count();
        let mut s = format!(
            "# Raport ARGUS\n\nObiective încheiate: {done} din {}. Durată: {}.\n\nNimic nu a fost scris în proiect. Fiecare propunere așteaptă aprobarea ta.\n",
            self.goals.len(),
            duration(now().saturating_sub(self.since))
        );
        for (i, g) in self.goals.iter().enumerate() {
            s.push_str(&format!("\n## {}. {}\n\nStare: {}", i + 1, g.text.replace('\n', " "), g.status));
            if g.ended > g.started && g.started > 0 {
                s.push_str(&format!(" · {}", duration(g.ended - g.started)));
            }
            s.push('\n');
            if !g.note.is_empty() {
                s.push_str(&format!("\n{}\n", g.note));
            }
            for a in g.facts["agents"].as_array().into_iter().flatten() {
                let word = |k: &str| a[k].as_str().unwrap_or("").replace('\n', " ");
                s.push_str(&format!(
                    "\n- **{}** · {}\n",
                    word("file"),
                    if a["changed"] == true { "modificare propusă" } else { "fără modificări" }
                ));
                s.push_str(&format!("  - Țintă: {}\n", word("target")));
                if !word("note").is_empty() {
                    s.push_str(&format!("  - Agentul spune: {}\n", word("note")));
                }
                if let Some(c) = a["critic"].as_object() {
                    s.push_str(&format!(
                        "  - Critic: {} · {}\n",
                        c["word"].as_str().unwrap_or(if c["ok"] == true { "acceptat" } else { "observații" }),
                        c["text"].as_str().unwrap_or("").replace('\n', " ")
                    ));
                }
                if !word("error").is_empty() {
                    s.push_str(&format!("  - Problemă: {}\n", word("error")));
                }
            }
            if let Some(mode) = g.facts["mode"].as_str() {
                s.push_str(&match (mode, g.facts["joint"]["ok"].as_bool()) {
                    ("propuneri", _) => "\nVerificare: niciuna. Ai ales doar propuneri.\n".to_owned(),
                    (m, Some(true)) => format!("\nVerificare: {m}, reușită. Dovada {}.\n", g.facts["joint"]["id"].as_str().unwrap_or("")),
                    (m, _) => format!("\nVerificare: {m}, fără rezultat reușit.\n"),
                });
            }
        }
        s
    }
}
impl App {
    pub(crate) fn night_add(&mut self, text: &str) -> Result<()> {
        let text = text.trim();
        ensure!(!text.is_empty() && text.len() <= 3000, "Scrie un obiectiv de cel mult 3.000 de octeți");
        team::clean(text)?;
        let n = &mut self.state.night;
        if !n.running && !n.goals.is_empty() && n.goals.iter().all(|g| g.ended > 0) {
            n.goals.clear();
        }
        ensure!(n.goals.len() < 12, "Cel mult 12 obiective într-o noapte");
        n.goals.push(Goal {
            text: text.into(),
            status: "așteaptă".into(),
            ..Default::default()
        });
        self.persist()
    }
    pub(crate) fn night_start(&mut self, checks: &str, hours: u64) -> Result<()> {
        ensure!(matches!(checks, "run" | "native" | "verify"), "Alege tipul de verificare");
        ensure!(hours <= 24, "Cel mult 24 de ore");
        ensure!(!self.state.night.running, "Lucrul este deja pornit");
        ensure!(self.state.night.goals.iter().any(|g| g.ended == 0), "Adaugă întâi un obiectiv");
        ensure!(!self.docs.iter().any(|d| d.dirty()), "Salvează documentele înainte de pornire");
        ensure!(!self.ai.active.is_empty(), "Încarcă un model GGUF din Modele");
        ensure!(!self.team.working(), "Așteaptă finalul planului curent");
        ensure!(self.pending.is_none(), "Aplică sau respinge întâi diferența deschisă");
        let n = &mut self.state.night;
        n.running = true;
        n.cut = false;
        n.held = false;
        n.since = now();
        n.until = if hours == 0 { 0 } else { now() + hours * 3600 };
        n.checks = checks.into();
        n.report.clear();
        for g in n.goals.iter_mut().filter(|g| g.ended == 0) {
            g.status = "așteaptă".into();
            g.attempts = 0;
        }
        self.report("Lucrez la obiective. Găsești raportul în „Peste noapte”. Nimic nu se scrie fără aprobarea ta.");
        log(&self.home, "night-start", checks)?;
        self.persist()
    }
    pub(crate) fn night_stop(&mut self, why: &str) -> Result<()> {
        if !self.state.night.running {
            return Ok(());
        }
        self.planner = None;
        if self.team.working() {
            self.team.suspend(&self.home)?;
        }
        let facts = self.plan_facts();
        let id = facts["plan"].as_str().unwrap_or("").to_owned();
        let n = &mut self.state.night;
        for g in n.goals.iter_mut().filter(|g| g.ended == 0) {
            if g.status != "așteaptă" {
                if g.plan == id {
                    g.facts = facts.clone();
                }
                g.ended = now();
            }
            g.status = if g.status == "așteaptă" { "neînceput" } else { "oprit" }.into();
            g.note = why.into();
        }
        n.running = false;
        let text = n.text();
        let dir = self.home.join("reports");
        directory(&dir)?;
        let file = dir.join(format!("noapte-{}.md", unique()));
        atomic(&file, text.as_bytes())?;
        self.state.night.report = file.to_string_lossy().into_owned();
        log(&self.home, "night-end", why)?;
        self.report(&text);
        self.notice = "Raportul este gata în „Peste noapte”".into();
        self.show_dock = true;
        self.persist()
    }
    /// The program ended in the middle of the night: a crash, an update or an
    /// empty battery. The rest starts again by itself.
    fn night_again(&mut self) -> Result<bool> {
        if !self.state.night.goals.iter().any(|g| g.ended == 0) || !self.state.locked.is_empty() {
            self.state.night.cut = false;
            return Ok(true);
        }
        if self.ai.active.is_empty() || self.ai.busy || self.pending.is_some() || self.team.working() || self.docs.iter().any(Doc::dirty) {
            return Ok(false);
        }
        let (checks, until) = (self.state.night.checks.clone(), self.state.night.until);
        let left = if until == 0 { 0 } else { until.saturating_sub(now()).div_ceil(3600).clamp(1, 24) };
        self.state.night.cut = false;
        self.night_start(&checks, left)?;
        self.report("Lucrul de noapte fusese întrerupt odată cu programul. L-am reluat singur");
        Ok(true)
    }
    /// One transition at a time. Returns true when something changed.
    pub(crate) fn night_tick(&mut self) -> Result<bool> {
        if let Some(p) = self.planner.as_ref().filter(|_| !self.state.night.running) {
            // A plan requested from the team panel, outside of the night work.
            let Some(result) = p.poll() else {
                return Ok(false);
            };
            let goal = p.goal.clone();
            self.planner = None;
            self.plan_adopt(&goal, result?)?;
            self.team.visible = true;
            self.notice = "Plan propus. Verifică țintele, apoi pornește echipa.".into();
            return Ok(true);
        }
        if self.state.night.cut && !self.state.night.running && !self.render {
            return self.night_again();
        }
        if !self.state.night.running {
            return Ok(false);
        }
        let n = &self.state.night;
        if n.until > 0 && now() >= n.until {
            self.night_stop("Timpul ales s-a încheiat")?;
            return Ok(true);
        }
        if self.ai.busy {
            return Ok(false);
        }
        if self.ai.active.is_empty() {
            if self.ai.status != "Motor blocat" {
                self.ai.begin(Request::ResumeLocal)?;
                return Ok(true);
            }
            self.night_stop("Motorul local s-a blocat")?;
            return Ok(true);
        }
        let Some(i) = n.goals.iter().position(|g| g.ended == 0) else {
            self.night_stop("")?;
            return Ok(true);
        };
        let goal = n.goals[i].clone();
        match goal.status.as_str() {
            "planificare" => {
                let Some(p) = &self.planner else {
                    self.state.night.goals[i].status = "așteaptă".into();
                    return Ok(true);
                };
                let Some(result) = p.poll() else {
                    if p.start.elapsed() > Duration::from_secs(3600) {
                        self.night_close(i, "oprit", "Planificarea a depășit o oră")?;
                        return Ok(true);
                    }
                    return Ok(false);
                };
                self.planner = None;
                let checks = self.state.night.checks.clone();
                let result = result.and_then(|steps| {
                    let id = self.plan_adopt(&goal.text, steps)?;
                    self.team_action(&checks)?;
                    Ok(id)
                });
                match result {
                    Ok(id) => {
                        let g = &mut self.state.night.goals[i];
                        g.plan = id;
                        g.status = "în lucru".into();
                        g.attempts = 0;
                    }
                    Err(e) if goal.attempts < 1 => {
                        let g = &mut self.state.night.goals[i];
                        g.attempts += 1;
                        g.note = format!("Prima planificare a eșuat. {e:#}");
                        g.status = "așteaptă".into();
                    }
                    Err(e) => {
                        self.night_close(i, "oprit", &format!("Nu am putut face un plan. {e:#}"))?;
                        // The first attempt may still hold something useful.
                        if let Some((plan, note, facts)) = goal.first {
                            let g = &mut self.state.night.goals[i];
                            (g.plan, g.note, g.facts, g.status) = (plan, note, facts, "parțial".into());
                        }
                    }
                }
            }
            "în lucru" => {
                if self.team.working() {
                    return Ok(false);
                }
                let facts = self.plan_facts();
                if facts["complete"] == true {
                    let none = facts["changed"] == 0;
                    let missing = facts["missing"].as_array().into_iter().flatten().filter_map(|m| m.as_str()).collect::<Vec<_>>().join(", ");
                    let doubt = facts["agents"].as_array().into_iter().flatten().any(|a| a["critic"]["ok"] == false);
                    if !missing.is_empty() || doubt {
                        let note = if doubt { "Criticul nu a acceptat toate propunerile. Citește observațiile înainte să aprobi." } else { "" };
                        let lack = if missing.is_empty() { String::new() } else { format!("Obiectivul nu este îndeplinit. Lipsește: {missing}. ") };
                        self.night_short(i, format!("{lack}{note}").trim())?;
                        self.persist()?;
                        return Ok(true);
                    }
                    self.night_close(i, "gata", if none { "Echipa nu a propus modificări." } else { "" })?;
                } else if goal.attempts < 2 && self.plan_retry()? {
                    self.state.night.goals[i].attempts += 1;
                    let checks = self.state.night.checks.clone();
                    if let Err(e) = self.team_action(&checks) {
                        self.night_close(i, "parțial", &format!("{e:#}"))?;
                    }
                } else {
                    self.night_short(i, "Unii agenți s-au oprit. Vezi problemele de mai jos.")?;
                }
            }
            _ => {
                let planner = self.plan_goal(&goal.text, &goal.lesson);
                match planner {
                    Ok(p) => {
                        self.planner = Some(p);
                        let g = &mut self.state.night.goals[i];
                        g.status = "planificare".into();
                        if g.started == 0 {
                            g.started = now();
                        }
                    }
                    Err(e) => self.night_close(i, "oprit", &format!("{e:#}"))?,
                }
            }
        }
        self.persist()?;
        Ok(true)
    }
    /// A result below the goal is planned once more, with what went wrong.
    /// The better of the two attempts stays.
    fn night_short(&mut self, i: usize, note: &str) -> Result<()> {
        let facts = self.plan_facts();
        let goal = self.state.night.goals[i].clone();
        // How far a plan is from its goal. Smaller is better.
        let distance = |f: &serde_json::Value| {
            let agents = f["agents"].as_array().cloned().unwrap_or_default();
            let open = agents.iter().filter(|a| !a["error"].as_str().unwrap_or("").is_empty() && a["done"] != true).count();
            let doubts = agents.iter().filter(|a| a["critic"]["ok"] == false).count();
            (f["missing"].as_array().map_or(0, Vec::len) + open) * 10 + doubts + usize::from(f["changed"] == 0) * 100
        };
        let Some((plan, before, old)) = goal.first else {
            let mut lesson = vec![note.to_owned()];
            for a in facts["agents"].as_array().into_iter().flatten() {
                let word = |v: &serde_json::Value| v.as_str().unwrap_or("").chars().take(300).collect::<String>();
                if a["critic"]["ok"] == false {
                    lesson.push(format!("{}: {}", word(&a["file"]), word(&a["critic"]["text"])));
                }
                if !word(&a["error"]).is_empty() {
                    lesson.push(format!("{}: {}", word(&a["file"]), word(&a["error"])));
                }
            }
            let g = &mut self.state.night.goals[i];
            g.first = Some((goal.plan, note.into(), facts));
            g.lesson = lesson.join("\n").chars().take(1600).collect();
            g.status = "așteaptă".into();
            g.attempts = 0;
            g.note = "Primul plan nu a ajuns la obiectiv. Fac altul, ținând cont de ce a lipsit.".into();
            return log(&self.home, "night-replan", &goal.text.chars().take(200).collect::<String>());
        };
        if distance(&old) <= distance(&facts) {
            self.night_close(i, "parțial", &format!("{before} Am încercat și un al doilea plan, care nu a ieșit mai bine."))?;
            let g = &mut self.state.night.goals[i];
            (g.plan, g.facts) = (plan, old);
            return Ok(());
        }
        self.night_close(i, "parțial", &format!("{note} Acesta este al doilea plan, mai bun decât primul."))
    }
    fn night_close(&mut self, i: usize, status: &str, note: &str) -> Result<()> {
        let facts = self.plan_facts();
        let g = &mut self.state.night.goals[i];
        if !g.plan.is_empty() && facts["plan"] == g.plan.as_str() {
            g.facts = facts;
        }
        g.status = status.into();
        g.note = note.into();
        g.ended = now();
        log(&self.home, "night-goal", status)
    }
    pub(crate) fn night_plan(&mut self, check: &str, time: &str) -> Result<()> {
        let goals = self.state.night.goals.iter().filter(|g| g.ended == 0).map(|g| g.text.clone()).collect::<Vec<_>>();
        let text = install::schedule(&self.root, time.trim(), &goals, check)?;
        self.report(&text);
        Ok(())
    }
    pub(crate) fn night_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let n = &self.state.night;
                let mut items = vec![];
                if n.running {
                    items.push(("Oprește și scrie raportul".into(), "night:stop".into()));
                } else {
                    items.push(("+    Adaugă un obiectiv".into(), "night:add".into()));
                    if n.goals.iter().any(|g| g.ended == 0) {
                        items.push(("Pornește lucrul".into(), "night:start".into()));
                    }
                }
                if !n.running && n.goals.iter().any(|g| g.ended == 0) {
                    items.push(("Programează obiectivele zilnic, chiar cu fereastra închisă".into(), "night:timer".into()));
                }
                if install::scheduled(&self.root) {
                    items.push(("Oprește programarea zilnică".into(), "night:untimer".into()));
                }
                if !n.report.is_empty() {
                    items.push(("Deschide ultimul raport".into(), "night:report".into()));
                }
                for (i, g) in n.goals.iter().enumerate() {
                    items.push((format!("{} · {}", g.status, g.text), format!("night:goal:{i}")));
                }
                self.menu(
                    if n.running { "Peste noapte · în lucru" } else { "Peste noapte · dai obiective, găsești propuneri" },
                    items,
                );
            }
            "add" => self.ask("night", "Obiectiv · ce trebuie să fie gata", ""),
            "start" => self.menu(
                "Ce are voie ARGUS să ruleze?",
                vec![
                    ("Doar propuneri · nu execută nimic".into(), "night:hours:run".into()),
                    ("Analiză nativă a surselor".into(), "night:hours:native".into()),
                    ("Proiect de încredere · Cargo check și teste, în copie izolată".into(), "night:hours:verify".into()),
                ],
            ),
            "timer" => self.menu(
                "Programare zilnică · ce are voie ARGUS să ruleze?",
                vec![
                    ("Doar propuneri · nu execută nimic".into(), "night:at:".into()),
                    ("Analiză nativă a surselor".into(), "night:at:--verifica-nativ".into()),
                    ("Proiect de încredere · Cargo check și teste, în copie izolată".into(), "night:at:--verifica-cargo".into()),
                ],
            ),
            "at" => self.ask(&format!("nightplan:{value}"), "La ce oră? De exemplu 02:30", "02:30"),
            "untimer" => {
                let text = install::unschedule(&self.root)?;
                self.report(&text);
            }
            "hours" => self.menu(
                "Cât timp?",
                [("8 ore", 8), ("4 ore", 4), ("1 oră", 1), ("Până termină", 0)]
                    .into_iter()
                    .map(|(s, h)| (s.to_owned(), format!("night:go:{value}:{h}")))
                    .collect(),
            ),
            "go" => {
                let (mode, hours) = value.split_once(':').context("Pornire incompletă")?;
                self.night_start(mode, hours.parse()?)?;
            }
            "stop" => self.night_stop("Oprit de tine")?,
            "report" => {
                let text = fs::read_to_string(&self.state.night.report).context("Raport indisponibil")?;
                self.report(&text);
                self.show_dock = true;
            }
            "goal" => {
                let i = value.parse::<usize>()?;
                let g = self.state.night.goals.get(i).context("Obiectiv absent")?.clone();
                let mut items = vec![];
                if g.facts["changed"].as_u64() > Some(0) && !self.state.night.running {
                    items.push(("Vezi propunerea".into(), format!("night:open:{i}")));
                }
                if g.status == "așteaptă" || g.ended > 0 && !self.state.night.running {
                    items.push(("Scoate din listă".into(), format!("night:drop:{i}")));
                }
                items.push(("Înapoi".into(), "night".into()));
                self.menu(&format!("{} · {}", g.status, g.text), items);
            }
            "drop" => {
                let i = value.parse::<usize>()?;
                ensure!(i < self.state.night.goals.len(), "Obiectiv absent");
                ensure!(!self.state.night.running || self.state.night.goals[i].status == "așteaptă", "Obiectivul este în lucru");
                self.state.night.goals.remove(i);
                self.persist()?;
                return self.night_action("");
            }
            "open" => {
                let g = self.state.night.goals.get(value.parse::<usize>()?).context("Obiectiv absent")?.clone();
                self.plan_restore(&g.plan)?;
                self.team.visible = true;
                if g.status == "gata" {
                    self.team_action("preview")?;
                }
            }
            _ => bail!("Acțiune necunoscută"),
        }
        self.dirty();
        Ok(())
    }
}
