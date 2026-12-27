use super::*;
impl App {
    pub fn redirecting(&self) -> bool {
        self.ai.busy
            && self
                .state
                .chats
                .get(self.job_session)
                .is_some_and(|c| c.queue.iter().any(|j| j.status == "în curs" && j.redirect))
    }
    /// Keep a stable request id, original source evidence and all prior messages.
    pub fn adjust_job(&mut self) -> Result<()> {
        ensure!(
            self.ai.busy && self.job_session == self.state.current,
            "Nu există cerere activă în această conversație"
        );
        let text = self.state.active().draft.trim().to_owned();
        ensure!(!text.is_empty(), "Scrie completarea în chat");
        let saved = self.state.active().clone();
        let same = self.voice_job();
        let chat = self.state.active_mut();
        let job = chat
            .queue
            .iter_mut()
            .find(|j| j.status == "în curs")
            .context("Nu există cerere în curs")?;
        let id = job.id.clone();
        let supplement = format!("\n\nUpdated user instructions for this same request:\n{text}");
        ensure!(
            job.context.len() + supplement.len() <= 65_536,
            "Scurtează completarea"
        );
        job.context.push_str(&supplement);
        job.adjustments = job.adjustments.saturating_add(1);
        job.redirect = true;
        if !self.stream.is_empty() {
            chat.log.push((
                "ARGUS · înainte de ajustare".into(),
                String::from_utf8_lossy(&self.stream).into_owned(),
            ));
        }
        chat.interrupted.clear();
        chat.log.push(("Tu · completare".into(), text));
        chat.draft.clear();
        if let Err(e) = self.persist() {
            *self.state.active_mut() = saved;
            return Err(e);
        }
        self.stream.clear();
        if same {
            self.talk.renew();
            self.talk
                .wait(self.state.current, id.clone(), self.talk.dialog);
        }
        self.ai.cancel();
        self.chat_scroll = 0;
        self.notice = "Cererea curentă va folosi completarea".into();
        log(&self.home, "adjust", &id)
    }
    pub fn restart_adjusted(&mut self) -> Result<()> {
        let chat = &mut self.state.chats[self.job_session];
        let job = chat
            .queue
            .iter_mut()
            .find(|j| j.status == "în curs" && j.redirect)
            .context("Cerere deja închisă")?;
        job.redirect = false;
        job.status = "așteaptă".into();
        self.ai.busy = false;
        self.ai_doc = None;
        self.work.batch.clear();
        self.stream.clear();
        self.ai.status = "Reiau cererea ajustată".into();
        self.persist()
    }
    pub fn run_next(&mut self) -> Result<bool> {
        let mut todo = vec![];
        for (i, c) in self.state.chats.iter().enumerate() {
            for (k, j) in c.queue.iter().enumerate() {
                if j.status == "așteaptă" {
                    todo.push((j.stamp, j.id.clone(), i, k));
                    break;
                }
            }
        }
        let Some((_, id, i, k)) = todo.into_iter().min() else {
            return Ok(false);
        };
        let mut job = self.state.chats[i].queue[k].clone();
        if job.model != self.ai.active {
            self.state.chats[i].queue[k].status = "model diferit".into();
            self.report("O cerere așteaptă modelul inițial");
            if job.mode == 5 {
                self.agent_stopped("Modelul s-a schimbat în timpul lucrului. Pornește obiectivul din nou.");
            }
            self.persist()?;
            return Ok(true);
        }
        if let Some(change) = &job.edit {
            if safe(&self.root, &change.path).and_then(|p| disk(&p)).ok()
                != Some(change.before.clone())
            {
                self.state.chats[i].queue[k].status = "sursă schimbată".into();
                self.report("Edit oprit · sursa s-a schimbat înaintea execuției");
                self.persist()?;
                return Ok(true);
            }
        }
        if job.mode == 3 {
            match self.plan_context(&mut job) {
                Ok(false) => return Ok(false),
                Ok(true) => self.state.chats[i].queue[k].proof = job.proof.clone(),
                Err(e) => {
                    self.state.chats[i].queue[k].status = "context indisponibil".into();
                    self.persist()?;
                    return Err(e);
                }
            }
        }
        let (system, domains) = crate::master::adapt(&job.system, &format!("{} {}", job.title, job.edit.as_ref().map_or("", |e| e.path.as_str())));
        let system = research::instructed(&system, &self.state.research.lines);
        if !domains.is_empty() {
            job.proof.push_str(&format!("\nDomenii ARGUS atașate: {}", domains.join(" · ")));
        }
        self.state.chats[i].queue[k].status = "în curs".into();
        self.persist()?;
        audit::during("ARGUS", &self.job_trace(job.mode, &id), "coada ta de cereri", || {
            audit::tell(&self.home, "instructions", &system, &format!("{} · instrucțiuni {} · {}", self.ai.active, &sha(&system)[..12], job.proof.replace('\n', " · ")))?;
            log(&self.home, "start", &id)
        })?;
        self.stream.clear();
        self.job_session = i;
        self.ai_doc = job.edit;
        self.work.batch = job.batch;
        if let Err(e) = self.ai.begin(Request::Generate {
            system,
            question: job.context,
            grammar: if job.mode == 5 { self.agent_grammar() } else { String::new() },
            think: self.state.think && !job.voiced && matches!(job.mode, 0 | 2 | 3),
            max: if matches!(job.mode, 1 | 4 | 5) {
                3500
            } else {
                1200
            },
        }) {
            self.complete_job("oprit");
            self.ai_doc = None;
            self.work.batch.clear();
            return Err(e);
        }
        if !job.recorded && !job.voiced && job.adjustments == 0 {
            self.state.chats[i].queue[k].recorded = true;
            self.state.chats[i].log.push(("Tu".into(), job.title));
        }
        if job.adjustments == 0 && !matches!(job.mode, 3 | 5) {
            self.state.chats[i].log.push(("Context".into(), job.proof));
        }
        self.dirty();
        Ok(true)
    }
    pub fn complete_job(&mut self, status: &str) {
        if let Some(c) = self.state.chats.get_mut(self.job_session) {
            if let Some(job) = c.queue.iter_mut().find(|j| j.status == "în curs") {
                job.status = status.into();
                let trace = if job.mode == 5 { self.trace.clone() } else { format!("cerere {}", job.id) };
                let _ = audit::during("ARGUS", &trace, "coada ta de cereri", || log(&self.home, status, &job.id));
                if status != "răspuns primit" {
                    c.log.push((
                        "ARGUS".into(),
                        format!(
                            "Cerere întreruptă. Poți relua explicit din coadă. {}",
                            job.id
                        ),
                    ))
                }
                self.dirty()
            }
        }
    }
    pub fn keymap(&mut self, s: &str) -> Result<()> {
        let (key, action) = s.split_once('=').context("Scrie litera = comanda")?;
        let key = key.trim().to_ascii_lowercase();
        let action = action.trim();
        ensure!(
            input::valid_binding(&key),
            "Alege o literă sau shift+literă"
        );
        if action.is_empty() {
            self.state.keys.remove(&key);
        } else {
            ensure!(
                input::commands().iter().any(|(_, cmd)| *cmd == action),
                "Comandă necunoscută"
            );
            self.state.keys.insert(key, action.into());
        }
        Ok(())
    }
    pub fn resume_step(&mut self, i: usize) -> Result<()> {
        let s = self.state.steps[i].clone();
        if !s.file.is_empty() {
            self.open(&s.file)?;
            self.goto(s.row)
        }
        if let Some(index) = self
            .state
            .chats
            .iter()
            .position(|c| c.title == s.conversation)
        {
            self.state.current = index;
            self.mode = self.state.active().mode;
        }
        let actual = sha(self.doc().saved());
        let changed = !s.context.ends_with(&actual);
        self.state.steps[i].paused = false;
        self.state.steps[i].done = false;
        let mut text = format!(
            "Continuă obiectivul «{}».\nSursa de la creare · {}\n",
            s.title, s.context
        );
        if changed {
            text.push_str(
                "Sursa a fost modificată. Verifică diferențele înainte de a propune schimbări.\n",
            )
        }
        for item in self.state.steps.iter().filter(|s| s.done).rev().take(6) {
            text.push_str(&format!("Pas terminat · {} · {}\n", item.title, item.proof))
        }
        if !self.state.active().draft.is_empty() {
            self.state.active_mut().draft.push('\n')
        }
        self.state.active_mut().draft.push_str(&text);
        self.state.show_assistant = true;
        self.focus = "chat".into();
        self.notice = "Context restabilit în ciornă".into();
        self.dirty();
        Ok(())
    }
    /// Every step of the agent serves the goal, not a request of its own.
    pub(crate) fn job_trace(&self, mode: usize, id: &str) -> String {
        if mode == 5 { self.trace.clone() } else { format!("cerere {id}") }
    }
    /// The newest events that hold the words. Each one can explain itself.
    pub fn activity_log(&mut self, query: &str) -> Result<()> {
        let query = query.to_lowercase();
        let mut items = vec![
            ("Caută în activitate…".to_owned(), "events:find".to_owned()),
            ("Exportă activitatea ca text".into(), "events:export".into()),
            ("Șterge textele, păstrează lanțul de dovezi".into(), "events:forget".into()),
        ];
        let all = audit::events(&self.home)?;
        let line = |e: &audit::Event| {
            format!("{} · {} · {}{}", audit::utc(e.time), e.actor, audit::name(&e.action), e.text.as_ref().map_or(String::new(), |t| format!(" · {}", t.replace('\n', " ").chars().take(160).collect::<String>())))
        };
        let found = all.iter().rev().filter(|e| query.is_empty() || line(e).to_lowercase().contains(&query) || e.trace.to_lowercase().contains(&query));
        items.extend(found.take(500).map(|e| (line(e), format!("events:why:{}", e.n))));
        self.menu(&format!("Activitate · {} evenimente", all.len()), items);
        Ok(())
    }
    pub(crate) fn events_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => self.activity_log("")?,
            "find" => self.ask("events", "Ce cauți în activitate?", ""),
            "why" => {
                let text = audit::why(&self.home, value.parse()?)?;
                self.report(&text);
                self.console_scroll = 0;
                self.show_dock = true;
            }
            "export" => {
                let mut out = String::new();
                for e in audit::events(&self.home)? {
                    out += &format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", e.n, audit::utc(e.time), e.session, e.actor, e.trace, e.rule, e.action, e.text.unwrap_or_default().replace(['\n', '\t'], " "));
                }
                let path = self.home.join(format!("activitate-{}.tsv", now()));
                atomic(&path, out.as_bytes())?;
                self.report(&format!("Activitate exportată · {}", path.display()));
                self.show_dock = true;
            }
            "forget" => {
                audit::trim(&self.home, now() + 1)?;
                log(&self.home, "texte șterse", "")?;
                self.report("Textele activității au fost șterse. Lanțul de dovezi a rămas întreg");
            }
            _ => bail!("Acțiune necunoscută pentru activitate"),
        }
        Ok(())
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Replacement {
    path: String,
    old: String,
    new: String,
}
pub fn proposal(files: &[Change], response: &str) -> Result<Vec<Change>> {
    let mut content = response.trim();
    if content.starts_with("\x60\x60\x60") && content.ends_with("\x60\x60\x60") {
        content = content
            .split_once('\n')
            .context("Bloc de date nevalid")?
            .1
            .trim_end_matches("\x60\x60\x60")
            .trim();
    }
    let actions: Vec<Replacement> =
        serde_json::from_str(content).context("Lotul propus nu respectă formatul JSON")?;
    ensure!(
        !actions.is_empty() && actions.len() <= 64,
        "Lot gol sau prea mare"
    );
    let mut result = vec![];
    let mut accepted = 0;
    for source in files {
        let before = source.before.as_ref().context("Sursa lipsește")?;
        let normalized = before.replace("\r\n", "\n");
        let mut pieces = vec![];
        for item in actions.iter().filter(|a| a.path == source.path) {
            ensure!(
                !item.old.is_empty() && !item.new.contains('\0'),
                "Editare lipsită de context"
            );
            let mut found = normalized.match_indices(&item.old);
            let (begin, _) = found.next().context("Fragment absent în sursa inițială")?;
            ensure!(
                found.next().is_none(),
                "Înlocuire ambiguă în {}",
                source.path
            );
            pieces.push((begin, begin + item.old.len(), &item.new));
            accepted += 1;
        }
        pieces.sort_unstable();
        ensure!(
            !pieces.windows(2).any(|p| p[0].1 > p[1].0),
            "Editări suprapuse"
        );
        if pieces.is_empty() {
            continue;
        }
        let mut after = normalized;
        for (a, b, s) in pieces.into_iter().rev() {
            after.replace_range(a..b, s)
        }
        if before.contains("\r\n") {
            after = after.replace("\r\n", "\n").replace('\n', "\r\n")
        }
        if *before != after {
            result.push(Change {
                path: source.path.clone(),
                before: Some(before.clone()),
                after: Some(after),
            })
        }
    }
    ensure!(
        accepted == actions.len() && !result.is_empty(),
        "Lotul conține căi neincluse în context sau nu aduce schimbări"
    );
    Ok(result)
}
