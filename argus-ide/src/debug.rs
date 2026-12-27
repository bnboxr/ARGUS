//! DAP over a local, explicitly selected connection. No reverse-run requests.
use super::*;
use link::Link;
use serde_json::{json, Value as V};
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Debug {
    wire: Option<Link>,
    seq: u64,
    ready: bool,
    init_event: bool,
    launched: bool,
    configured: bool,
    stopping: Option<Instant>,
    requests: BTreeMap<u64, (String, Instant)>,
    thread: Option<i64>,
    frame: Option<i64>,
    stack: Vec<V>,
    values: Vec<V>,
    threads: Vec<V>,
    conditions: bool,
    config_done: bool,
    generation: u64,
    /// After a stop, the place and its values are shown without choices.
    follow: bool,
    awaited: usize,
    /// Sent as soon as the adapter is ready.
    plan: Option<V>,
}
impl Debug {
    pub fn connected(&self) -> bool {
        self.wire.is_some()
    }
    fn send(&mut self, cmd: &str, args: V) -> Result<()> {
        ensure!(self.requests.len() < 96, "Prea multe cereri în așteptare");
        let sock = self
            .wire
            .as_ref()
            .context("Conectează un adaptor DAP de încredere")?;
        self.seq += 1;
        sock.send(json!({"seq":self.seq,"type":"request","command":cmd,"arguments":args}))?;
        self.requests.insert(self.seq, (cmd.into(), Instant::now()));
        Ok(())
    }
    fn clear(&mut self) {
        self.frame = None;
        self.stack.clear();
        self.values.clear();
        self.generation += 1;
        self.requests.retain(|_, (c, _)| {
            !matches!(
                c.as_str(),
                "stackTrace" | "variables" | "scopes" | "evaluate" | "threads"
            )
        });
    }
    pub fn stop(&mut self) -> Result<()> {
        if self.connected() && self.stopping.is_none() {
            self.requests.clear();
            self.clear();
            self.send(
                "disconnect",
                json!({"terminateDebuggee":self.launched,"restart":false}),
            )?;
            self.stopping = Some(Instant::now());
        }
        Ok(())
    }
    fn stack(&mut self) -> Result<()> {
        let id = self.thread.context("Alege un fir de execuție")?;
        self.send(
            "stackTrace",
            json!({"threadId":id,"startFrame":0,"levels":128}),
        )
    }
    fn vars(&mut self, v: i64) -> Result<()> {
        ensure!(v > 0, "Valoare simplă");
        // A range is only sent for long lists: gdb refuses one past the end.
        let long = self
            .values
            .iter()
            .any(|x| x["variablesReference"] == v && x["indexedVariables"].as_i64() > Some(250));
        self.send(
            "variables",
            if long {
                json!({"variablesReference":v,"filter":"indexed","start":0,"count":250})
            } else {
                json!({"variablesReference":v})
            },
        )
    }
}
impl App {
    pub(crate) fn debug_launch(&mut self, plan: vscode::Launch) -> Result<()> {
        ensure!(!self.debug.connected(), "Oprește întâi sesiunea DAP deschisă");
        if plan.adapter == "gdb" {
            self.debug_command("gdb", "")?;
        } else {
            let own = self.root.join(".venv/bin/python");
            let has = |p: &Path| {
                std::process::Command::new(p)
                    .args(["-c", "import debugpy"])
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            };
            let exe = [Some(own).filter(|p| p.is_file()), tools::which("python3")]
                .into_iter()
                .flatten()
                .find(|p| has(p))
                .context("Instalează debugpy: python3 -m pip install debugpy")?;
            self.debug = Debug {
                wire: Some(Link::program(&exe, &["-m", "debugpy.adapter"], &self.root)?),
                ..Default::default()
            };
            self.debug_initialize()?;
        }
        self.report(&format!("DAP · {}", plan.name));
        self.debug.plan = Some(plan.args);
        Ok(())
    }
    fn debug_initialize(&mut self) -> Result<()> {
        self.debug.send("initialize",json!({"clientID":"argus","adapterID":"argus","pathFormat":"path","linesStartAt1":true,"columnsStartAt1":true,"supportsVariablePaging":true,"supportsRunInTerminalRequest":false,"supportsStartDebuggingRequest":false}))
    }
    fn breakpoints(&mut self, path: &str) -> Result<()> {
        let p = safe(&self.root, path)?;
        let points = self.state.breaks.get(path).cloned().unwrap_or_default();
        let mut list = vec![];
        for (row, cond) in points {
            let mut b = json!({"line":row});
            if !cond.is_empty() {
                ensure!(self.debug.conditions, "Adaptorul nu acceptă condiții");
                b["condition"] = json!(cond)
            }
            list.push(b)
        }
        self.debug.send(
            "setBreakpoints",
            json!({"source":{"path":p},"breakpoints":list,"sourceModified":false}),
        )
    }
    fn config_debug(&mut self) -> Result<()> {
        if self.debug.configured || !self.debug.launched {
            return Ok(());
        }
        for path in self.state.breaks.keys().cloned().collect::<Vec<_>>() {
            self.breakpoints(&path)?;
        }
        self.debug.configured = true;
        if self.debug.config_done {
            self.debug.send("configurationDone", json!({}))?
        }
        Ok(())
    }
    pub fn debug_command(&mut self, op: &str, s: &str) -> Result<()> {
        if op == "stop" {
            return self.debug.stop();
        }
        ensure!(self.debug.stopping.is_none(), "Depanator în curs de oprire");
        match op {
            "connect" | "gdb" => {
                ensure!(
                    !self.debug.connected(),
                    "Oprește întâi sesiunea DAP deschisă"
                );
                self.debug = Debug {
                    wire: Some(if op == "gdb" {
                        let exe = tools::which("gdb").context("Instalează gdb 14 sau mai nou")?;
                        Link::program(&exe, &["-q", "-i", "dap"], &self.root)?
                    } else {
                        Link::new(s)?
                    }),
                    ..Default::default()
                };
                self.debug_initialize()?;
            }
            "launch" => {
                ensure!(
                    self.debug.ready && !self.debug.launched,
                    "Adaptorul nu este pregătit pentru pornire"
                );
                let path = safe(&self.root, s)?;
                use std::os::unix::fs::PermissionsExt;
                ensure!(
                    path.is_file() && path.metadata()?.permissions().mode() & 0o111 != 0,
                    "Alege un executabil din proiect"
                );
                ensure!(
                    !self.docs.iter().any(Doc::dirty),
                    "Salvează fișierele înainte de depanare"
                );
                self.debug.send("launch",json!({"program":path,"cwd":self.root,"args":[],"stopOnEntry":true,"stopAtBeginningOfMainSubprogram":true,"noDebug":false,"console":"internalConsole"}))?;
                self.debug.launched = true;
                if self.debug.init_event {
                    self.config_debug()?
                }
            }
            "break" | "condition" => {
                let d = self.doc();
                let path = d.name.clone();
                let row = d.pos(d.cursor).0 + 1;
                ensure!(
                    safe(&self.root, &path)?.is_file(),
                    "Deschide un fișier salvat"
                );
                ensure!(s.len() <= 1024, "Condiție prea lungă");
                let points = self.state.breaks.entry(path.clone()).or_default();
                if op == "break" && points.contains_key(&row) {
                    points.remove(&row);
                    self.notice = format!("Punct eliminat · {path}#{row}");
                } else {
                    points.insert(row, s.into());
                    self.notice = format!("Punct de oprire · {path}#{row} {s}");
                }
                let empty = points.is_empty();
                if empty {
                    self.state.breaks.remove(&path);
                }
                self.persist()?;
                if self.debug.configured {
                    self.breakpoints(&path)?;
                }
            }
            "list" => {
                self.matches = self
                    .state
                    .breaks
                    .iter()
                    .flat_map(|(p, l)| {
                        l.iter().map(move |(row, c)| {
                            (p.clone(), row.saturating_sub(1), format!("●  {c}"))
                        })
                    })
                    .collect();
                self.console = "matches".into();
                self.show_dock = true;
                self.console_scroll = 0;
            }
            "pause" | "continue" | "stepIn" | "stepOut" | "next" => {
                let id = self.debug.thread.context("Alege un fir")?;
                self.debug.send(op, json!({"threadId":id}))?;
                if op != "pause" {
                    self.debug.clear();
                }
            }
            "stack" => self.debug.stack()?,
            "threads" => self.debug.send("threads", json!({}))?,
            "eval" => {
                let f = self.debug.frame.context("Alege un cadru oprit")?;
                self.debug.send(
                    "evaluate",
                    json!({"frameId":f,"expression":s,"context":"watch"}),
                )?;
            }
            "select" | "thread" | "child" => {
                let (gen, i) = s.split_once('/').context("Selecție invalidă")?;
                ensure!(
                    gen.parse::<u64>()? == self.debug.generation,
                    "Starea procesului s-a schimbat"
                );
                let i = i.parse::<usize>()?;
                if op == "select" {
                    self.select_frame(i)?
                } else if op == "thread" {
                    let id = self
                        .debug
                        .threads
                        .get(i)
                        .and_then(|v| v["id"].as_i64())
                        .context("Fir inactiv")?;
                    self.debug.clear();
                    self.debug.thread = Some(id);
                    self.debug.stack()?;
                } else {
                    let id = self
                        .debug
                        .values
                        .get(i)
                        .and_then(|v| v["variablesReference"].as_i64())
                        .context("Variabilă inactivă")?;
                    self.debug.vars(id)?
                }
            }
            "values" => {
                let id = self.debug.frame.context("Alege un cadru oprit")?;
                self.debug.send("scopes", json!({"frameId":id}))?;
            }
            _ => bail!("Comandă DAP necunoscută"),
        }
        Ok(())
    }
    fn select_frame(&mut self, i: usize) -> Result<()> {
        let f = self.debug.stack.get(i).context("Cadru inactiv")?.clone();
        self.debug.frame = f["id"].as_i64();
        if let Some(s) = f["source"]["path"].as_str() {
            let path = Path::new(s);
            if let Some(p) = path.strip_prefix(&self.root).ok().and_then(Path::to_str) {
                if safe(&self.root, p).is_ok_and(|p| p.is_file()) {
                    self.open(p)?;
                    self.goto(f["line"].as_u64().unwrap_or(1).saturating_sub(1) as usize);
                }
            }
        }
        self.debug_command("values", "")
    }
    fn dap_reply(&mut self, m: V) -> Result<()> {
        let body = &m["body"];
        if m["type"] == "request" {
            self.debug.seq += 1;
            self.debug.wire.as_ref().unwrap().send(json!({"type":"response","seq":self.debug.seq,"command":m["command"],"request_seq":m["seq"],"success":false,"message":"Reverse request disabled"}))?;
        } else if m["type"] == "event" {
            if self.debug.stopping.is_some() {
                return Ok(());
            }
            match m["event"].as_str().unwrap_or("") {
                "initialized" => {
                    self.debug.init_event = true;
                    self.config_debug()?;
                }
                "stopped" => {
                    self.debug.clear();
                    self.debug.follow = true;
                    self.debug.thread = body["threadId"].as_i64().or(self.debug.thread);
                    self.report(&format!("DAP · oprire · {}", body["reason"]));
                    if self.debug.thread.is_some() {
                        self.debug.stack()?
                    } else {
                        self.debug.send("threads", json!({}))?
                    }
                }
                "continued" => self.debug.clear(),
                "thread" if body["reason"] == "started" => {
                    if self.debug.thread.is_none() {
                        self.debug.thread = body["threadId"].as_i64();
                    }
                }
                "terminated" | "exited" => {
                    self.report(&format!("DAP · sesiune încheiată · {}", body["exitCode"]));
                    self.debug.launched = false;
                    self.debug.stop()?;
                }
                "output" => {
                    if let Some(s) = body["output"].as_str() {
                        self.report(&s.chars().take(5000).collect::<String>());
                        self.show_dock = true;
                    }
                }
                _ => (),
            }
        } else if let Some((cmd, _)) = m["request_seq"]
            .as_u64()
            .and_then(|id| self.debug.requests.remove(&id))
        {
            if cmd == "disconnect" {
                self.debug = Default::default();
                ensure!(m["success"] == true, "Adaptorul nu a confirmat oprirea");
                self.notice = "DAP deconectat".into();
                return Ok(());
            }
            if m["success"] != true {
                if cmd == "launch" {
                    self.debug.launched = false;
                }
                // gdb answers this way when it stops at the start of main.
                if cmd == "configurationDone" && m["message"] == "notStopped" {
                    return Ok(());
                }
                bail!("DAP · {cmd} · {}", m["message"])
            }
            match cmd.as_str() {
                "initialize" => {
                    self.debug.ready = true;
                    self.debug.conditions = body["supportsConditionalBreakpoints"] == true;
                    self.debug.config_done = body["supportsConfigurationDoneRequest"] == true;
                    self.notice = "Adaptor DAP conectat".into();
                    if let Some(plan) = self.debug.plan.take() {
                        // gdb 14 and 15 may run the program at once, so the places go first.
                        if plan.get("stopAtBeginningOfMainSubprogram").is_some() {
                            for path in self.state.breaks.keys().cloned().collect::<Vec<_>>() {
                                self.breakpoints(&path)?;
                            }
                        }
                        self.debug.send("launch", plan)?;
                        self.debug.launched = true;
                        if self.debug.init_event {
                            self.config_debug()?;
                        }
                    }
                }
                "setBreakpoints" => {
                    for bp in body["breakpoints"].as_array().into_iter().flatten() {
                        self.report(&format!(
                            "Punct {} · confirmat {} · {}",
                            bp["line"],
                            bp["verified"],
                            bp["message"].as_str().unwrap_or("")
                        ));
                    }
                }
                "evaluate" => {
                    self.report(&format!(
                        "Evaluare · {}",
                        body["result"].as_str().unwrap_or("")
                    ));
                    self.show_dock = true;
                }
                "threads" | "stackTrace" | "scopes" | "variables" => {
                    let (key, act, title) = match cmd.as_str() {
                        "threads" => ("threads", "thread", "Fire"),
                        "stackTrace" => ("stackFrames", "select", "Stivă"),
                        "scopes" => ("scopes", "child", "Domenii"),
                        _ => ("variables", "child", "Variabile"),
                    };
                    let mut arr = body[key].as_array().cloned().unwrap_or_default();
                    arr.truncate(250);
                    let mut items = vec![];
                    for (i, v) in arr.iter().enumerate() {
                        let caption = format!(
                            "{}  {}  {}",
                            v["name"].as_str().unwrap_or(""),
                            v["value"].as_str().unwrap_or(""),
                            v["line"]
                                .as_u64()
                                .map(|n| format!("#{n}"))
                                .unwrap_or_default()
                        );
                        let expandable =
                            act != "child" || v["variablesReference"].as_i64().unwrap_or(0) > 0;
                        let action = if expandable {
                            format!("debug:{act}:{}/{i}", self.debug.generation)
                        } else {
                            "dismiss".into()
                        };
                        let label: String = caption.chars().take(420).collect();
                        self.report(&label);
                        items.push((label, action));
                    }
                    self.show_dock = true;
                    match act {
                        "thread" => self.debug.threads = arr,
                        "select" => self.debug.stack = arr,
                        _ => self.debug.values = arr,
                    }
                    if self.debug.follow {
                        match act {
                            "select" if !self.debug.stack.is_empty() => return self.select_frame(0),
                            "child" if cmd == "scopes" => {
                                let scopes = self
                                    .debug
                                    .values
                                    .iter()
                                    .filter(|v| v["name"] != "Registers" && v["expensive"] != true)
                                    .filter_map(|v| v["variablesReference"].as_i64())
                                    .filter(|id| *id > 0)
                                    .take(3)
                                    .collect::<Vec<_>>();
                                self.debug.awaited = scopes.len();
                                self.debug.follow = !scopes.is_empty();
                                for id in scopes {
                                    self.debug.vars(id)?;
                                }
                            }
                            "child" => {
                                self.debug.awaited = self.debug.awaited.saturating_sub(1);
                                self.debug.follow = self.debug.awaited > 0;
                            }
                            _ => {}
                        }
                        return Ok(());
                    }
                    if !items.is_empty() && self.pending.is_none() && self.query.is_none() {
                        self.menu(title, items)
                    }
                }
                _ => (),
            }
        }
        Ok(())
    }
    pub fn debug_tick(&mut self) -> Result<bool> {
        let mut dirty = false;
        if self
            .debug
            .stopping
            .is_some_and(|t| t.elapsed().as_secs() >= 4)
        {
            bail!("Adaptorul nu a confirmat oprirea procesului")
        }
        if self
            .debug
            .requests
            .values()
            .any(|(_, t)| t.elapsed().as_secs() > 60)
        {
            self.debug.stop()?;
            self.notice = "DAP · termen expirat, se solicită oprirea".into();
        }
        for _ in 0..20 {
            let Some(w) = &self.debug.wire else { break };
            let Some(v) = w.poll()? else { break };
            dirty = true;
            if let Err(e) = self.dap_reply(v) {
                self.fail(e)
            }
        }
        Ok(dirty)
    }
}
