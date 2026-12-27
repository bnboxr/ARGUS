//! The same App without a window. It serves scripts, servers without X11 and
//! long runs after the editor is closed. Permissions stay as in the IDE.
use super::*;
use serde::Deserialize;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

static STOP: AtomicBool = AtomicBool::new(false);
extern "C" fn on_signal(_: libc::c_int) {
    STOP.store(true, Ordering::Release);
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Agent {
    file: String,
    target: String,
    #[serde(default)]
    after: Option<usize>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Plan {
    goal: String,
    agents: Vec<Agent>,
    /// "none", "native" or "cargo".
    #[serde(default)]
    checks: String,
}
pub enum Job {
    Ask(String, usize),
    /// A goal, and whether Cargo may run in the isolated copy.
    Agent(String, bool),
    Team(PathBuf),
    /// Continues the plan stored for this project.
    Resume,
    /// Continues the goals stored for this project.
    Rest,
    /// Goals, hours and the permitted kind of check.
    Night(Vec<String>, u64, String),
    /// Questions with known answers: a file, or the ones included.
    Evaluate(String),
}
pub struct Options {
    pub root: PathBuf,
    pub model: Option<PathBuf>,
    pub json: bool,
    pub apply: bool,
    /// Started by a window that closed. Another window may take it back.
    pub behind: bool,
    pub job: Job,
}
struct Watcher {
    lines: usize,
    status: String,
    state: String,
    events: usize,
    quiet: bool,
}
impl Watcher {
    fn show(&mut self, app: &App) {
        if self.quiet {
            self.lines = app.output.len();
            return;
        }
        // The dock keeps its last 5000 lines. A shorter list was trimmed.
        for l in app.output.iter().skip(self.lines.min(app.output.len())) {
            eprintln!("{l}");
        }
        self.lines = app.output.len();
        if app.ai.busy && app.ai.status != self.status {
            self.status = app.ai.status.clone();
            eprintln!("· {}", self.status);
        }
        let (state, events) = app.team.progress(self.events);
        for e in events {
            eprintln!("  {e}");
            self.events += 1;
        }
        if state != self.state {
            eprintln!("· {state}");
            self.state = state;
        }
    }
}
fn turn(app: &mut App, w: &mut Watcher) -> Result<()> {
    ensure!(!STOP.load(Ordering::Acquire), "Oprit de utilizator");
    audit::during("ARGUS", "", "lucru fără fereastră", || app.tick())?;
    w.show(app);
    std::thread::sleep(Duration::from_millis(15));
    Ok(())
}
pub fn run(o: Options) -> Result<()> {
    let handler = on_signal as extern "C" fn(libc::c_int);
    unsafe {
        libc::signal(libc::SIGINT, handler as libc::sighandler_t);
        libc::signal(libc::SIGTERM, handler as libc::sighandler_t);
    }
    let mut app = App::new(o.root.canonicalize()?, true, false)?;
    app.pace = hardware::Pace::new(hardware::weak());
    if o.behind {
        background::announce(&app.home)?;
    }
    app.warden_start()?;
    app.sense_open();
    let mut w = Watcher {
        lines: app.output.len(),
        status: String::new(),
        state: String::new(),
        events: 0,
        quiet: o.json,
    };
    app.ai.begin(match &o.model {
        Some(p) => Request::Open(p.canonicalize()?),
        None => Request::ResumeLocal,
    })?;
    while app.ai.busy {
        turn(&mut app, &mut w)?;
    }
    ensure!(
        !app.ai.active.is_empty(),
        "Modelul nu a pornit. Verifică mesajele de mai sus."
    );
    app.warm = None;
    let result = match &o.job {
        Job::Ask(text, mode) => ask(&mut app, &mut w, text, *mode, o.json),
        Job::Agent(text, checks) => agent(&mut app, &mut w, text, *checks, &o),
        Job::Team(file) => plan(&mut app, file).and_then(|_| team(&mut app, &mut w, &o)),
        Job::Night(goals, hours, checks) => night(&mut app, &mut w, goals, *hours, checks, &o),
        Job::Rest => {
            let (checks, until) = (app.state.night.checks.clone(), app.state.night.until);
            let left = if until == 0 { 0 } else { until.saturating_sub(now()).div_ceil(3600).clamp(1, 24) };
            night(&mut app, &mut w, &[], left, &checks, &o)
        }
        Job::Evaluate(file) => evaluate(&mut app, &mut w, file),
        Job::Resume => app
            .team_continue()
            .and_then(|_| team(&mut app, &mut w, &o)),
    };
    if result.is_err() {
        app.team.suspend(&app.home)?;
        if app.ai.busy {
            app.ai.cancel();
        }
    }
    app.persist()?;
    result
}
fn ask(app: &mut App, w: &mut Watcher, text: &str, mode: usize, json: bool) -> Result<()> {
    app.mode = mode;
    let traces = app.state.traces.len();
    app.state.active_mut().draft = text.into();
    let id = app.queue_text(None)?;
    let mut shown = 0;
    let status = loop {
        turn(app, w)?;
        if !json && app.stream.len() > shown {
            std::io::stdout().write_all(&app.stream[shown..])?;
            std::io::stdout().flush()?;
            shown = app.stream.len();
        }
        let chat = app.state.active();
        let job = chat
            .queue
            .iter()
            .find(|j| j.id == id)
            .context("Cerere dispărută din coadă")?;
        if !matches!(job.status.as_str(), "așteaptă" | "în curs") {
            break job.status.clone();
        }
    };
    ensure!(status == "răspuns primit", "Cererea s-a încheiat · {status}");
    let answer = app
        .state
        .active()
        .log
        .iter()
        .rev()
        .find(|(who, _)| who == "ARGUS")
        .map(|(_, t)| t.clone())
        .unwrap_or_default();
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "model": app.ai.active, "answer": answer, "trace": app.state.traces.get(traces)
            }))?
        );
    } else {
        println!("{}", answer.as_bytes().get(shown..).map_or("".into(), String::from_utf8_lossy));
    }
    Ok(())
}
fn agent(app: &mut App, w: &mut Watcher, text: &str, checks: bool, o: &Options) -> Result<()> {
    let start = Instant::now();
    app.mode = 5;
    app.state.active_mut().draft = text.into();
    app.agent_begin()?;
    let from = app.state.active().log.len();
    let mut shown = from;
    let mut steps = 0;
    while app.agent.is_some() {
        turn(app, w)?;
        // No person answers here: only what the command line allowed runs.
        if let Some(nonce) = app.ticket_nonce(checks) {
            app.query = None;
            app.grant(&nonce)?;
        } else if app.ticket.is_some() {
            app.query = None;
            app.action("drop8")?;
        }
        for (who, t) in app.state.active().log.iter().skip(shown) {
            if !o.json && who != "ARGUS" {
                println!("{:4} s  {who} · {t}", start.elapsed().as_secs());
            }
        }
        shown = app.state.active().log.len();
        for (what, result) in app.agent_trail().iter().skip(steps) {
            if !o.json {
                eprintln!("  {what}\n{}", result.lines().take(12).map(|l| format!("    | {l}\n")).collect::<String>());
            }
            steps += 1;
        }
    }
    let answer = app.state.active().log.iter().skip(from).rev().find(|(w, _)| w == "ARGUS").map(|(_, t)| t.clone()).unwrap_or_default();
    let changed = app.pending.as_ref().map_or(vec![], |p| p.changes.iter().map(|c| c.path.clone()).collect::<Vec<_>>());
    if !changed.is_empty() && o.apply {
        app.apply()?;
    } else if !changed.is_empty() {
        let store = app.home.join("propuneri");
        directory(&store)?;
        let file = store.join(format!("agent-{}.json", unique()));
        atomic(&file, &serde_json::to_vec_pretty(&app.pending.take().unwrap().changes)?)?;
        eprintln!("Propunere salvată · {}", file.display());
    }
    if o.json {
        println!("{}", serde_json::to_string_pretty(&serde_json::json!({"model": app.ai.active, "answer": answer, "changed": changed, "applied": o.apply && !changed.is_empty(), "seconds": start.elapsed().as_secs()}))?);
    } else {
        println!("\n{answer}");
    }
    Ok(())
}
fn night(app: &mut App, w: &mut Watcher, goals: &[String], hours: u64, checks: &str, o: &Options) -> Result<()> {
    if !goals.is_empty() {
        app.state.night = Default::default();
    }
    for g in goals {
        app.night_add(g)?;
    }
    app.night_start(checks, hours)?;
    while app.state.night.running {
        if let Err(e) = turn(app, w) {
            // The window that asks for the work continues it.
            if o.behind && STOP.load(Ordering::Acquire) {
                app.planner = None;
                app.team.suspend(&app.home)?;
                return Err(e);
            }
            app.night_stop(&format!("{e:#}"))?;
            return Err(e);
        }
    }
    if o.json {
        println!("{}", serde_json::to_string_pretty(&app.state.night)?);
    } else {
        println!("{}", app.state.night.text());
    }
    Ok(())
}
fn evaluate(app: &mut App, w: &mut Watcher, file: &str) -> Result<()> {
    app.evaluate(file, false)?;
    while app.ai.busy {
        turn(app, w)?;
    }
    println!("{}", assistant::capabilities(&recovery::base().join("models")));
    Ok(())
}
fn plan(app: &mut App, file: &Path) -> Result<()> {
    ensure!(
        file.metadata()?.len() <= 256_000,
        "Planul depășește 256 KB"
    );
    let p: Plan = serde_json::from_slice(&fs::read(file)?).context("Plan JSON invalid")?;
    ensure!(!p.agents.is_empty(), "Planul nu are agenți");
    ensure!(
        matches!(p.checks.as_str(), "" | "none" | "native" | "cargo"),
        "checks acceptă none, native sau cargo"
    );
    app.team_action("reset")?;
    app.team_submit("goal", &p.goal)?;
    for (i, a) in p.agents.iter().enumerate() {
        app.team_submit("add", &a.file)?;
        app.query = None;
        app.team_submit("target", &a.target)?;
        if let Some(n) = a.after {
            ensure!(n > 0 && n <= i, "Dependența trebuie să fie un agent anterior");
            app.team_action(&format!("after:{}", n - 1))?;
        }
    }
    app.team_action(match p.checks.as_str() {
        "native" => "native",
        "cargo" => "verify",
        _ => "run",
    })
}
fn team(app: &mut App, w: &mut Watcher, o: &Options) -> Result<()> {
    let start = Instant::now();
    while app.team.working() {
        turn(app, w)?;
    }
    turn(app, w)?;
    let summary = app.team.summary(start.elapsed().as_secs());
    let complete = summary["complete"] == true;
    let mut applied = false;
    if complete && summary["changed"].as_u64() > Some(0) {
        app.team_action("preview")?;
        if let Some(p) = &app.pending {
            for c in &p.changes {
                eprintln!("Propunere · {}", c.path);
            }
        }
        if o.apply {
            app.apply()?;
            applied = true;
        } else {
            app.pending = None;
        }
    }
    if o.json {
        let mut v = summary;
        v["applied"] = applied.into();
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        println!(
            "Echipă · {} · {}",
            if complete { "încheiată" } else { "oprită înainte de final" },
            if applied {
                "modificări aplicate"
            } else if complete {
                "propunerile te așteaptă în IDE, la Echipă"
            } else {
                "vezi motivul fiecărui agent în IDE, la Echipă"
            }
        );
    }
    ensure!(complete, "Plan incomplet");
    Ok(())
}
