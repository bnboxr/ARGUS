//! Fine-tuning of the chat model on the owner's examples. The work runs in a
//! child process with low priority. The result is a small adapter kept beside
//! the models: the original model never changes, and the adapter is used only
//! after the owner turns it on.
use super::*;
use serde_json::{json, Value};
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::Write;
unsafe extern "C" {
    fn arg_lora_train(
        model: *const c_char,
        adapter: *const c_char,
        system: *const c_char,
        resume: i32,
        users: *const *const c_char,
        answers: *const *const c_char,
        train: i32,
        held: i32,
        size: i32,
        rank: i32,
        layers: i32,
        epochs: i32,
        rate: f32,
        threads: i32,
        report: unsafe extern "C" fn(*mut c_void, *const c_char, i32, i32, f64) -> bool,
        token: *mut c_void,
    ) -> i32;
}
const LIMIT: u64 = 50_000_000;
type Pair = (String, String);
#[derive(Default, Debug)]
pub struct Set {
    pub train: Vec<Pair>,
    pub held: Vec<Pair>,
    /// Examples left out because they are evaluation questions.
    pub dropped: usize,
}
fn pairs(v: &Value) -> Result<Vec<Pair>> {
    let text = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    if let Some(list) = v["messages"].as_array() {
        // Every answer with the question before it. Tools and system text are not learned.
        return Ok(list
            .windows(2)
            .filter(|w| w[0]["role"] == "user" && w[1]["role"] == "assistant")
            .filter_map(|w| Some((w[0]["content"].as_str()?.trim().into(), w[1]["content"].as_str()?.trim().into())))
            .filter(|p: &Pair| !p.0.is_empty() && !p.1.is_empty())
            .collect());
    }
    for (a, b) in [("user", "assistant"), ("prompt", "response"), ("question", "answer"), ("intrebare", "raspuns")] {
        if let (Some(a), Some(b)) = (text(a), text(b)) {
            return Ok(vec![(a, b)]);
        }
    }
    if let (Some(a), Some(b)) = (text("instruction"), text("output")) {
        return Ok(vec![(text("input").map_or(a.clone(), |i| format!("{a}\n\n{i}")), b)]);
    }
    bail!("folosește câmpurile user și assistant, instruction și output sau messages")
}
/// A tenth of the examples is kept apart, to measure what was learned.
fn fold(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}
/// The questions of the evaluations, the included set and the unseen one.
fn judges() -> BTreeSet<String> {
    let seed: Option<(u64, u64)> = fs::read(recovery::base().join("models/ascuns.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let unseen = seed.map(|s| exam::sheet(s.0)).unwrap_or_default();
    input::EVALUATION.lines().chain(unseen.lines()).filter_map(|l| Some(fold(serde_json::from_str::<Value>(l).ok()?["prompt"].as_str()?))).collect()
}
pub fn examples(raw: &str) -> Result<Set> {
    let mut set = Set::default();
    let mut seen = BTreeSet::new();
    let mut free = vec![];
    // A model must not learn the questions that later judge it.
    let judges = judges();
    for (i, line) in raw.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).with_context(|| format!("Linia {} nu este JSON", i + 1))?;
        ensure!(!forge_dataset::secret(&v), "Linia {} conține un posibil secret. Scoate-l înainte de antrenare", i + 1);
        for p in pairs(&v).with_context(|| format!("Linia {}", i + 1))? {
            let p = (p.0.replace('\0', " "), p.1.replace('\0', " "));
            if judges.contains(&fold(&p.0)) {
                set.dropped += 1;
                continue;
            }
            if !seen.insert(sha(&format!("{}\0{}", p.0, p.1))) {
                continue;
            }
            match v["split"].as_str() {
                Some("train") => set.train.push(p),
                Some("validation" | "test") => set.held.push(p),
                _ => free.push(p),
            }
        }
    }
    if set.held.is_empty() {
        free.sort_by_key(|p| sha(&p.0));
        // The same question may have several answers. They stay on one side.
        let mut n = (free.len() / 10).clamp(1, 100).min(free.len().saturating_sub(1));
        while n > 0 && n < free.len() && free[n].0 == free[n - 1].0 {
            n += 1;
        }
        set.held = free.drain(..n.min(free.len())).collect();
    }
    set.train.append(&mut free);
    ensure!(set.train.len() >= 8 && !set.held.is_empty(), "Sunt necesare cel puțin 9 exemple diferite");
    Ok(set)
}
pub struct Plan {
    pub data: PathBuf,
    pub model: PathBuf,
    pub out: PathBuf,
    pub epochs: i32,
    pub size: i32,
    pub rank: i32,
    pub layers: i32,
    pub rate: f32,
}
struct Progress {
    log: Vec<Value>,
    start: Instant,
    clock: Instant,
}
fn say(v: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{v}");
    let _ = out.flush();
}
unsafe extern "C" fn report(token: *mut c_void, kind: *const c_char, step: i32, total: i32, loss: f64) -> bool {
    let p = &mut *token.cast::<Progress>();
    let v = json!({"kind": CStr::from_ptr(kind).to_string_lossy(), "step": step, "total": total, "loss": loss,
        "seconds": p.clock.elapsed().as_secs_f64(), "elapsed": p.start.elapsed().as_secs()});
    p.clock = Instant::now();
    say(&v);
    p.log.push(v);
    true
}
/// The child process.
pub fn train(plan: &Plan) -> Result<()> {
    ensure!(fs::metadata(&plan.data)?.len() <= LIMIT, "Setul depășește 50 MB");
    let raw = fs::read_to_string(&plan.data)?;
    let set = examples(&raw)?;
    let adapter = plan.out.join("adaptor.gguf");
    let resume = adapter.is_file();
    directory(&plan.out)?;
    // The process ends with its parent, and leaves the processor to the editor.
    unsafe {
        libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
    say(&json!({"kind":"start","train":set.train.len(),"held":set.held.len(),"resume":resume}));
    let text = |f: fn(&Pair) -> &str| -> Result<Vec<CString>> {
        set.train.iter().chain(&set.held).map(|p| Ok(CString::new(f(p))?)).collect()
    };
    let (users, answers) = (text(|p| &p.0)?, text(|p| &p.1)?);
    let users = users.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();
    let answers = answers.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();
    let mut progress = Progress { log: vec![], start: Instant::now(), clock: Instant::now() };
    let model = CString::new(plan.model.as_os_str().as_encoded_bytes())?;
    let path = CString::new(adapter.as_os_str().as_encoded_bytes())?;
    let prompt = master::prefix()?;
    let prompt = prompt.to_string_lossy();
    let tail = prompt.char_indices().rev().nth(300).map_or(0, |c| c.0);
    let system = CString::new(&prompt[tail..])?;
    let code = unsafe {
        arg_lora_train(
            model.as_ptr(),
            path.as_ptr(),
            system.as_ptr(),
            resume as i32,
            users.as_ptr(),
            answers.as_ptr(),
            set.train.len().try_into()?,
            set.held.len().try_into()?,
            plan.size,
            plan.rank,
            plan.layers,
            plan.epochs,
            plan.rate,
            hardware::workers() as i32,
            report,
            (&raw mut progress).cast(),
        )
    };
    ensure!(
        code == 0,
        "Antrenare oprită · {}",
        match code {
            -1 => "modelul nu se deschide",
            -2 => "modelul nu are șablon de chat",
            -3 => "arhitectura modelului nu are straturile cunoscute",
            -4 => "adaptorul nu se potrivește cu modelul",
            -5 => "exemplele sunt mai lungi decât fereastra de antrenare",
            -6 => "memorie insuficientă",
            _ => "adaptorul nu poate fi salvat",
        }
    );
    let checks = progress.log.iter().filter(|v| v["kind"] == "control").filter_map(|v| v["loss"].as_f64()).collect::<Vec<_>>();
    let (before, after) = (checks[0], checks.iter().copied().fold(f64::INFINITY, f64::min));
    let manifest = json!({
        "model_sha256": digest(&plan.model)?, "adapter_sha256": digest(&adapter)?, "data_sha256": sha(&raw),
        "model": plan.model.file_name().unwrap_or_default().to_string_lossy(),
        "train": set.train.len(), "held": set.held.len(), "epochs": plan.epochs, "rank": plan.rank,
        "layers": plan.layers, "size": plan.size, "rate": plan.rate, "time": now(),
        "before": before, "after": after, "eligible": after.is_finite() && after < before * 0.98, "resumed": resume,
    });
    atomic(&plan.out.join("adaptor.json"), &serde_json::to_vec_pretty(&manifest)?)?;
    say(&json!({"kind":"gata","before":before,"after":after,"eligible":manifest["eligible"]}));
    Ok(())
}
pub fn digest(path: &Path) -> Result<String> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut h)?;
    Ok(format!("{:x}", h.finalize()))
}
/// The adapter the owner turned on for this model, with its digest.
pub fn active(models: &Path, hash: &str) -> Result<Option<(PathBuf, String)>> {
    let dir = models.join("adaptoare");
    let Ok(raw) = fs::read(dir.join("active.json")) else { return Ok(None) };
    let v: Value = serde_json::from_slice(&raw).context("Lista adaptoarelor active este deteriorată")?;
    let Some(id) = v[hash].as_str().filter(|s| valid(s)) else { return Ok(None) };
    let path = dir.join(id).join("adaptor.gguf");
    let m = manifest(&dir.join(id))?;
    ensure!(m["model_sha256"] == hash, "Adaptorul activ este pentru alt model. Alege „Fără adaptor” în Forge");
    let sum = digest(&path)?;
    ensure!(m["adapter_sha256"] == sum.as_str(), "Adaptorul activ a fost modificat. Alege „Fără adaptor” în Forge");
    Ok(Some((path, sum)))
}
fn valid(id: &str) -> bool {
    (1..=80).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn manifest(dir: &Path) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(dir.join("adaptor.json")).context("Adaptor neterminat")?)?)
}
fn choose(models: &Path, hash: &str, id: Option<&str>) -> Result<()> {
    let file = models.join("adaptoare/active.json");
    let mut v: Value = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
    let map = v.as_object_mut().context("Listă invalidă")?;
    match id {
        Some(id) => map.insert(hash.into(), id.into()),
        None => map.remove(hash),
    };
    atomic(&file, &serde_json::to_vec_pretty(&v)?)
}
pub struct Training {
    child: std::process::Child,
    lines: std::sync::mpsc::Receiver<String>,
    dir: PathBuf,
    pub note: String,
    ended: bool,
    paused: bool,
}
impl Drop for Training {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
fn clock(seconds: f64) -> String {
    let m = (seconds / 60.).ceil() as u64;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}
fn note(v: &Value) -> Option<String> {
    let loss = v["loss"].as_f64().unwrap_or(0.);
    Some(match v["kind"].as_str()? {
        "start" => format!(
            "{} exemple de învățat · {} păstrate pentru control{}{}",
            v["train"],
            v["held"],
            if v["resume"] == true { " · continuă adaptorul" } else { "" },
            if v["train"].as_u64() < Some(200) { ". Sub 200 de exemple, modelul poate răspunde mai slab la alte întrebări" } else { "" }
        ),
        "omise" if v["step"].as_i64() > Some(0) => format!("{} exemple sunt prea lungi și nu intră în antrenare", v["step"]),
        "pas" => {
            let (step, total) = (v["step"].as_f64()?, v["total"].as_f64()?);
            let left = v["seconds"].as_f64()? * (total - step);
            format!("Pas {step} din {total} · eroare {loss:.3} · încă aproximativ {}", clock(left))
        }
        "control" => format!("Control pe exemple nevăzute · eroare {loss:.3}"),
        "gata" => {
            let (a, b) = (v["before"].as_f64()?, v["after"].as_f64()?);
            if v["eligible"] == true {
                format!("Antrenare terminată · eroarea pe exemple nevăzute a scăzut de la {a:.3} la {b:.3}. Activează adaptorul din Forge")
            } else {
                format!("Antrenare terminată fără progres clar · {a:.3} înainte, {b:.3} după. Adaugă exemple mai variate")
            }
        }
        _ => return None,
    })
}
impl App {
    pub(crate) fn models_dir(&self) -> PathBuf {
        recovery::base().join("models")
    }
    fn model_now(&self) -> Result<(PathBuf, String)> {
        let raw = fs::read(self.models_dir().join("registry.json")).context("Alege întâi un model de chat")?;
        serde_json::from_slice::<assistant::Registry>(&raw)?.active.context("Alege întâi un model de chat")
    }
    fn good(&self) -> PathBuf {
        recovery::base().join("exemple.jsonl")
    }
    /// The last answer becomes a training example, as it is or corrected.
    pub(crate) fn keep_example(&mut self, corrected: Option<&str>) -> Result<()> {
        let log = &self.state.active().log;
        let i = log.iter().rposition(|m| m.0 == "ARGUS" || m.0 == "assistant").context("Nu există încă un răspuns")?;
        let user = log[..i].iter().rfind(|m| m.0 != log[i].0).context("Lipsește întrebarea")?.1.clone();
        let answer = corrected.map_or(log[i].1.clone(), str::to_owned);
        let v = json!({"user": user, "assistant": answer, "corrected": corrected.is_some(), "time": now()});
        ensure!(!forge_dataset::secret(&v), "Textul conține un posibil secret și nu a fost păstrat");
        let mut f = fs::OpenOptions::new().create(true).append(true).open(self.good())?;
        writeln!(f, "{v}")?;
        f.sync_data()?;
        self.report("Păstrat ca exemplu. Îl folosești din Forge · învață modelul din exemplele tale");
        Ok(())
    }
    pub(crate) fn lora_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        match key {
            "" => {
                let mut items = vec![];
                if let Some(t) = &self.training {
                    let wait = if t.paused { " · așteaptă până termină ARGUS de răspuns" } else { "" };
                    items.push((format!("{}{wait}", t.note), "lora".into()));
                    items.push(("Oprește antrenarea · ce s-a salvat rămâne".into(), "lora:stop".into()));
                } else {
                    items.push(("Antrenează pe un fișier JSONL…".into(), "lora:file".into()));
                    let n = fs::read_to_string(self.good()).map_or(0, |s| s.lines().count());
                    if n > 0 {
                        items.push((format!("Antrenează pe răspunsurile păstrate din chat · {n}"), "lora:kept".into()));
                    }
                }
                let hash = self.model_now().map(|m| m.1).unwrap_or_default();
                let on = active(&self.models_dir(), &hash).ok().flatten();
                let mut found = fs::read_dir(self.models_dir().join("adaptoare"))
                    .into_iter()
                    .flatten()
                    .flatten()
                    .filter_map(|e| Some((e.file_name().to_string_lossy().into_owned(), manifest(&e.path()).ok()?)))
                    .filter(|(_, m)| m["model_sha256"] == hash.as_str())
                    .collect::<Vec<_>>();
                found.sort_by(|a, b| b.0.cmp(&a.0));
                for (id, m) in found {
                    let mark = if on.as_ref().is_some_and(|a| m["adapter_sha256"] == a.1.as_str()) { "activ · " } else { "" };
                    items.push((
                        format!("{mark}{} exemple · eroare {:.3} înainte, {:.3} după", m["train"], m["before"].as_f64().unwrap_or(0.), m["after"].as_f64().unwrap_or(0.)),
                        format!("lora:one:{id}"),
                    ));
                }
                items.push(("Fără adaptor · modelul original".into(), "lora:off".into()));
                self.menu("Forge · modelul învață din exemplele tale", items);
            }
            "file" => {
                let n = self.doc().name.clone();
                self.ask("lora", "Fișier JSONL cu user și assistant pe fiecare linie", if n.ends_with(".jsonl") { &n } else { "" });
            }
            "kept" => {
                let p = self.good();
                self.lora_start(&p)?;
            }
            "path" => {
                let p = self.root.join(value.trim());
                self.lora_start(&p)?;
            }
            "stop" => {
                self.training = None;
                self.report("Antrenare oprită");
            }
            "one" => {
                ensure!(valid(value), "Adaptor necunoscut");
                let m = manifest(&self.models_dir().join("adaptoare").join(value))?;
                let mut items = vec![("Folosește-l în chat și la agenți".to_owned(), format!("lora:on:{value}"))];
                if m["eligible"] != true {
                    items[0].0 = "Folosește-l, deși controlul nu arată progres".into();
                }
                items.push(("Înapoi".into(), "lora".into()));
                self.menu(&format!("Adaptor · {} exemple · {} ture · puține exemple pot strica alte răspunsuri", m["train"], m["epochs"]), items);
            }
            "on" | "off" => {
                let (_, hash) = self.model_now()?;
                ensure!(!self.ai.busy, "Așteaptă răspunsul în curs, apoi repetă");
                let models = self.models_dir();
                if key == "on" {
                    ensure!(valid(value), "Adaptor necunoscut");
                    let m = manifest(&models.join("adaptoare").join(value))?;
                    ensure!(m["model_sha256"] == hash.as_str(), "Adaptorul este pentru alt model");
                    choose(&models, &hash, Some(value))?;
                    log(&self.home, "adaptor activat", value)?;
                } else {
                    choose(&models, &hash, None)?;
                    log(&self.home, "adaptor oprit", &hash)?;
                }
                if !self.ai.active.is_empty() {
                    self.ai.begin(Request::Reload)?;
                }
                self.report(if key == "on" { "Adaptor activat" } else { "Modelul original este din nou activ" });
            }
            _ => bail!("Acțiune Forge necunoscută"),
        }
        Ok(())
    }
    fn lora_start(&mut self, data: &Path) -> Result<()> {
        ensure!(self.training.is_none(), "O antrenare este deja în lucru");
        let (model, hash) = self.model_now()?;
        ensure!(fs::metadata(data).context("Fișierul nu există")?.len() <= LIMIT, "Setul depășește 50 MB");
        let dropped = examples(&fs::read_to_string(data)?)?.dropped;
        if dropped > 0 {
            self.report(&format!("{} de evaluare, nu intră în antrenare", counted(dropped, "exemplu este întrebare", "exemple sunt întrebări")));
        }
        // The weights a second time, the values kept for the backward pass and
        // the answers for every word of the vocabulary.
        let need = model.metadata()?.len() + 2 * 1024 * hardware::MIB;
        ensure!(
            hardware::available().1 >= hardware::RESERVE + need,
            "Antrenarea cere aproximativ {} MiB de memorie liberă. Închide alte programe sau alege un model mai mic",
            (hardware::RESERVE + need) / hardware::MIB
        );
        let dir = self.models_dir().join("adaptoare").join(format!("{}-{}", now(), &hash[..8]));
        directory(&dir)?;
        fs::copy(data, dir.join("exemple.jsonl"))?;
        let mut child = std::process::Command::new(std::env::current_exe()?)
            .arg("--antreneaza")
            .args([&dir.join("exemple.jsonl"), &dir])
            .arg("--model")
            .arg(&model)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(fs::File::create(dir.join("erori.txt"))?)
            .spawn()?;
        let out = child.stdout.take().context("Fără ieșire")?;
        let (send, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in std::io::BufRead::lines(std::io::BufReader::new(out)).map_while(Result::ok) {
                if send.send(line).is_err() {
                    break;
                }
            }
        });
        log(&self.home, "antrenare pornită", &hash)?;
        self.training = Some(Training { child, lines, dir, note: "Pregătesc antrenarea…".into(), ended: false, paused: false });
        self.report("Antrenare pornită. Se oprește singură cât timp ARGUS răspunde, iar progresul este în Forge");
        Ok(())
    }
    pub(crate) fn lora_poll(&mut self) {
        // Two models at once would each wait for the other's threads.
        let busy = self.ai.busy || self.team.working();
        let Some(t) = &mut self.training else { return };
        if busy != t.paused {
            unsafe { libc::kill(t.child.id() as i32, if busy { libc::SIGSTOP } else { libc::SIGCONT }) };
            t.paused = busy;
        }
        let mut say = None;
        while let Ok(line) = t.lines.try_recv() {
            let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
            if let Some(s) = note(&v) {
                t.note = s;
                if v["kind"] != "pas" {
                    say = Some(t.note.clone());
                }
            }
            t.ended |= v["kind"] == "gata";
        }
        if let Ok(Some(code)) = t.child.try_wait() {
            if !code.success() && !t.ended {
                let why = fs::read_to_string(t.dir.join("erori.txt")).unwrap_or_default();
                say = Some(format!("Antrenare oprită · {}", why.lines().last().unwrap_or("proces încheiat neașteptat").trim_start_matches("Error: ")));
            }
            self.training = None;
        }
        if let Some(s) = say {
            self.report(&s);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples_are_read_split_and_guarded() -> Result<()> {
        let mut raw = String::new();
        for i in 0..20 {
            raw += &json!({"instruction": format!("întrebarea {i}"), "input": "x", "output": format!("răspuns {i}")}).to_string();
            raw.push('\n');
        }
        raw += &json!({"messages":[{"role":"system","content":"s"},{"role":"user","content":"a"},{"role":"assistant","content":"b"},{"role":"user","content":"c"},{"role":"assistant","content":"d"}]}).to_string();
        let set = examples(&raw)?;
        assert_eq!((set.train.len(), set.held.len()), (20, 2));
        assert!(set.train.iter().all(|p| !set.held.contains(p)));
        assert_eq!(examples(&(raw.clone() + "\n" + &raw))?.train.len(), 20);
        let judged = json!({"user": exam_question(), "assistant": "u16"}).to_string();
        let set = examples(&(raw.clone() + "\n" + &judged))?;
        assert_eq!((set.train.len(), set.dropped), (20, 1));
        assert!(examples("{\"user\":\"a\",\"assistant\":\"b\"}").is_err());
        assert!(examples(&(raw.clone() + "\n{\"user\":\"password: hunter2222\",\"assistant\":\"b\"}")).is_err());
        assert!(examples(&(raw + "\n{\"x\":1}")).unwrap_err().to_string().contains("22"));
        Ok(())
    }
    fn exam_question() -> String {
        let v: Value = serde_json::from_str(input::EVALUATION.lines().next().unwrap()).unwrap();
        format!("  {} ", v["prompt"].as_str().unwrap().to_uppercase())
    }
    #[test]
    fn only_a_matching_untouched_adapter_is_used() -> Result<()> {
        let models = std::env::temp_dir().join(format!("argus-adaptor-{}", unique()));
        let dir = models.join("adaptoare/1-a");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("adaptor.gguf"), "GGUF1")?;
        fs::write(dir.join("adaptor.json"), json!({"model_sha256":"m","adapter_sha256":digest(&dir.join("adaptor.gguf"))?}).to_string())?;
        assert!(active(&models, "m")?.is_none());
        choose(&models, "m", Some("1-a"))?;
        assert!(active(&models, "m")?.is_some() && active(&models, "n")?.is_none());
        choose(&models, "n", Some("1-a"))?;
        assert!(active(&models, "n").is_err());
        fs::write(dir.join("adaptor.gguf"), "GGUF2")?;
        assert!(active(&models, "m").is_err());
        choose(&models, "m", None)?;
        assert!(active(&models, "m")?.is_none());
        fs::remove_dir_all(models)?;
        Ok(())
    }
}
