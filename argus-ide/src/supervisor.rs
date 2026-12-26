//! Keeps the local model responsive: progress of the long master prompt, a
//! stalled native call and the replacement of its thread. Editing never waits.
use super::*;
use assistant::Health;
fn minutes(s: u64) -> String {
    if s < 90 {
        format!("{s} s")
    } else {
        format!("{} min", s.div_ceil(60))
    }
}
impl App {
    pub(crate) fn queued(&self) -> bool {
        self.team.running
            || self
                .state
                .chats
                .iter()
                .any(|c| c.queue.iter().any(|j| j.status == "așteaptă"))
    }
    pub(crate) fn supervise(&mut self) -> Result<bool> {
        if self
            .warm
            .is_some_and(|t| t.elapsed() > Duration::from_millis(1500))
        {
            self.warm = None;
            if !self.ai.busy && !self.ai.active.is_empty() && !self.queued() {
                self.ai.begin(Request::Warm)?;
            }
        }
        let previous = self.ai.status.clone();
        match self.ai.supervise() {
            Health::Fine => return Ok(false),
            Health::Preparing { done: 0, .. } => self.ai.status = "Pregătesc promptul…".into(),
            Health::Preparing { done, total, eta_s } => {
                self.ai.status = format!(
                    "Pregătesc promptul · {}%{}",
                    i64::from(done) * 100 / i64::from(total.max(1)),
                    eta_s.map_or(String::new(), |s| format!(" · încă {}", minutes(s)))
                );
            }
            Health::Stalled(s) => {
                log(&self.home, "model-stalled", &s.to_string())?;
                self.ai.cancel();
                self.report(&format!(
                    "Modelul nu a mai avansat de {}. Îl opresc și păstrez cererea.",
                    minutes(s)
                ));
                self.show_dock = true;
            }
            Health::Replaced => {
                log(&self.home, "model-replaced", &self.running_model())?;
                self.recover_job();
                self.team.model(&self.home, None)?;
                self.report("Motorul blocat a fost înlocuit. Reîncarc modelul înregistrat și reiau cererea.");
                self.show_dock = true;
                self.ai.begin(Request::ResumeLocal)?;
            }
            Health::Exhausted => {
                if previous != "Motor blocat" {
                    log(&self.home, "model-exhausted", "native")?;
                    self.ai.status = "Motor blocat".into();
                    self.report("Motorul s-a blocat de trei ori. Editorul rămâne disponibil. Salvează și repornește ARGUS, apoi alege un model mai mic.");
                    self.show_dock = true;
                    return Ok(true);
                }
            }
        }
        Ok(previous != self.ai.status)
    }
    fn running_model(&self) -> String {
        self.state
            .chats
            .iter()
            .flat_map(|c| &c.queue)
            .find(|j| j.status == "în curs")
            .map(|j| j.id.clone())
            .unwrap_or_default()
    }
    /// The interrupted request returns to the queue once. A second stall leaves
    /// it stopped, so a request that always blocks cannot loop forever.
    pub(crate) fn recover_job(&mut self) {
        let partial = String::from_utf8_lossy(&std::mem::take(&mut self.stream)).into_owned();
        self.ai_doc = None;
        self.work.batch.clear();
        let Some(chat) = self.state.chats.get_mut(self.job_session) else {
            return;
        };
        chat.interrupted.clear();
        if let Some(job) = chat.queue.iter_mut().find(|j| j.status == "în curs") {
            job.redirect = false;
            job.recoveries = job.recoveries.saturating_add(1);
            job.status = if job.recoveries > 1 {
                "oprit".into()
            } else {
                "așteaptă".into()
            };
            if !partial.is_empty() {
                chat.log.push(("ARGUS · întrerupt".into(), partial));
            }
        }
        if self.agent.is_some() && !self.state.chats[self.job_session].queue.iter().any(|j| j.mode == 5 && j.status == "așteaptă") {
            self.agent_stopped("Modelul s-a blocat de două ori la același pas. Am păstrat modificările pregătite.");
        }
        self.dirty();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app(name: &str) -> Result<(PathBuf, App)> {
        let dir = std::env::temp_dir().join(format!("argus-{name}-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home] {
            directory(d)?;
        }
        let mut app = App::new(root, true, true)?;
        app.home = home;
        Ok((dir, app))
    }
    #[test]
    fn interrupted_request_returns_once_and_keeps_its_partial_answer() -> Result<()> {
        let (dir, mut app) = app("recover")?;
        app.job_session = 0;
        if app.state.chats.is_empty() {
            app.state.chats.push(Default::default());
        }
        let job = Job {
            id: "a".into(),
            status: "în curs".into(),
            ..Default::default()
        };
        app.state.chats[app.job_session].queue = vec![job];
        app.stream = "început de răspuns".into();
        app.recover_job();
        let chat = &app.state.chats[app.job_session];
        assert_eq!(chat.queue[0].status, "așteaptă");
        assert!(chat.log.iter().any(|(_, t)| t == "început de răspuns"));
        app.state.chats[app.job_session].queue[0].status = "în curs".into();
        app.recover_job();
        assert_eq!(app.state.chats[app.job_session].queue[0].status, "oprit");
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
