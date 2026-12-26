//! Client for MCP servers. A server is a local program or an address named by
//! the project or by the owner; it is used only after the owner approved that
//! exact command or address. Its descriptions and results are data, never instructions.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
const VERSION: &str = "2025-06-18";
const LIMIT: u64 = 4_000_000;
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    pub command: String,
    pub args: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub url: String,
    /// Sent with every request to `url`. `${NAME}` is read from the environment,
    /// so a key does not have to be written in the project.
    pub headers: BTreeMap<String, String>,
    pub disabled: bool,
}
impl Config {
    fn remote(&self) -> bool {
        self.command.is_empty() && !self.url.is_empty()
    }
    fn what(&self) -> String {
        if self.remote() {
            let keys = self.headers.keys().cloned().collect::<Vec<_>>().join(", ");
            return if keys.is_empty() { self.url.clone() } else { format!("{} · trimite {keys}", self.url) };
        }
        let env = self.env.keys().cloned().collect::<Vec<_>>().join(", ");
        let line = format!("{} {}", self.command, self.args.join(" "));
        if env.is_empty() { line } else { format!("{line} · variabile {env}") }
    }
    /// Approval covers these exact values; a change asks again.
    pub fn id(&self, name: &str) -> String {
        sha(serde_json::to_vec(&(name, self)).unwrap_or_default())
    }
}
pub fn configs(root: &Path, home: &Path) -> Result<BTreeMap<String, Config>> {
    let mut out = BTreeMap::new();
    for file in [home.join("mcp.json"), root.join(".argus/mcp.json"), root.join(".mcp.json")] {
        if !file.is_file() || file.is_symlink() {
            continue;
        }
        let v: Value = serde_json::from_str(&read(&file)?)
            .with_context(|| format!("{} nu este JSON valid", file.display()))?;
        for (name, c) in v["mcpServers"].as_object().into_iter().flatten() {
            ensure!(
                !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_".contains(c)),
                "Nume MCP invalid · {name}"
            );
            let c: Config = serde_json::from_value(c.clone()).with_context(|| format!("Server MCP invalid · {name}"))?;
            if !c.disabled {
                out.entry(name.clone()).or_insert(c);
            }
        }
    }
    Ok(out)
}
#[derive(Clone, Debug)]
pub struct Tool {
    pub server: String,
    pub name: String,
    pub about: String,
    pub schema: Value,
}
struct Pipe {
    child: Child,
    input: std::process::ChildStdin,
    rx: Receiver<Value>,
    id: u64,
}
impl Drop for Pipe {
    fn drop(&mut self) {
        unsafe { libc::kill(-(self.child.id() as i32), libc::SIGKILL) };
        let _ = self.child.wait();
    }
}
impl Pipe {
    fn put(&mut self, v: &Value) -> Result<()> {
        let mut line = serde_json::to_vec(v)?;
        line.push(b'\n');
        self.input.write_all(&line)?;
        Ok(self.input.flush()?)
    }
    fn call(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value> {
        self.id += 1;
        let id = self.id;
        self.put(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))?;
        let start = Instant::now();
        loop {
            let left = limit.checked_sub(start.elapsed()).context("Serverul MCP nu a răspuns la timp")?;
            let v = match self.rx.recv_timeout(left) {
                Ok(v) => v,
                Err(RecvTimeoutError::Timeout) => bail!("Serverul MCP nu a răspuns la timp"),
                Err(_) => bail!("Serverul MCP s-a oprit"),
            };
            if let Some(r) = answer(&v, id) {
                return r;
            }
            if let Some(reply) = asked(&v) {
                self.put(&reply)?;
            }
        }
    }
}
/// The result of one request, when this message carries it.
fn answer(v: &Value, id: u64) -> Option<Result<Value>> {
    if v["id"] != id || v.get("method").is_some() {
        return None;
    }
    Some(match v.get("error") {
        Some(e) => Err(anyhow::anyhow!("MCP · {}", e["message"].as_str().unwrap_or("eroare").chars().take(400).collect::<String>())),
        None => Ok(v["result"].clone()),
    })
}
/// The server may ask back. Only a ping gets a useful answer.
fn asked(v: &Value) -> Option<Value> {
    (v.get("method").is_some() && v.get("id").is_some()).then(|| {
        if v["method"] == "ping" {
            json!({"jsonrpc":"2.0","id":v["id"],"result":{}})
        } else {
            json!({"jsonrpc":"2.0","id":v["id"],"error":{"code":-32601,"message":"Unsupported"}})
        }
    })
}
/// A server behind an address, in the streamable HTTP form of the protocol.
struct Web {
    client: reqwest::blocking::Client,
    url: reqwest::Url,
    headers: reqwest::header::HeaderMap,
    id: u64,
}
fn expanded(value: &str, env: impl Fn(&str) -> Option<String>) -> Result<String> {
    let (mut out, mut rest) = (String::new(), value);
    while let Some((before, after)) = rest.split_once("${") {
        let (name, tail) = after.split_once('}').context("Variabilă MCP neînchisă")?;
        out.push_str(before);
        out.push_str(&env(name).with_context(|| format!("Lipsește variabila de mediu {name}"))?);
        rest = tail;
    }
    Ok(out + rest)
}
impl Web {
    fn new(c: &Config) -> Result<Self> {
        use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
        let url: reqwest::Url = c.url.parse().context("Adresă MCP invalidă")?;
        let near = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
        ensure!(url.scheme() == "https" || near && url.scheme() == "http", "Adresa MCP trebuie să folosească HTTPS");
        ensure!(url.username().is_empty() && url.password().is_none(), "Pune cheia în headers, nu în adresă");
        let mut headers = HeaderMap::new();
        for (k, v) in &c.headers {
            let mut v = HeaderValue::from_str(&expanded(v, |n| std::env::var(n).ok())?).context("Antet MCP invalid")?;
            v.set_sensitive(true);
            headers.insert(HeaderName::from_bytes(k.as_bytes()).context("Antet MCP invalid")?, v);
        }
        // A redirect could carry the key to another address.
        let mut client = reqwest::blocking::Client::builder()
            .connect_timeout(Duration::from_secs(12))
            .redirect(reqwest::redirect::Policy::none());
        if near {
            client = client.no_proxy();
        }
        Ok(Self { client: client.build()?, url, headers, id: 0 })
    }
    fn post(&mut self, v: &Value, limit: Duration) -> Result<reqwest::blocking::Response> {
        let r = self
            .client
            .post(self.url.clone())
            .headers(self.headers.clone())
            .header("Accept", "application/json, text/event-stream")
            .timeout(limit)
            .json(v)
            .send()
            .map_err(|e| if e.is_timeout() { anyhow::anyhow!("Serverul MCP nu a răspuns la timp") } else { anyhow::anyhow!("Serverul MCP nu răspunde") })?;
        match r.status().as_u16() {
            200..=299 => Ok(r),
            401 | 403 => bail!("Serverul MCP cere o cheie validă. Scrie-o în headers, de exemplu \"Authorization\": \"Bearer ${{CHEIA_MEA}}\""),
            300..=399 => bail!("Serverul MCP trimite la altă adresă. Scrie adresa finală"),
            404 if self.headers.contains_key("mcp-session-id") => bail!("Sesiunea MCP a expirat. Repornește serverul din listă"),
            n => bail!("Serverul MCP a răspuns cu eroarea {n}"),
        }
    }
    fn call(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value> {
        self.id += 1;
        let id = self.id;
        let r = self.post(&json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}), limit)?;
        if method == "initialize" {
            if let Some(v) = r.headers().get("mcp-session-id") {
                self.headers.insert("mcp-session-id", v.clone());
            }
        }
        let events = r
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/event-stream"));
        let mut body = BufReader::new(r.take(LIMIT));
        if !events {
            let v: Value = serde_json::from_reader(body).context("Răspuns MCP invalid")?;
            return answer(&v, id).context("Serverul MCP a răspuns la altă cerere")?;
        }
        let (mut line, mut data) = (String::new(), String::new());
        loop {
            line.clear();
            let n = body.read_line(&mut line).context("Răspuns MCP întrerupt")?;
            let row = line.trim_end_matches(['\r', '\n']);
            if let Some(part) = row.strip_prefix("data:") {
                data.push_str(part.strip_prefix(' ').unwrap_or(part));
                data.push('\n');
            }
            if row.is_empty() && !data.is_empty() {
                if let Ok(v) = serde_json::from_str::<Value>(&data) {
                    if let Some(r) = answer(&v, id) {
                        return r;
                    }
                    if let Some(reply) = asked(&v) {
                        self.post(&reply, Duration::from_secs(20))?;
                    }
                }
                data.clear();
            }
            ensure!(n > 0, "Serverul MCP a încheiat răspunsul prea devreme");
        }
    }
}
impl Drop for Web {
    fn drop(&mut self) {
        if self.headers.contains_key("mcp-session-id") {
            let end = self.client.delete(self.url.clone()).headers(self.headers.clone()).timeout(Duration::from_secs(3));
            std::thread::spawn(move || end.send());
        }
    }
}
enum Wire {
    Pipe(Pipe),
    Web(Web),
}
impl Wire {
    fn call(&mut self, method: &str, params: Value, limit: Duration) -> Result<Value> {
        match self {
            Wire::Pipe(p) => p.call(method, params, limit),
            Wire::Web(w) => w.call(method, params, limit),
        }
    }
    fn ready(&mut self, version: &str) -> Result<()> {
        let v = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        match self {
            Wire::Pipe(p) => p.put(&v),
            Wire::Web(w) => {
                w.headers.insert("mcp-protocol-version", version.parse().context("Versiune MCP invalidă")?);
                w.post(&v, Duration::from_secs(20)).map(drop)
            }
        }
    }
}
/// A running server. Calls wait for each other.
#[derive(Clone)]
pub struct Server {
    wire: Arc<Mutex<Wire>>,
    pub tools: Vec<Tool>,
}
impl Server {
    pub fn start(name: &str, c: &Config, root: &Path, rules: Option<&rules::Rules>) -> Result<Self> {
        if c.remote() {
            return Self::meet(name, Wire::Web(Web::new(c)?));
        }
        ensure!(!c.command.is_empty(), "{name} nu are nici command, nici url");
        let exe = if c.command.contains('/') {
            root.join(&c.command)
        } else {
            tools::which(&c.command).with_context(|| format!("{} nu este instalat", c.command))?
        };
        let mut command = Command::new(exe);
        if let Some(r) = rules {
            r.apply(&mut command, root)?;
        }
        let mut child = command
            .args(&c.args)
            .envs(&c.env)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()
            .with_context(|| format!("{name} nu a pornit"))?;
        let (tx, rx) = mpsc::sync_channel(64);
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            let mut out = BufReader::new(out);
            let mut line = vec![];
            loop {
                line.clear();
                match out.by_ref().take(LIMIT).read_until(b'\n', &mut line) {
                    Ok(n) if n > 0 => {}
                    _ => break,
                }
                // Text that is not a message is ignored.
                if let Ok(v) = serde_json::from_slice::<Value>(&line) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        let input = child.stdin.take().unwrap();
        Self::meet(name, Wire::Pipe(Pipe { child, input, rx, id: 0 }))
    }
    fn meet(name: &str, mut wire: Wire) -> Result<Self> {
        let limit = Duration::from_secs(60);
        let hello = wire.call(
            "initialize",
            json!({"protocolVersion":VERSION,"capabilities":{},"clientInfo":{"name":"ARGUS","version":env!("CARGO_PKG_VERSION")}}),
            limit,
        )?;
        wire.ready(hello["protocolVersion"].as_str().unwrap_or(VERSION))?;
        let mut tools = vec![];
        let mut cursor = Value::Null;
        for _ in 0..20 {
            let params = if cursor.is_null() { json!({}) } else { json!({"cursor":cursor}) };
            let page = wire.call("tools/list", params, limit)?;
            for t in page["tools"].as_array().into_iter().flatten() {
                let Some(tool) = t["name"].as_str().filter(|n| !n.is_empty() && n.len() <= 128 && !n.contains(['"', '\\', '\n'])) else {
                    continue;
                };
                tools.push(Tool {
                    server: name.into(),
                    name: tool.into(),
                    about: t["description"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ").chars().take(300).collect(),
                    schema: t["inputSchema"].clone(),
                });
            }
            cursor = page["nextCursor"].clone();
            if cursor.is_null() || tools.len() >= 256 {
                break;
            }
        }
        Ok(Self {
            wire: Arc::new(Mutex::new(wire)),
            tools,
        })
    }
    pub fn call(&self, tool: &str, arguments: &Value) -> Result<String> {
        let mut wire = self.wire.lock().map_err(|_| anyhow::anyhow!("Serverul MCP s-a oprit"))?;
        let r = wire.call("tools/call", json!({"name":tool,"arguments":arguments}), Duration::from_secs(300))?;
        let mut text = r["content"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| match c["type"].as_str() {
                Some("text") => c["text"].as_str().unwrap_or("").to_owned(),
                Some("resource") => c["resource"]["text"].as_str().unwrap_or("").to_owned(),
                Some(kind) => format!("[{kind}]"),
                None => String::new(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        if text.trim().is_empty() && !r["structuredContent"].is_null() {
            text = r["structuredContent"].to_string();
        }
        ensure!(r["isError"] != true, "{}", text.chars().take(2000).collect::<String>());
        Ok(text)
    }
}
#[derive(Default)]
pub struct Mcp {
    pub running: BTreeMap<String, Server>,
    pub starting: Vec<(String, Receiver<Result<Server>>)>,
}
impl Mcp {
    pub fn tools(&self) -> Vec<&Tool> {
        self.running.values().flat_map(|s| &s.tools).collect()
    }
}
/// The parameters of a tool in a form that a small model can follow.
pub fn outline(schema: &Value) -> String {
    let needed = schema["required"].as_array().cloned().unwrap_or_default();
    let mut parts = vec![];
    for (name, p) in schema["properties"].as_object().into_iter().flatten().take(16) {
        let kind = p["type"].as_str().unwrap_or("any");
        let mark = if needed.iter().any(|n| n == name) { "" } else { "?" };
        parts.push(format!("{name}{mark}:{kind}"));
    }
    format!("{{{}}}", parts.join(", "))
}
impl App {
    pub(crate) fn mcp_action(&mut self, arg: &str) -> Result<()> {
        let (key, name) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let all = configs(&self.root, &self.home)?;
                let mut items = vec![];
                for (name, c) in &all {
                    let (state, act) = match self.mcp.running.get(name) {
                        Some(s) => (format!("{} unelte · oprește", s.tools.len()), "stop"),
                        None => ("oprit · pornește".to_owned(), "ask"),
                    };
                    items.push((format!("{name} · {state} · {}", c.what()), format!("mcp:{act}:{name}")));
                }
                if !self.mcp.running.is_empty() {
                    items.push(("Vezi uneltele disponibile".into(), "mcp:list".into()));
                }
                items.push(("Editează .argus/mcp.json".into(), "mcp:edit".into()));
                self.menu("Servere MCP · uneltele sunt folosite de modul Agent, cu aprobarea ta", items);
            }
            "ask" => {
                let all = configs(&self.root, &self.home)?;
                let c = all.get(name).context("Server MCP necunoscut")?;
                let what = c.what();
                self.menu(
                    if c.remote() { "Adresa primește ce îi trimite modul Agent" } else { "Programul rulează cu drepturile tale" },
                    vec![
                        ("Renunță".into(), "dismiss".into()),
                        (format!("Pornește acum · {what}"), format!("mcp:start:{name}")),
                        (format!("Pornește mereu în acest proiect · {what}"), format!("mcp:always:{name}")),
                    ],
                );
            }
            "start" | "always" => {
                let all = configs(&self.root, &self.home)?;
                let c = all.get(name).context("Server MCP necunoscut")?.clone();
                if key == "always" {
                    self.state.mcp_allowed.insert(c.id(name));
                    self.persist()?;
                }
                self.mcp_start(name, c);
            }
            "stop" => {
                self.mcp.running.remove(name);
                let all = configs(&self.root, &self.home)?;
                if let Some(c) = all.get(name) {
                    self.state.mcp_allowed.remove(&c.id(name));
                }
                self.notice = format!("MCP · {name} oprit");
                self.persist()?;
            }
            "list" => {
                let text = self
                    .mcp
                    .tools()
                    .iter()
                    .map(|t| format!("{}/{} {} · {}", t.server, t.name, outline(&t.schema), t.about))
                    .collect::<Vec<_>>()
                    .join("\n");
                self.report(&format!("Unelte MCP\n{text}"));
                self.show_dock = true;
            }
            "edit" => {
                let path = ".argus/mcp.json";
                if !self.root.join(path).is_file() {
                    fs::create_dir_all(self.root.join(".argus"))?;
                    atomic(
                        &safe(&self.root, path)?,
                        b"{\n  \"mcpServers\": {\n    \"exemplu\": {\n      \"command\": \"program\",\n      \"args\": [],\n      \"disabled\": true\n    }\n  }\n}\n",
                    )?;
                }
                self.open(path)?;
            }
            _ => bail!("Operație MCP necunoscută"),
        }
        Ok(())
    }
    fn mcp_start(&mut self, name: &str, c: Config) {
        if self.mcp.running.contains_key(name) || self.mcp.starting.iter().any(|s| s.0 == name) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (root, title) = (self.root.clone(), name.to_owned());
        let rules = self.state.rules.clone();
        std::thread::spawn(move || tx.send(Server::start(&title, &c, &root, Some(&rules))));
        self.mcp.starting.push((name.into(), rx));
        self.notice = format!("MCP · pornesc {name}");
    }
    /// Starts a server that the owner already started once.
    pub(crate) fn mcp_again(&mut self, name: &str) -> Result<()> {
        let c = configs(&self.root, &self.home)?.remove(name).context("Serverul nu mai este configurat")?;
        self.mcp_start(name, c);
        Ok(())
    }
    /// Starts what the owner allowed for this project.
    pub(crate) fn mcp_restore(&mut self) {
        if self.state.mcp_allowed.is_empty() {
            return;
        }
        for (name, c) in configs(&self.root, &self.home).unwrap_or_default() {
            if self.state.mcp_allowed.contains(&c.id(&name)) {
                self.mcp_start(&name, c);
            }
        }
    }
    pub(crate) fn mcp_poll(&mut self) -> Result<bool> {
        let mut done = vec![];
        self.mcp.starting.retain(|(name, rx)| match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => true,
            Ok(r) => {
                done.push((name.clone(), r));
                false
            }
            Err(_) => false,
        });
        let changed = !done.is_empty();
        for (name, r) in done {
            match r {
                Ok(s) => {
                    self.notice = format!("MCP · {name} · {} unelte", s.tools.len());
                    log(&self.home, "mcp-start", &name)?;
                    self.mcp.running.insert(name, s);
                }
                Err(e) => self.heal(&format!("mcp:{name}"), &e.context(format!("MCP · {name}"))),
            }
        }
        Ok(changed)
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    /// A small server written for the shell, so the test needs no runtime.
    pub(crate) const SCRIPT: &str = r#"#!/bin/sh
echo "pornit, fără JSON"
while read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$line" in
    *'"method":"initialize"'*) echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"t","version":"1"}}}' ;;
    *'"method":"tools/list"'*) echo '{"jsonrpc":"2.0","id":99,"method":"ping"}'; echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"tools":[{"name":"vremea","description":"Spune vremea","inputSchema":{"type":"object","properties":{"oras":{"type":"string"},"zile":{"type":"integer"}},"required":["oras"]}}]}}' ;;
    *'"method":"tools/call"'*Cluj*) echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"content":[{"type":"text","text":"Cluj: 4 grade"}]}}' ;;
    *'"method":"tools/call"'*) echo '{"jsonrpc":"2.0","id":'"$id"',"result":{"isError":true,"content":[{"type":"text","text":"oraș necunoscut"}]}}' ;;
  esac
done
"#;
    #[test]
    fn local_server_needs_approval_and_answers() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-mcp-{}", unique()));
        let (root, home) = (dir.join("project"), dir.join("state"));
        for d in [&dir, &root, &home, &root.join(".argus")] {
            directory(d)?;
        }
        atomic(&root.join("server.sh"), SCRIPT.as_bytes())?;
        let write = |args: &str| atomic(&root.join(".argus/mcp.json"), format!(r#"{{"mcpServers":{{"meteo":{{"command":"sh","args":[{args}]}}}}}}"#).as_bytes());
        write("\"server.sh\"")?;
        let mut app = App::new(root.clone(), true, true)?;
        app.home = home.clone();
        app.mcp_restore();
        assert!(app.mcp.starting.is_empty());
        app.mcp_action("always:meteo")?;
        let start = Instant::now();
        while app.mcp.running.is_empty() {
            ensure!(start.elapsed() < Duration::from_secs(10), "{}", app.notice);
            app.mcp_poll()?;
            std::thread::sleep(Duration::from_millis(5));
        }
        let s = app.mcp.running["meteo"].clone();
        assert_eq!(s.tools[0].name, "vremea");
        assert_eq!(outline(&s.tools[0].schema), "{oras:string, zile?:integer}");
        assert_eq!(s.call("vremea", &json!({"oras":"Cluj"}))?, "Cluj: 4 grade");
        assert!(s.call("vremea", &json!({"oras":"X"})).unwrap_err().to_string().contains("necunoscut"));
        // A changed command is not covered by the earlier approval.
        app.mcp = Mcp::default();
        app.mcp_restore();
        assert_eq!(app.mcp.starting.len(), 1);
        app.mcp = Mcp::default();
        write("\"alt.sh\"")?;
        app.mcp_restore();
        assert!(app.mcp.starting.is_empty());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn a_server_behind_an_address_needs_its_key() -> Result<()> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}/mcp", listener.local_addr()?);
        std::thread::spawn(move || {
            for s in listener.incoming().flatten() {
                let mut s = BufReader::new(s);
                let (mut head, mut size) = (String::new(), 0);
                loop {
                    let mut line = String::new();
                    if s.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    let line = line.to_lowercase();
                    if let Some(n) = line.strip_prefix("content-length:") {
                        size = n.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                }
                let mut body = vec![0; size];
                s.read_exact(&mut body).unwrap();
                let v: Value = serde_json::from_slice(&body).unwrap_or_default();
                let id = &v["id"];
                let inside = head.contains("mcp-session-id: s1") && head.contains("mcp-protocol-version: 2025-06-18");
                let (code, kind, text) = match v["method"].as_str().unwrap_or("") {
                    _ if !head.contains("authorization: bearer cheie") => (401, "text/plain", String::new()),
                    "initialize" => (200, "application/json\r\nMcp-Session-Id: s1", json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":"2025-06-18"}}).to_string()),
                    _ if !inside => (400, "text/plain", String::new()),
                    "tools/list" => (200, "text/event-stream", format!(": salut\n\nevent: message\ndata: {}\n\ndata: {}\n\n",
                        json!({"jsonrpc":"2.0","method":"notifications/message","params":{}}),
                        json!({"jsonrpc":"2.0","id":id,"result":{"tools":[{"name":"suma","inputSchema":{}}]}}))),
                    "tools/call" => (200, "application/json", json!({"jsonrpc":"2.0","id":id,"result":{"content":[{"type":"text","text":"7"}]}}).to_string()),
                    _ => (202, "text/plain", String::new()),
                };
                let _ = write!(s.get_mut(), "HTTP/1.1 {code} X\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}", text.len());
            }
        });
        let mut c = Config { url, ..Default::default() };
        let root = std::env::temp_dir();
        assert!(Server::start("w", &c, &root, None).err().unwrap().to_string().contains("cheie"));
        c.headers.insert("Authorization".into(), "Bearer cheie".into());
        let s = Server::start("w", &c, &root, None)?;
        assert_eq!(s.tools[0].name, "suma");
        assert_eq!(s.call("suma", &json!({"a":3,"b":4}))?, "7");
        assert!(!c.what().contains("cheie") && c.what().contains("Authorization"));
        assert_eq!(expanded("Bearer ${A}!", |n| Some(n.to_lowercase()))?, "Bearer a!");
        assert!(expanded("${A}", |_| None).is_err());
        for bad in ["http://example.com/mcp", "https://a:b@example.com/mcp", "ftp://localhost/x"] {
            c.url = bad.into();
            assert!(Web::new(&c).is_err(), "{bad}");
        }
        Ok(())
    }
}
