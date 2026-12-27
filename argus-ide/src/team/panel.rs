use super::*;
use window::{label, line};
const LIGHT: u32 = 0xf6f6f6;
const SUB: u32 = 0xb3b3b3;
const DIM: u32 = 0x929292;
fn rule(x: f64, y: f64, w: f64) {
    line(x, y, x + w, y, LIGHT, 0.12, 1.)
}
impl Team {
    pub(crate) fn wheel(&mut self, back: bool) {
        if self.roster {
            self.scroll = if back {
                self.scroll.saturating_sub(1)
            } else {
                self.scroll.saturating_add(1)
            };
        } else if !self.diagram {
            self.turn_room(back)
        }
    }
    pub(super) fn status(&self, i: usize) -> String {
        let p = &self.board.people[i];
        if p.revoked {
            return "Revocat".into();
        }
        if let Some(r) = self.active.iter().find(|r| r.idx == i) {
            if r.stop.load(Ordering::Acquire) {
                return "Se oprește".into();
            }
            let n = r.pieces.load(Ordering::Relaxed);
            return if n == 0 {
                format!("Citește · {} s", r.start.elapsed().as_secs())
            } else {
                format!("{n} tokeni · {} s", r.start.elapsed().as_secs())
            };
        }
        if self.checker.as_ref().is_some_and(|v| v.owner == Some(i)) {
            return if self.board.native {
                "Reguli locale"
            } else {
                "Teste Cargo"
            }
            .into();
        }
        if p.paused {
            return "În pauză".into();
        }
        if !self.board.applied.is_empty() {
            return "Integrat".into();
        }
        if p.receipt.is_some() {
            return "Testat".into();
        }
        if p.done {
            return "Propus".into();
        }
        if let Some(d) = p.depends {
            if !self.board.people[d].done {
                return format!("Așteaptă A{}", d + 1);
            }
        }
        if p.retry.is_some_and(|t| t > Instant::now()) {
            return "Reîncercare".into();
        }
        if self.running {
            return if self.board.ready().contains(&i) {
                "În coadă".into()
            } else {
                "Sincronizare".into()
            };
        }
        if p.step > 0 {
            "Suspendat".into()
        } else {
            "Pregătit".into()
        }
    }
    pub(super) fn editable(&self) -> Result<()> {
        ensure!(
            self.board.applied.is_empty(),
            "Acest plan a fost aplicat. Alege Plan nou."
        );
        Ok(())
    }
    pub(crate) fn working(&self) -> bool {
        self.running || !self.active.is_empty() || self.checker.is_some()
    }
    pub(crate) fn progress(&self, from: usize) -> (String, Vec<String>) {
        (
            self.board.state.clone(),
            self.board
                .events
                .iter()
                .skip(from)
                .map(|(_, who, text)| format!("{who} · {text}"))
                .collect(),
        )
    }
    pub(crate) fn summary(&self, seconds: u64) -> serde_json::Value {
        let b = &self.board;
        let agents = b
            .members()
            .map(|(i, p)| {
                serde_json::json!({"agent":i+1,"file":p.file,"done":p.done,"steps":p.step,"paused":p.paused,
                    "note":p.note,"error":p.error,"changed":!p.blob.is_empty(),"checked":p.receipt.as_ref().map(|r|r.ok),
                    "critic":p.review.as_ref().map(|r|serde_json::json!({"ok":r.ok,"word":r.word(),"text":r.text})),"corrections":p.rejections})
            })
            .collect::<Vec<_>>();
        serde_json::json!({"plan":b.id,"goal":b.goal,"seconds":seconds,"state":b.state,"agents":agents,
            "complete":b.members().next().is_some() && b.members().all(|(_,p)|p.done)
                && (!b.testing || b.joint.as_ref().is_some_and(|r|r.ok)),
            "changed":b.members().filter(|(_,p)|!p.blob.is_empty()).count(),
            "verified":b.joint.as_ref().map(|r|r.ok)})
    }
    pub(super) fn change(&mut self, who: Option<usize>) -> Result<()> {
        self.editable()?;
        let ids = self.board.affected(who);
        self.cancel(&ids);
        self.board.invalidate(&ids);
        for id in ids {
            let p = &mut self.board.people[id];
            p.offset = 0;
            p.repairs = 0;
        }
        self.board.repairs = 0;
        Ok(())
    }
}
impl App {
    pub(crate) fn judge_name(&self) -> String {
        match Path::new(&self.state.critic_model).file_stem() {
            Some(n) => n.to_string_lossy().into_owned(),
            None => "același cu al echipei".into(),
        }
    }
    /// Restarts the stored plan with the permission it already had.
    pub(crate) fn team_continue(&mut self) -> Result<()> {
        let b = &self.team.board;
        let mode = match (b.testing, b.native) {
            (true, true) => "native",
            (true, false) => "verify",
            _ => "run",
        };
        self.team_action(mode)
    }
    pub(crate) fn team_submit(&mut self, kind: &str, input: &str) -> Result<()> {
        let i = self.team.selected;
        ensure!(input.len() <= 3000, "Limită de 3.000 de octeți");
        clean(input)?;
        self.team.editable()?;
        match kind {
            "seats" => return self.assign_seats(input.trim().parse()?),
            "add" => {
                ensure!(
                    !self.team.running,
                    "Oprește temporar echipa ca să adaugi fișiere"
                );
                let path = safe(&self.root, input)?;
                let preview = disk(&path)?
                    .as_deref()
                    .map(studio::sample)
                    .unwrap_or_default();
                self.team.board.add(input)?;
                self.team.selected = self.team.board.people.len() - 1;
                self.team.board.people[self.team.selected].assigned_preview = preview;
                self.team.scroll = self.team.selected.saturating_sub(2);
            }
            "goal" => {
                self.team.change(None)?;
                self.team.board.context = None;
                self.team.board.goal = input.into();
                self.team.board.record("Obiectiv", input);
            }
            "target" => {
                self.team.change(Some(i))?;
                self.team.board.people[i].target = input.into();
                self.team.board.record(&format!("Țintă A{}", i + 1), input);
            }
            "all" | "one" => {
                let who = (kind == "one").then_some(i);
                self.team.change(who)?;
                self.team.board.tell(who, input);
            }
            "skill" => return self.skill_new(input),
            _ => bail!("Comandă necunoscută"),
        }
        self.team.board.save(&self.home)?;
        if kind == "add" {
            self.team_action("target")?
        }
        Ok(())
    }
    pub(crate) fn team_action(&mut self, cmd: &str) -> Result<()> {
        self.notice.clear();
        let (key, arg) = cmd.split_once(':').unwrap_or((cmd, ""));
        let i = self.team.selected;
        let selected = self.team.board.people.get(i).cloned().unwrap_or_default();
        match key {
            "assign" => return self.team_submit("add", arg),
            "skills" => {
                self.team.visible = true;
                return self.skill_action("");
            }
            "skill" => return self.skill_action(arg),
            "show" => {
                self.team.visible = true;
                self.focus = "editor".into();
                self.drag = false;
                if self.team.board.people.is_empty() {
                    for d in self
                        .docs
                        .iter()
                        .filter(|d| {
                            d.original.is_some()
                                && d.name != contracts::FILE
                                && agent::allowed(&d.name)
                        })
                        .take(8)
                    {
                        self.team.board.add(&d.name)?;
                    }
                }
                // Refresh inactive seats once on entry, including restored plans.
                for person in &mut self.team.board.people {
                    if person.revoked || !agent::allowed(&person.file) {
                        continue;
                    }
                    person.assigned_preview = safe(&self.root, &person.file)
                        .and_then(|path| read(&path))
                        .and_then(|value| {
                            clean(&value)?;
                            Ok(studio::sample(&value))
                        })
                        .unwrap_or_default();
                }
            }
            "hide" => {
                self.team.visible = false;
                self.team.release();
            }
            "seats" => {
                self.team.visible = true;
                self.focus = "editor".into();
                self.ask(
                "crew:seats",
                "Numărul total de agenți · se adaugă fișiere eligibile, începând cu cele deschise",
                "",
            )
            }
            "sources" => {
                let mut options = vec![
                    (
                        "Atașează sursele după obiectiv".into(),
                        "contextteam".into(),
                    ),
                    ("Retrage sursele comune".into(), "clearteam".into()),
                    ("Alege numărul de agenți".into(), "team:seats".into()),
                    ("Skillurile agentului selectat".into(), "team:skills".into()),
                ];
                if self.team.board.context.is_some() {
                    options[0].0 = "Actualizează sursele comune".into();
                }
                self.menu("Echipă · fișiere și context", options);
            }
            "prev" | "next" => self.team.turn_room(key == "prev"),
            "zoom" => self.team.closeup = !self.team.closeup,
            "office" | "map" | "list" => {
                self.team.diagram = key == "map";
                self.team.roster = key == "list";
                self.team.scroll = self.team.selected.saturating_sub(2);
            }
            "model" => {
                self.team.visible = false;
                self.action("side:model")?
            }
            "select" => {
                let n = arg.parse::<usize>()?;
                ensure!(n < self.team.board.people.len(), "Agent invalid");
                self.team.selected = n;
            }
            "goal" => self.ask(
                "crew:goal",
                "Ce trebuie să construiască împreună?",
                &self.team.board.goal.clone(),
            ),
            "register" => self.ask(
                "crewlist",
                "Alege o cerință deschisă · caută ID sau cuvinte",
                "",
            ),
            "item" => {
                let r = register::all()
                    .get(arg.parse::<usize>()?)
                    .context("Cerință invalidă")?;
                let text = format!(
                    "{} · {} · {}",
                    r.id,
                    r.title,
                    r.info.lines().skip(1).collect::<Vec<_>>().join(" · ")
                );
                self.ask(
                    "crew:goal",
                    "Confirmă sau restrânge obiectivul",
                    &short(&text, 1200),
                )
            }
            "add" => self.ask(
                "crew:add",
                "Fișier existent sau nou · cale relativă în proiect",
                "",
            ),
            "target" => self.ask(
                "crew:target",
                &format!("Ținta lui A{} în {}", i + 1, selected.file),
                &selected.target,
            ),
            "one" => self.ask(
                "crew:one",
                &format!("Mesaj pentru A{} · se aplică la următorul pas", i + 1),
                "",
            ),
            "all" => self.ask(
                "crew:all",
                "Mesaj pentru toată echipa · se aplică la următorul pas",
                "",
            ),
            "file" => {
                let i = arg.parse::<usize>()?;
                ensure!(i < self.team.board.people.len(), "Traseu expirat");
                self.team.selected = i;
                return self.team_action("open");
            }
            "open" => {
                let path = safe(&self.root, &selected.file)?;
                if path.try_exists()? {
                    self.open(&selected.file)?;
                    if self.doc().name == selected.file
                        && !self.doc().dirty()
                        && selected.offset > 0
                        && selected.blob.is_empty()
                    {
                        let at =
                            boundary(&self.doc().text, selected.offset.min(self.doc().text.len()));
                        self.doc_mut().go(at, false);
                        self.reveal();
                    }
                } else if !selected.blob.is_empty() {
                    return self.team_action("draft");
                } else {
                    bail!("Fișierul va fi creat după aprobarea propunerii");
                }
                self.team.visible = false
            }
            "link" => {
                let mut options = vec![("Independent".into(), "team:after".into())];
                for (j, p) in self.team.board.members().filter(|(j, _)| *j < i) {
                    options.push((
                        format!("După A{} · {}", j + 1, p.file),
                        format!("team:after:{j}"),
                    ));
                }
                self.menu("Dependență · doar agenții anteriori", options);
            }
            "after" => {
                let dep = if arg.is_empty() {
                    None
                } else {
                    Some(arg.parse::<usize>()?)
                };
                ensure!(
                    dep.is_none_or(|j| j < i && !self.team.board.people[j].revoked),
                    "Dependență invalidă"
                );
                self.team.change(Some(i))?;
                self.team.board.people[i].depends = dep;
                self.team.board.record(
                    "Plan",
                    &format!(
                        "A{} · {}",
                        i + 1,
                        dep.map_or("independent".into(), |j| format!("după A{}", j + 1))
                    ),
                );
            }
            "pause" => self.team.suspend(&self.home)?,
            "toggle" => {
                self.team.editable()?;
                if !selected.paused {
                    self.team.cancel(&[i]);
                }
                let p = &mut self.team.board.people[i];
                p.paused = !selected.paused;
                if !p.paused {
                    p.error.clear();
                    p.retry = None;
                    p.fails = 0;
                    p.repairs = 0
                }
                self.team.board.record(
                    &format!("A{}", i + 1),
                    if selected.paused {
                        "Reluat"
                    } else {
                        "Suspendat"
                    },
                );
            }
            "remove" => self.menu(
                "Revocare · păstrează celelalte propuneri",
                vec![
                    ("Înapoi".into(), "team:show".into()),
                    (
                        format!("Revocă A{} · {}", i + 1, selected.file),
                        "team:revoke".into(),
                    ),
                ],
            ),
            "revoke" => {
                self.team.change(Some(i))?;
                self.team.board.people[i].revoked = true;
                for p in &mut self.team.board.people {
                    if p.depends == Some(i) {
                        p.depends = None;
                        p.paused = true;
                        p.error = "Dependență revocată. Verifică ținta.".into()
                    }
                }
                self.team
                    .board
                    .record("Plan", &format!("A{} revocat", i + 1));
            }
            "fresh" => self.menu(
                "Închide planul curent?",
                vec![
                    ("Păstrează planul".into(), "team:show".into()),
                    (
                        "Arhivează starea și creează alt plan".into(),
                        "team:reset".into(),
                    ),
                ],
            ),
            "reset" => {
                self.team.suspend(&self.home)?;
                ensure!(
                    self.team.active.is_empty() && self.team.checker.is_none(),
                    "Așteaptă oprirea agenților"
                );
                let dir = self.team.board.dir(&self.home);
                directory(&dir)?;
                atomic(
                    &dir.join("plan.json"),
                    &serde_json::to_vec_pretty(&self.team.board)?,
                )?;
                self.team.board = Board {
                    critic: self.team.board.critic,
                    ..Board::new()
                };
                self.team.transfers.clear();
                self.team.closeup = false;
                self.team.selected = 0;
                self.team.scroll = 0;
            }
            "start" => {
                self.team.editable()?;
                ensure!(
                    self.team.board.members().next().is_some(),
                    "Adaugă cel puțin un agent"
                );
                if self.team.board.goal.is_empty() {
                    return self.team_action("goal");
                }
                self.menu("Alege permisiunile pentru această rulare",vec![
                    ("Doar propuneri · fără execuție de cod".into(),"team:run".into()),
                    ("Analiză nativă · sintaxă și reguli din argus.tests.json".into(),"team:native".into()),
                    ("Proiect de încredere · autorizare Cargo check + test izolat și corecții".into(),"team:verify".into()),
                    (format!("Agent critic · {} · schimbă",if self.team.board.critic {"pornit"} else {"oprit"}),"team:critic".into()),
                    (format!("Modelul criticului · {} · schimbă",self.judge_name()),"team:judges".into())
                ]);
            }
            "critic" => {
                self.team.editable()?;
                self.team.board.critic = !self.team.board.critic;
                let on = self.team.board.critic;
                self.team.board.record(
                    "Plan",
                    if on { "Critic pornit" } else { "Critic oprit" },
                );
                self.notice = if on {
                    "Criticul verifică fiecare propunere înainte să o vezi".into()
                } else {
                    "Critic oprit pentru acest plan".into()
                };
            }
            "judges" => {
                let mut items = vec![("Același model ca echipa".into(), "team:judge:".into())];
                for p in assistant::local_models(&recovery::base().join("models")) {
                    let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let size = p.metadata().map_or(0, |m| m.len()) as f64 / 1e9;
                    items.push((format!("{name}   ·   {size:.1} GB"), format!("team:judge:{}", p.display())));
                }
                if items.len() == 1 {
                    self.report("Descarcă sau deschide încă un model GGUF din Modele, ca să-l poți folosi drept critic.");
                }
                self.menu("Cine verifică propunerile · un alt model vede alte greșeli și cere memorie în plus", items);
            }
            "judge" => {
                self.team.editable()?;
                ensure!(arg.is_empty() || Path::new(arg).is_file(), "Modelul nu mai există");
                self.state.critic_model = arg.into();
                self.notice = format!("Criticul folosește {}", self.judge_name());
                self.persist()?;
            }
            "run" | "verify" | "native" => {
                self.team.editable()?;
                self.team.judge = Some(PathBuf::from(&self.state.critic_model)).filter(|p| p.is_file());
                ensure!(
                    self.team.active.is_empty() && self.team.checker.is_none(),
                    "Așteaptă închiderea operației precedente"
                );
                ensure!(
                    !self.team.board.goal.is_empty() && self.team.board.members().next().is_some(),
                    "Plan incomplet"
                );
                ensure!(
                    self.team.seed.is_some() || self.team.board.members().all(|(_, p)| p.done),
                    "Încarcă un model GGUF din Modele, apoi apasă Start."
                );
                ensure!(
                    !self.docs.iter().any(|d| d.dirty()),
                    "Salvează documentele înainte de pornire"
                );
                for (j, _) in self.team.board.members() {
                    self.team.board.skills_loaded(&self.root, j)?;
                }
                let mut memory = self.state.memory.clone();
                for d in &self.state.decisions {
                    if let Some((_, v)) = d.versions.last() {
                        let _ = memory.add("regulă", &format!("{} = {v}", d.name));
                    }
                }
                self.team.board.memory = memory;
                let b = &mut self.team.board;
                ensure!(
                    key != "run" || !b.testing,
                    "Acest plan necesită verificări."
                );
                ensure!(
                    !b.testing || b.native || key == "verify",
                    "Planul necesită Cargo. Alege verificarea izolată."
                );
                b.testing = key != "run";
                b.native = key == "native";
                if b.testing {
                    b.joint = None;
                    for p in &mut b.people {
                        p.receipt = None;
                    }
                }
                b.repairs = 0;
                b.announce(if b.testing {
                    "Autorizat · fiecare ramură și apoi lotul"
                } else {
                    "Doar propuneri · fără execuție"
                });
                b.save(&self.home)?;
                self.team.running = true;
            }
            "preview" => {
                self.team.editable()?;
                ensure!(
                    !self.team.running
                        && self.team.checker.is_none()
                        && self.team.active.is_empty(),
                    "Pune echipa în pauză înainte de comparare"
                );
                ensure!(
                    self.team.board.members().all(|(_, p)| p.done),
                    "Există încă sarcini deschise"
                );
                let changes = self.team.board.changes(&self.home, &self.root, None)?;
                ensure!(!changes.is_empty(), "Nicio modificare propusă");
                let p = Pending {
                    title: self.team.title(),
                    changes,
                    top: 0,
                };
                self.team.guard(&self.home, &self.root, &p)?;
                self.pending = Some(p);
            }
            "diagnostic" => {
                let mut text = self.team.board.report(&self.home, i)?;
                text.push('\n');
                text.push_str(&self.team.board.skills_report(&self.root, i));
                self.report(&text);
                self.show_dock = true;
                self.team.visible = false;
            }
            "log" => {
                let mut s = format!(
                    "Echipă · {}\n{}\n",
                    self.team.board.id, self.team.board.goal
                );
                for (time, from, message) in &self.team.board.events {
                    s.push_str(&format!("{time}   {from}   {message}\n"))
                }
                for (j, p) in self.team.board.members() {
                    s.push_str(&format!(
                        "\nA{} · {} · {}\n{}\n{}\n{}\n",
                        j + 1,
                        p.file,
                        p.target,
                        p.note,
                        p.error,
                        p.feedback
                    ));
                }
                self.report(&s);
                self.show_dock = true;
                self.team.visible = false;
            }
            "draft" => {
                let (base, text) = self.team.board.source(&self.home, &self.root, i)?;
                let mut s = format!(
                    "A{} · {} · {}\n{}\n",
                    i + 1,
                    selected.file,
                    selected.target,
                    selected.note
                );
                let top = selected.offset.min(text.len());
                let start = boundary(&text, top);
                s.push_str(&text[start..boundary(&text, (start + PAGE).min(text.len()))]);
                s.push_str(&format!(
                    "\n{} / {} octeți · sursă {} · propunere {}",
                    start,
                    text.len(),
                    stamp(&base),
                    sha(&text)
                ));
                self.report(&s);
                self.show_dock = true;
                self.team.visible = false;
            }
            _ => bail!("Comandă Echipă necunoscută"),
        }
        if !self.render
            && !matches!(
                key,
                "show"
                    | "hide"
                    | "select"
                    | "zoom"
                    | "prev"
                    | "next"
                    | "office"
                    | "map"
                    | "list"
                    | "log"
                    | "draft"
                    | "model"
                    | "open"
            )
        {
            self.team.board.save(&self.home)?
        }
        Ok(())
    }

    pub(crate) fn team_panel(&mut self, w: f64, h: f64, t: f64) {
        let s = w.min(1860.);
        let x = (w - s) * 0.5 + 16.;
        let end = w - x;
        let s = s - 32.;
        let right = (s * if self.team.diagram || self.team.roster {
            0.335
        } else {
            0.285
        })
        .clamp(328., 520.);
        let mid = end - right - 12.;
        let left = mid - x;
        let y = 148.;
        let bottom = h - 56.;

        R(x, 12., s, 54.).panel(11., 6);
        R(x + 17., 25., 36., 28.).rgba(&self.icon, 102, 80);
        label(x + 64., 46., "ARGUS", 18., 2, LIGHT, 82.);
        line(x + 152., 26., x + 152., 52., LIGHT, 0.2, 1.);
        label(x + 173., 46., "Echipă", 18., 2, LIGHT, 122.);
        let count = self.team.board.members().count();
        let done = self.team.board.members().filter(|(_, p)| p.done).count();
        let running = self.team.running;
        let busy = self.team.active.len();
        if s > 910. {
            label(
                x + 272.,
                45.,
                &format!("{done} / {count} propuneri încheiate    ·    {busy} în lucru"),
                13.,
                0,
                SUB,
                s - 675.,
            );
        }
        self.button(
            R(end - 345., 23., 103., 32.),
            if self.team.seed.is_some() {
                "●  GGUF"
            } else {
                "Modele"
            },
            "team:model",
            0,
        );
        self.button(R(end - 238., 23., 108., 32.), "Plan nou", "team:fresh", 3);
        self.button(
            R(end - 122., 23., 110., 32.),
            "Editor   Esc",
            "team:hide",
            1,
        );
        R(x, 77., s, 60.).panel(10., 0);
        label(x + 18., 99., "OBIECTIV COMUN", 10.5, 2, SUB, 190.);
        label(
            x + 18.,
            121.,
            if self.team.board.goal.is_empty() {
                "Alege o cerință sau scrie ce vrei să construiască echipa."
            } else {
                &self.team.board.goal
            },
            14.,
            0,
            LIGHT,
            (s - 407.).max(40.),
        );
        self.hit
            .push((R(x + 12., 78., s - 412., 58.), "team:goal".into()));
        self.button(R(end - 375., 90., 91., 34.), "Registru", "team:register", 3);
        self.button(R(end - 276., 90., 83., 34.), "Editează", "team:goal", 1);
        self.button(
            R(end - 185., 90., 173., 34.),
            if running {
                "Ⅱ   Pauză echipă"
            } else {
                "▷   Start echipă"
            },
            if running { "team:pause" } else { "team:start" },
            2,
        );
        R(x, y, left, bottom - y).panel(12., 0);
        let roster = self.team.roster;
        let diagram = self.team.diagram;
        let office = !diagram && !roster;
        let tab = if left < 540. { 67. } else { 82. };
        self.button(
            R(x + 11., y + 10., tab, 33.),
            "Masă",
            "team:office",
            office as i32,
        );
        self.button(
            R(x + 14. + tab, y + 10., tab, 33.),
            "Hartă",
            "team:map",
            diagram as i32,
        );
        self.button(
            R(x + 17. + 2. * tab, y + 10., tab, 33.),
            "Listă",
            "team:list",
            roster as i32,
        );
        if office && left > 685. && count > 0 {
            self.button(
                R(x + 281., y + 10., 94., 33.),
                if self.team.closeup {
                    "Ansamblu"
                } else {
                    "Apropie"
                },
                "team:zoom",
                3,
            );
            if left > 741. && count > 1 {
                self.button(R(x + 382., y + 10., 45., 33.), "←", "team:prev", 3);
                self.button(R(x + 432., y + 10., 45., 33.), "→", "team:next", 3);
            }
            if left > 1040. {
                label(
                    x + 612.,
                    y + 31.,
                    "Trage pentru rotire",
                    12.5,
                    0,
                    DIM,
                    left - 858.,
                );
            }
        } else if left > 795. {
            label(
                x + 283.,
                y + 31.,
                if roster {
                    "Sincronizare la fiecare pas"
                } else {
                    "Agent → fișier"
                },
                12.5,
                0,
                DIM,
                left - 532.,
            );
        }
        if office && left > 859. {
            self.button(
                R(x + 485., y + 10., 113., 33.),
                &format!("{count} / 24  agenți"),
                "team:seats",
                3,
            );
        }
        self.button(
            R(mid - 236., y + 10., 114., 33.),
            "Mesaj tuturor",
            "team:all",
            3,
        );
        self.button(R(mid - 115., y + 10., 102., 33.), "+  Agent", "team:add", 1);
        rule(x + 14., y + 54., left - 28.);
        if roster {
            let row = if h > 720. { 74. } else { 62. };
            let offered = ((bottom - y - 130.) / row).floor().max(1.) as usize;
            let len = self.team.board.people.len();
            self.team.scroll = self.team.scroll.min(len.saturating_sub(offered));
            let offset = self.team.scroll;
            for (k, i) in (offset..len).take(offered).enumerate() {
                let p = &self.team.board.people[i];
                let top = y + 64. + k as f64 * row;
                let rect = R(x + 10., top, left - 20., row - 6.);
                let sel = self.team.selected == i;
                if sel || rect.has(self.mx, self.my) {
                    rect.fill(8., LIGHT, if sel { 0.095 } else { 0.046 });
                }
                if sel {
                    rect.edge(8., LIGHT, 0.27);
                    R(x + 11., top + 12., 2., row - 30.).fill(1., LIGHT, 0.97)
                }
                let avatar = R(x + 24., top + (row - 42.) / 2., 40., 36.);
                avatar.fill(8., LIGHT, 0.065);
                avatar.edge(8., LIGHT, 0.14);
                label(
                    x + 34.,
                    top + (row + 4.) / 2.,
                    &format!("A{}", i + 1),
                    13.,
                    2,
                    LIGHT,
                    31.,
                );
                let status = self.team.status(i);
                let col = if left > 600. { mid - 200. } else { mid - 144. };
                label(
                    x + 79.,
                    top + 23.,
                    &p.file,
                    14.,
                    1,
                    if p.revoked { DIM } else { LIGHT },
                    col - x - 93.,
                );
                let desc = if !p.error.is_empty() {
                    &p.error
                } else if !p.note.is_empty() {
                    &p.note
                } else if !p.target.is_empty() {
                    &p.target
                } else {
                    &self.team.board.skills_label(i)
                };
                label(x + 79., top + row - 20., desc, 12.5, 0, SUB, col - x - 93.);
                label(col, top + 23., &status, 13., 2, LIGHT, mid - col - 17.);
                let dep = p
                    .depends
                    .map_or("".into(), |j| format!("   ·   după A{}", j + 1));
                label(
                    col,
                    top + row - 20.,
                    &format!("Pas {}{dep}", p.step),
                    12.,
                    0,
                    SUB,
                    mid - col - 17.,
                );
                if self.team.active.iter().any(|r| r.idx == i) && !self.state.reduced {
                    let track = left - 106.;
                    let pos = (t * 0.42).fract();
                    line(
                        x + 79. + pos * track * 0.82,
                        top + row - 8.,
                        x + 79. + (pos * 0.82 + 0.18) * track,
                        top + row - 8.,
                        LIGHT,
                        0.57,
                        1.2,
                    )
                }
                self.hit.push((rect, format!("team:select:{i}")));
            }
            let log_y = y + 68. + (len.saturating_sub(offset).min(offered) as f64) * row;
            if bottom - log_y > 143. {
                rule(x + 16., log_y + 3., left - 32.);
                label(
                    x + 21.,
                    log_y + 31.,
                    "ACTIVITATE RECENTĂ",
                    11.,
                    2,
                    SUB,
                    220.,
                );
                let n = ((bottom - log_y - 110.) / 23.).max(0.) as usize;
                for (j, (_, actor, value)) in
                    self.team.board.events.iter().rev().take(n).enumerate()
                {
                    let yy = log_y + 58. + j as f64 * 23.;
                    label(x + 22., yy, actor, 12., 2, LIGHT, 110.);
                    label(x + 138., yy, value, 12.5, 0, SUB, left - 162.);
                }
            }
        } else {
            let recent = if office && h > 740. {
                65.
            } else if h > 840. {
                100.
            } else if h > 740. {
                69.
            } else {
                0.
            };
            let top = y + 55.;
            let stop = bottom - 60. - recent;
            let area = R(x + 4., top, left - 8., stop - top);
            if office {
                self.office(area, t);
            } else {
                self.team_map(area, t);
            }
            if recent > 0. {
                rule(x + 15., stop, left - 30.);
                label(x + 20., stop + 25., "ACTIVITATE RECENTĂ", 11., 2, DIM, 210.);
                if office && left > 520. {
                    let info = if self.team.closeup {
                        "Roata mouse-ului schimbă agentul"
                    } else if count > 6 {
                        "Trage masa sau folosește roata"
                    } else {
                        "Click pe numele fișierului pentru editor"
                    };
                    label(mid - 310., stop + 25., info, 11.8, 0, DIM, 300.);
                }
                for (j, (_, actor, value)) in self
                    .team
                    .board
                    .events
                    .iter()
                    .rev()
                    .take(if recent > 90. { 2 } else { 1 })
                    .enumerate()
                {
                    let yy = stop + 49. + j as f64 * 22.;
                    label(x + 21., yy, actor, 12.5, 2, LIGHT, 105.);
                    label(x + 134., yy, value, 12.5, 0, SUB, left - 154.);
                }
            }
        }
        rule(x + 14., bottom - 60., left - 28.);
        self.button(R(x + 15., bottom - 46., 95., 32.), "Jurnal", "team:log", 3);
        self.button(
            R(x + 118., bottom - 46., 109., 32.),
            "Diagnostic",
            "team:diagnostic",
            3,
        );
        if left > 570. {
            self.button(
                R(x + 235., bottom - 46., 125., 32.),
                if self.team.board.context.is_some() {
                    "Surse active"
                } else {
                    "Surse comune"
                },
                "team:sources",
                3,
            );
        }
        if left > 782. {
            label(
                x + 377.,
                bottom - 25.,
                if self.team.board.testing {
                    if self.team.board.native {
                        "Analiză nativă"
                    } else {
                        "Cargo · copie izolată"
                    }
                } else {
                    "Aplicare cu aprobare"
                },
                12.,
                0,
                SUB,
                left - 590.,
            );
        }
        self.button(
            R(mid - 194., bottom - 46., 179., 32.),
            "Compară lotul",
            "team:preview",
            1,
        );
        let x2 = mid + 12.;
        R(x2, y, right, bottom - y).panel(12., 0);
        let a = x2 + 18.;
        let rw = right - 36.;
        let half = (rw - 9.) * 0.5;
        let i = self.team.selected;
        if let Some(p) = self.team.board.people.get(i).cloned() {
            label(
                a,
                y + 32.,
                &format!("A{:02}   /   {}", i + 1, self.team.status(i)),
                12.,
                2,
                LIGHT,
                rw - 121.,
            );
            self.button(
                R(end - 129., y + 11., 113., 31.),
                "Deschide",
                "team:open",
                3,
            );
            rule(a, y + 54., rw);
            label(a, y + 84., &p.file, 15., 1, LIGHT, rw);
            let n = if h < 740. { 2 } else { 4 };
            let text = if p.target.is_empty() {
                "Acest agent folosește ținta comună. Îi poți atribui o sarcină proprie."
            } else {
                &p.target
            };
            for (j, l) in draw::wrap(text, (rw / 7.9) as usize)
                .iter()
                .take(n)
                .enumerate()
            {
                label(a, y + 111. + j as f64 * 19., l, 13., 0, SUB, rw);
            }
            let controls = y + 119. + n as f64 * 19.;
            if !p.revoked {
                self.button(R(a, controls, half, 32.), "Țintă proprie", "team:target", 1);
                self.button(
                    R(a + half + 9., controls, half, 32.),
                    "Dependență",
                    "team:link",
                    3,
                );
                self.button(
                    R(a, controls + 40., half, 32.),
                    if p.paused {
                        "Reia agent"
                    } else {
                        "Pauză agent"
                    },
                    "team:toggle",
                    3,
                );
                self.button(
                    R(a + half + 9., controls + 40., half, 32.),
                    "Revocă",
                    "team:remove",
                    3,
                );
                self.button(
                    R(a, controls + 80., rw, 32.),
                    &self.team.board.skills_short(i),
                    "team:skills",
                    1,
                );
                self.button(R(a, bottom - 48., half, 33.), "Vezi codul", "team:draft", 1);
                self.button(
                    R(a + half + 9., bottom - 48., half, 33.),
                    &format!("Mesaj lui A{}", i + 1),
                    "team:one",
                    2,
                );
            }
            let top = controls + 138.;
            let room = bottom - 68. - top;
            if room > 54. {
                rule(a, top - 5., rw);
                let message = p
                    .inbox
                    .last()
                    .filter(|_| p.error.is_empty() && p.feedback.is_empty());
                let title = message
                    .map(|(from, _, _)| format!("MESAJ DE LA A{from}"))
                    .unwrap_or_else(|| "ULTIMUL REZULTAT".into());
                label(a, top + 22., &title, 11., 2, DIM, rw);
                let review = self.team.board.critic_label(i).filter(|_| p.done);
                let current = if !p.error.is_empty() {
                    &p.error
                } else if !p.feedback.is_empty() {
                    &p.feedback
                } else if let Some((_, _, m)) = message {
                    m
                } else if let Some(review) = &review {
                    review
                } else if !p.note.is_empty() {
                    &p.note
                } else {
                    "Nu există încă un răspuns."
                };
                let lines = draw::wrap(current, (rw / 7.9) as usize);
                for (j, l) in lines.iter().take(((room - 28.) / 19.) as usize).enumerate() {
                    label(a, top + 49. + j as f64 * 19., l, 13., 0, LIGHT, rw);
                }
                let rest = room - 59. - lines.len() as f64 * 19.;
                let run = self
                    .team
                    .active
                    .iter()
                    .find(|r| r.idx == i && !r.stop.load(Ordering::Acquire));
                let draft = run.and_then(|r| r.live.read());
                let screen = draft.as_ref().or_else(|| run.map(|r| &r.screen));
                if (screen.is_some() || !p.excerpt.is_empty()) && rest > 78. {
                    let yy = bottom - rest - 66.;
                    R(a, yy, rw, rest).fill(7., LIGHT, 0.043);
                    label(
                        a + 12.,
                        yy + 20.,
                        if draft.is_some() {
                            "CIORNĂ ÎN DIRECT · NEVERIFICATĂ"
                        } else if screen.is_some() {
                            "PAGINA TRIMISĂ AGENTULUI"
                        } else {
                            "ULTIMA EDITARE"
                        },
                        10.,
                        2,
                        SUB,
                        rw - 24.,
                    );
                    let lines =
                        draw::wrap(screen.unwrap_or(&p.excerpt), ((rw - 24.) / 7.9) as usize);
                    let count = ((rest - 29.) / 17.) as usize;
                    let skip = if draft.is_some() {
                        lines.len().saturating_sub(count)
                    } else {
                        0
                    };
                    for (k, l) in lines.iter().skip(skip).take(count).enumerate() {
                        label(
                            a + 12.,
                            yy + 41. + 17. * k as f64,
                            l,
                            12.,
                            1,
                            LIGHT,
                            rw - 24.,
                        );
                    }
                } else if rest > 83. && !roster {
                    let yy = bottom - rest - 66.;
                    R(a, yy, rw, rest).fill(7., 0x020202, 0.44);
                    R(a, yy, rw, rest).edge(7., LIGHT, 0.10);

                    if let Some(d) = self.docs.iter().find(|d| d.name == p.file) {
                        label(a + 13., yy + 23., "ÎN EDITOR", 10., 2, SUB, rw - 29.);
                        let cursor = d
                            .text
                            .get(..p.offset)
                            .map_or(0, |s| s.matches('\n').count());
                        for (k, l) in d
                            .text
                            .lines()
                            .skip(cursor)
                            .take(((rest - 39.) / 18.) as usize)
                            .enumerate()
                        {
                            let ly = yy + 46. + k as f64 * 18.;
                            label(a + 12., ly, &(cursor + k + 1).to_string(), 11., 1, DIM, 40.);
                            label(a + 56., ly, l, 12., 1, LIGHT, rw - 71.);
                        }
                    } else if !p.assigned_preview.is_empty() {
                        label(
                            a + 13.,
                            yy + 23.,
                            "FIȘIER ALOCAT · FRAGMENT INIȚIAL",
                            10.,
                            2,
                            SUB,
                            rw - 29.,
                        );
                        for (k, l) in p
                            .assigned_preview
                            .lines()
                            .take(((rest - 39.) / 18.) as usize)
                            .enumerate()
                        {
                            label(
                                a + 13.,
                                yy + 46. + k as f64 * 18.,
                                l,
                                12.,
                                1,
                                LIGHT,
                                rw - 29.,
                            );
                        }
                    } else {
                        label(
                            a + 13.,
                            yy + 47.,
                            "Deschide fișierul pentru previzualizare",
                            12.,
                            0,
                            SUB,
                            rw - 29.,
                        );
                    }
                } else if rest > 96. && roster {
                    let hh = rest.min(151.);
                    let ww = hh * 1.29;
                    let data = self.field.responding(
                        (ww * 1.5) as usize,
                        (hh * 1.5) as usize,
                        t as f32 - argus_particles::ASSEMBLY,
                        View::Mark,
                        self.talk.signal(self.state.reduced),
                    );
                    R((x2 + (right - ww) * 0.5).round(), bottom - hh - 73., ww, hh).rgba(
                        &data,
                        (ww * 1.5) as usize,
                        (hh * 1.5) as usize,
                    );
                }
            }
        } else {
            label(
                a,
                y + 36.,
                "Selectează un fișier cu + Agent.",
                14.,
                2,
                LIGHT,
                rw,
            );
        }
        let state = if !self.notice.is_empty() {
            &self.notice
        } else if self.team.board.state.is_empty() {
            "Date locale   ·   Propunerile rămân separate până la aprobare"
        } else {
            &self.team.board.state
        };
        label(x + 6., h - 24., state, 13., 0, SUB, s - 199.);
        label(
            end - 174.,
            h - 24.,
            if self.pace.eco {
                "Profil economic"
            } else {
                "Resurse adaptive"
            },
            12.,
            2,
            DIM,
            174.,
        );
    }
}
