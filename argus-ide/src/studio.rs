//! Local, bounded reports. Project text never authorizes tools.
use super::*;
use serde_yaml::Value as Y;
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    io::Read,
    os::unix::fs::OpenOptionsExt,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
};
const CI: &str = "ARGUS-CI.md";
const ARC: &str = "ARGUS-Arhitectura.md";
const AUDIT: &str = "ARGUS-Dependente.md";

fn limited(root: &Path, rel: &str, limit: usize, header: bool) -> Result<Vec<u8>> {
    let path = safe(root, rel)?;
    let file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= if header { 32768 } else { limit as u64 },
        "Fișier prea mare sau tip neacceptat"
    );
    let mut bytes = Vec::new();
    file.take((limit + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(
        header || bytes.len() <= limit,
        "Fișier modificat în timpul citirii"
    );
    if header {
        bytes.truncate(limit)
    }
    Ok(bytes)
}
fn clean(s: &str) -> bool {
    !s.is_empty()
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
pub(crate) fn slug(s: &str) -> bool {
    s.len() <= 64
        && !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn label(s: &str) -> String {
    s.chars()
        .take(180)
        .map(|c| {
            if c.is_alphanumeric() || " ._/-+".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}
fn secret(text: &str) -> bool {
    forge_dataset::secret(&serde_json::Value::String(text.to_owned()))
}
#[derive(serde::Deserialize)]
struct Card {
    name: String,
    version: String,
    description: String,
    #[serde(default)]
    forbid: Vec<String>,
}
/// A complete, validated SKILL.md. `sha` covers the whole file.
#[derive(Clone)]
pub(crate) struct Sheet {
    pub name: String,
    pub version: String,
    pub description: String,
    pub forbid: Vec<String>,
    pub body: String,
    pub sha: String,
}
fn card(bytes: &[u8]) -> Result<(Card, usize)> {
    let mut pos = 0;
    for (i, line) in bytes.split_inclusive(|v| *v == b'\n').enumerate() {
        let prior = pos;
        pos += line.len();
        let s = std::str::from_utf8(line)?.trim_end();
        if i == 0 {
            ensure!(s == "---", "Antet YAML absent");
            continue;
        }
        if s == "---" {
            let a = bytes
                .iter()
                .position(|v| *v == b'\n')
                .context("Antet incomplet")?
                + 1;
            let v: Card = serde_yaml::from_slice(&bytes[a..prior])?;
            ensure!(
                clean(&v.name)
                    && v.name.len() <= 90
                    && clean(&v.version)
                    && v.version.len() <= 48
                    && clean(&v.description)
                    && v.description.len() <= 360
                    && v.forbid.len() <= 8
                    && v.forbid.iter().all(|f| clean(f) && f.len() <= 80),
                "Metadate invalide"
            );
            return Ok((v, pos));
        }
    }
    bail!("Antet incomplet sau peste 8 KiB")
}
fn entries(root: &Path) -> Result<Vec<String>> {
    let dir = safe(root, ".argus/skills").context("Creează .argus/skills în proiect")?;
    let mut out = vec![];
    for (n, item) in fs::read_dir(dir)
        .context("Lipsește directorul .argus/skills")?
        .enumerate()
    {
        ensure!(
            n < 128,
            "Sunt acceptate cel mult 128 de intrări în .argus/skills"
        );
        out.push(item?.file_name().to_string_lossy().to_string())
    }
    out.sort();
    Ok(out)
}
fn skills(root: &Path) -> Result<Vec<(String, String)>> {
    let mut out = vec![];
    let mut bad = 0;
    for id in entries(root)? {
        if !slug(&id) {
            bad += 1;
            continue;
        }
        let path = format!(".argus/skills/{id}/SKILL.md");
        let Ok(bytes) = limited(root, &path, 8192, true) else {
            bad += 1;
            continue;
        };
        let Ok((m, end)) = card(&bytes) else {
            bad += 1;
            continue;
        };
        out.push((
            format!("{} · v{} · {} · {}", m.name, m.version, id, m.description),
            format!("usecard:{id}:{}", sha(&bytes[..end])),
        ));
    }
    ensure!(
        !out.is_empty(),
        "Nu există fișe valide · {bad} intrări ignorate"
    );
    out.sort();
    if bad != 0 {
        out.push((format!("{bad} intrări nevalide ignorate"), "focus".into()))
    }
    Ok(out)
}
pub(crate) fn sheet(raw: &[u8]) -> Result<Sheet> {
    let (m, k) = card(&raw[..raw.len().min(8192)])?;
    let body = std::str::from_utf8(&raw[k..])?.trim();
    ensure!(
        !body.is_empty()
            && body.len() <= 24576
            && !secret(body)
            && body
                .lines()
                .all(|l| l.is_empty() || clean(&l.replace('\t', " "))),
        "Fișă goală, sensibilă, prea mare sau invalidă"
    );
    Ok(Sheet {
        name: m.name,
        version: m.version,
        description: m.description,
        forbid: m.forbid,
        body: body.into(),
        sha: sha(raw),
    })
}
pub(crate) fn project_sheet(root: &Path, id: &str) -> Result<Sheet> {
    ensure!(slug(id), "Identificator invalid");
    let path = format!(".argus/skills/{id}/SKILL.md");
    sheet(&limited(root, &path, 32768, false)?)
}
/// Valid project sheets and the number of entries that were ignored.
pub(crate) fn project_sheets(root: &Path) -> Result<(Vec<(String, Sheet)>, usize)> {
    let dir = root.join(".argus/skills");
    if dir.symlink_metadata().is_err() {
        return Ok((vec![], 0));
    }
    let mut bad = 0;
    let mut out = vec![];
    for id in entries(root)? {
        match project_sheet(root, &id) {
            Ok(s) => out.push((id, s)),
            Err(_) => bad += 1,
        }
    }
    Ok((out, bad))
}
fn invoke(root: &Path, id: &str, expected: &str) -> Result<String> {
    ensure!(slug(id), "Identificator invalid");
    let path = format!(".argus/skills/{id}/SKILL.md");
    let raw = limited(root, &path, 32768, false)?;
    let (_, k) = card(&raw[..raw.len().min(8192)])?;
    ensure!(
        sha(&raw[..k]) == expected,
        "Fișa s-a schimbat. Redeschide lista"
    );
    let s = sheet(&raw)?;
    Ok(format!(
        "\n[Fișă locală · {} v{} · {} · SHA-256 {}]\n{}\n[Sfârșit fișă]\n",
        s.name, s.version, path, s.sha, s.body
    ))
}

fn needs(v: &Y) -> Result<Vec<String>> {
    match v {
        Y::Null => Ok(vec![]),
        Y::String(s) => Ok(vec![s.clone()]),
        Y::Sequence(a) => a
            .iter()
            .map(|x| Ok(x.as_str().context("Dependență CI invalidă")?.to_owned()))
            .collect(),
        _ => bail!("Format needs invalid"),
    }
}
fn workflow(text: &str) -> Result<String> {
    let doc: Y = serde_yaml::from_str(text).map_err(|e| {
        anyhow::anyhow!(
            "YAML invalid la linia {}",
            e.location().map_or(0, |p| p.line())
        )
    })?;
    let jobs = doc["jobs"].as_mapping().context("Secțiune jobs absentă")?;
    ensure!(
        !jobs.is_empty() && jobs.len() <= 128,
        "Număr de joburi neacceptat"
    );
    let mut graph = BTreeMap::new();
    let mut out = String::new();
    for (k, v) in jobs {
        let name = k.as_str().context("Nume job invalid")?;
        ensure!(slug(name), "Nume job invalid");
        let deps = needs(&v["needs"])?;
        ensure!(deps.len() <= 128, "Prea multe dependențe");
        graph.insert(name.to_owned(), deps);
        if v.get("uses").is_some() {
            ensure!(
                v["uses"].as_str().is_some_and(|s| !s.trim().is_empty())
                    && v.get("steps").is_none(),
                "Job reutilizabil invalid · {name}"
            );
            writeln!(
                out,
                "- {name} · flux reutilizat, conținut extern neanalizat"
            )?;
            continue;
        }
        ensure!(v.get("runs-on").is_some(), "Lipsește runs-on · {name}");
        let steps = v["steps"].as_sequence().context("Secțiune steps absentă")?;
        ensure!(
            !steps.is_empty() && steps.len() <= 512,
            "Număr de pași neacceptat"
        );
        let mut unpinned = 0;
        for (i, step) in steps.iter().enumerate() {
            let run = step.get("run");
            let uses = step.get("uses");
            ensure!(
                run.is_some() ^ uses.is_some(),
                "{name} · pas {} · alege un singur run sau uses",
                i + 1
            );
            ensure!(
                run.or(uses)
                    .and_then(Y::as_str)
                    .is_some_and(|v| !v.trim().is_empty()),
                "{name} · pas gol {}",
                i + 1
            );
            if let Some(action) = uses.and_then(Y::as_str) {
                if !action.starts_with("./")
                    && !action.rsplit_once('@').is_some_and(|(_, v)| {
                        v.len() == 40 && v.bytes().all(|c| c.is_ascii_hexdigit())
                    })
                {
                    unpinned += 1
                }
            }
        }
        writeln!(
            out,
            "- {name} · {} pași · {unpinned} acțiuni externe fără revizie SHA fixă",
            steps.len()
        )?;
    }
    for (name, deps) in &graph {
        ensure!(
            deps.iter().all(|d| graph.contains_key(d)),
            "Referință needs necunoscută în {name}"
        )
    }
    let mut done = BTreeSet::new();
    while !graph.is_empty() {
        let ready: Vec<_> = graph
            .iter()
            .filter(|(_, deps)| deps.iter().all(|d| done.contains(d)))
            .map(|(k, _)| k.clone())
            .collect();
        ensure!(!ready.is_empty(), "Ciclu între joburi sau dependențele lor");
        writeln!(out, "- Etapă posibilă · {}", ready.join(", "))?;
        for k in ready {
            graph.remove(&k);
            done.insert(k);
        }
    }
    Ok(out)
}

fn running(stop: &AtomicBool) -> Result<()> {
    ensure!(!stop.load(Ordering::Acquire), "Operație anulată");
    Ok(())
}
fn ci_report(root: &Path, stop: &AtomicBool) -> Result<String> {
    let dir = safe(root, ".github/workflows").context("Lipsește directorul .github/workflows")?;
    let mut paths = Vec::new();
    for (i, e) in fs::read_dir(dir)?.enumerate() {
        ensure!(i < 128, "Peste 128 de intrări în directorul CI");
        let n = e?
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("Nume CI invalid"))?;
        if n.ends_with(".yml") || n.ends_with(".yaml") {
            paths.push(format!(".github/workflows/{n}"))
        }
    }
    ensure!(
        !paths.is_empty(),
        "Nu există configurații GitHub Actions în proiect"
    );
    paths.sort();
    let mut out=String::from("# Configurația CI\n\nAnaliză locală a structurii și dependențelor. Nu se rulează pași sau expresii și nu se contactează servicii.\n");
    let mut failures = 0;
    let mut total = 0;
    for path in &paths {
        running(stop)?;
        let bytes = limited(root, path, 256 * 1024, false)?;
        total += bytes.len();
        ensure!(total <= 2 * 1024 * 1024, "Configurații peste 2 MiB");
        writeln!(out, "\n## {}\n\nSHA-256 {}\n", label(path), sha(&bytes))?;
        match workflow(std::str::from_utf8(&bytes)?) {
            Ok(s) => out.push_str(&s),
            Err(e) => {
                failures += 1;
                writeln!(out, "- Eroare · {e}")?;
            }
        }
    }
    writeln!(
        out,
        "\n{} fișiere analizate, {failures} cu erori structurale.",
        paths.len()
    )?;
    Ok(out)
}

fn audit(root: &Path, owner: &str, stop: &AtomicBool) -> Result<String> {
    ensure!(
        clean(owner) && owner.len() <= 96 && !secret(owner),
        "Responsabil invalid"
    );
    let lock = limited(root, "Cargo.lock", 2_000_000, false)?;
    let manifest = limited(root, "Cargo.toml", 512_000, false)?;
    let doc: toml::Value = toml::from_str(std::str::from_utf8(&lock)?)
        .map_err(|_| anyhow::anyhow!("Cargo.lock invalid"))?;
    let cfg: toml::Value = toml::from_str(std::str::from_utf8(&manifest)?)
        .map_err(|_| anyhow::anyhow!("Cargo.toml invalid"))?;
    let pkgs = doc
        .get("package")
        .and_then(toml::Value::as_array)
        .context("Lista package lipsește")?;
    ensure!(
        !pkgs.is_empty() && pkgs.len() <= 4096,
        "Inventar gol sau peste 4096 de intrări"
    );
    let mut out=format!("# Inventar de dependențe Cargo\n\nResponsabil · {}\n\nCargo.lock · {}\n\nCargo.toml · {}\n\nFișiere salvate din proiectul curent. Analiză offline și numai în citire. Adresele surselor și valorile sensibile nu se exportă. Verificarea formatului amprentei nu confirmă conținutul pachetelor sau absența vulnerabilităților.\n",label(owner),sha(&lock),sha(&manifest));
    let mut notes = 0;
    let mut names: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (name, spec) in cfg
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
    {
        running(stop)?;
        if spec.get("git").is_some() && spec.get("rev").and_then(toml::Value::as_str).is_none() {
            notes += 1;
            writeln!(
                out,
                "\n- {} · sursă Git fără revizie în manifest",
                label(name)
            )?;
        }
    }
    out.push_str("\n| Pachet | Versiune | Origine | Observație |\n|---|---|---|---|\n");
    for p in pkgs {
        running(stop)?;
        let field = |k: &str| p.get(k).and_then(toml::Value::as_str);
        let (name, version) = (
            field("name").context("Lipsește numele")?,
            field("version").context("Lipsește versiunea")?,
        );
        ensure!(
            slug(name)
                && version.len() <= 96
                && version
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b".-+".contains(&c)),
            "Nume sau versiune neacceptată"
        );
        names
            .entry(name.to_owned())
            .or_default()
            .insert(version.to_owned());
        let (kind, note) = match field("source") {
            None => ("local", "fără checksum de registru"),
            Some(s) if s.starts_with("registry+") || s.starts_with("sparse+") => {
                let valid = field("checksum")
                    .is_some_and(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()));
                if !valid {
                    notes += 1
                }
                (
                    "registru",
                    if valid {
                        "format SHA-256 valid"
                    } else {
                        "amprentă absentă sau invalidă"
                    },
                )
            }
            Some(s) if s.starts_with("git+") => {
                let fixed = s.rsplit_once('#').is_some_and(|(_, h)| {
                    matches!(h.len(), 40 | 64) && h.bytes().all(|b| b.is_ascii_hexdigit())
                });
                if !fixed {
                    notes += 1
                }
                (
                    "Git",
                    if fixed {
                        "revizie prezentă"
                    } else {
                        "revizie nespecificată"
                    },
                )
            }
            Some(_) => {
                notes += 1;
                ("alta", "de examinat")
            }
        };
        writeln!(out, "| {name} | {version} | {kind} | {note} |")?
    }
    let duplicates = names
        .iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>();
    writeln!(
        out,
        "\n{} pachete · {notes} observații de verificat · {} nume cu versiuni multiple.\n\n{}",
        pkgs.len(),
        duplicates.len(),
        duplicates.join(", ")
    )?;
    Ok(out)
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
pub struct Risk {
    asset: String,
    boundary: String,
    measure: String,
    owner: String,
}
fn risk(input: &str) -> Result<Risk> {
    let s: Vec<_> = input.split('|').map(str::trim).collect();
    ensure!(
        s.len() == 4 && s.iter().all(|x| clean(x) && x.len() <= 180 && !secret(x)),
        "Folosește resursă | risc la granița de încredere | măsură | responsabil"
    );
    Ok(Risk {
        asset: s[0].into(),
        boundary: s[1].into(),
        measure: s[2].into(),
        owner: s[3].into(),
    })
}
fn graph(
    root: &Path,
    paths: &[String],
    notes: &[Decision],
    risks: &[Risk],
    stop: &AtomicBool,
) -> Result<String> {
    let mut files = paths
        .iter()
        .filter(|p| p.starts_with("src/") && p.ends_with(".rs"))
        .collect::<Vec<_>>();
    files.sort();
    files.dedup();
    ensure!(
        !files.is_empty() && files.len() <= 512,
        "Sunt necesare între 1 și 512 surse Rust în src/"
    );
    let mut output=String::from("# Structura proiectului Rust\n\nFișiere salvate. Legăturile provin din declarații mod externe și importuri use crate. Macrocomenzile și atributele cfg nu sunt evaluate.\n\n");
    let mut edges = BTreeSet::new();
    let mut size = 0;
    let mut nodes = String::new();
    for (i, name) in files.iter().enumerate() {
        running(stop)?;
        let raw = limited(root, name, 1_000_000, false)?;
        size += raw.len();
        ensure!(size <= 8 * 1024 * 1024, "Surse peste 8 MiB");
        let tree = syn::parse_file(std::str::from_utf8(&raw)?)
            .map_err(|_| anyhow::anyhow!("Sintaxă Rust neacceptată în {}", label(name)))?;
        writeln!(output, "- {} · {}", label(name), sha(&raw))?;
        writeln!(nodes, "  n{i}[\"{}\"]", label(name))?;
        let rel = Path::new(name);
        let mut base = rel.parent().context("Director invalid")?.to_owned();
        if !matches!(
            rel.file_name().and_then(|v| v.to_str()),
            Some("lib.rs" | "main.rs" | "mod.rs")
        ) {
            base.push(rel.file_stem().context("Modul invalid")?)
        }
        for item in tree.items {
            let (to, kind) = match item {
                syn::Item::Mod(m) if m.content.is_none() => (base.join(m.ident.to_string()), "mod"),
                syn::Item::Use(u) => {
                    if let syn::UseTree::Path(a) = u.tree {
                        if a.ident != "crate" {
                            continue;
                        }
                        let n = match *a.tree {
                            syn::UseTree::Path(x) => x.ident,
                            syn::UseTree::Name(x) => x.ident,
                            _ => continue,
                        };
                        (Path::new("src").join(n.to_string()), "use")
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            for p in [to.with_extension("rs"), to.join("mod.rs")] {
                if let Some(j) = files.iter().position(|v| Path::new(v) == p) {
                    if i != j {
                        edges.insert((i, j, kind));
                    }
                    break;
                }
            }
        }
    }
    ensure!(edges.len() <= 4096, "Prea multe relații între module");
    output.push_str("\n~~~mermaid\nflowchart TD\n");
    output.push_str(&nodes);
    for (i, j, k) in edges {
        writeln!(output, "  n{i} -->|{k}| n{j}")?
    }
    output.push_str("~~~\n\n## Decizii de arhitectură\n\n");
    if notes.is_empty() {
        output.push_str(
            "Nicio decizie înregistrată. Adaugă o decizie în Note și regenerează raportul.\n",
        )
    }
    for d in notes {
        if let Some((stamp, body)) = d.versions.last() {
            ensure!(
                !secret(body) && !secret(&d.name),
                "Revizuiește datele sensibile din decizii"
            );
            writeln!(
                output,
                "- {} · v{} · {} · {} · SHA-256 {}",
                label(&d.name),
                d.versions.len(),
                stamp,
                label(body),
                sha(body)
            )?
        }
    }
    output.push_str(
        "\n## Riscuri și măsuri\n\n| Resursă | Risc | Măsură | Responsabil |\n|---|---|---|---|\n",
    );
    for r in risks {
        writeln!(
            output,
            "| {} | {} | {} | {} |",
            label(&r.asset),
            label(&r.boundary),
            label(&r.measure),
            label(&r.owner)
        )?
    }
    Ok(output)
}

pub struct Work {
    rx: Receiver<Result<(String, String, bool)>>,
    cancel: Arc<AtomicBool>,
}
impl Work {
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Release)
    }
}
impl App {
    pub fn studio_start(&mut self, kind: &str, owner: &str) -> Result<()> {
        ensure!(self.studio.is_none(), "Se generează deja un raport");
        let root = self.root.clone();
        let kind = kind.to_owned();
        let owner = owner.to_owned();
        let notes = self.state.decisions.clone();
        let risks = self.state.risks.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("argus-raport".into())
            .stack_size(12 * 1024 * 1024)
            .spawn(move || {
                let result = (|| -> Result<_> {
                    let (file, body) = match kind.as_str() {
                        "ci" => (CI, ci_report(&root, &stop)?),
                        "audit" => (AUDIT, audit(&root, &owner, &stop)?),
                        "graph" | "verify" => {
                            (ARC, graph(&root, &list(&root), &notes, &risks, &stop)?)
                        }
                        _ => bail!("Raport necunoscut"),
                    };
                    running(&stop)?;
                    ensure!(body.len() <= 1_500_000, "Raport prea mare");
                    Ok((file.to_owned(), body, kind == "verify"))
                })();
                let _ = tx.send(result);
            })?;
        self.studio = Some(Work { rx, cancel });
        self.notice = "Analizez fișierele salvate…".into();
        Ok(())
    }
    pub fn studio_tick(&mut self) -> Result<bool> {
        let Some(job) = self.studio.as_ref() else {
            return Ok(false);
        };
        if self.query.is_some() || self.pending.is_some() {
            return Ok(false);
        }
        let packet = match job.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            Err(mpsc::TryRecvError::Disconnected) => {
                Err(anyhow::anyhow!("Analiza locală s-a întrerupt"))
            }
            Ok(p) => p,
        };
        let stopped = job.cancel.load(Ordering::Acquire);
        self.studio = None;
        if stopped {
            return Ok(true);
        }
        let (path, body, verify) = packet?;
        let before = disk(&safe(&self.root, &path)?)?;
        let digest = sha(&body);
        let same = before.as_deref() == Some(body.as_str());
        log(&self.home, "studio", &format!("{path}:{digest}"))?;
        self.show_dock = true;
        if verify || same {
            let state = if same {
                "identic"
            } else if before.is_none() {
                "lipsește de pe disc"
            } else {
                "diferă față de fișierele sau notele curente"
            };
            self.report(&format!("{path} · {state}\nSHA-256 calculat · {digest}"));
        } else {
            self.report(&format!("Analiză locală · {path}\nSHA-256 · {digest}\nVerifică raportul înainte de salvare."));
            self.pending = Some(Pending {
                title: format!("Raport local · {path}"),
                changes: vec![Change {
                    path,
                    before,
                    after: Some(body),
                }],
                top: 0,
            });
        }
        Ok(true)
    }
    pub fn add_risk(&mut self, text: &str) -> Result<()> {
        let r = risk(text)?;
        if let Some(old) = self
            .state
            .risks
            .iter_mut()
            .find(|x| x.asset == r.asset && x.boundary == r.boundary)
        {
            *old = r
        } else {
            ensure!(
                self.state.risks.len() < 128,
                "Cel mult 128 de riscuri per proiect"
            );
            self.state.risks.push(r)
        }
        self.persist()?;
        self.notice = "Registrul de riscuri a fost actualizat".into();
        Ok(())
    }
    pub fn cards(&mut self) -> Result<()> {
        let items = skills(&self.root)?;
        self.menu("Fișe locale · adaugă în ciornă pentru verificare", items);
        Ok(())
    }
    pub fn use_card(&mut self, s: &str) -> Result<()> {
        let (id, hash) = s.split_once(':').context("Fișă indisponibilă")?;
        let text = invoke(&self.root, id, hash)?;
        ensure!(
            self.state.active().draft.len() + text.len() <= 64 * 1024,
            "Ciornă prea mare"
        );
        log(&self.home, "skill-draft", &text)?;
        self.state.active_mut().draft.push_str(&text);
        self.action("focus")?;
        self.notice = "Fișă adăugată în ciornă · verifică textul înainte de trimitere".into();
        self.persist()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ci_dag() {
        let valid="jobs:\n  a: {runs-on: linux, steps: [{run: first}]}\n  b: {needs: a, runs-on: linux, steps: [{run: second}]}";
        assert!(workflow(valid).is_ok());
        assert!(workflow(&valid.replace("needs: a", "needs: b")).is_err());
        assert!(workflow(&valid.replace("needs: a", "needs: c")).is_err());
        assert!(workflow(&valid.replace("run: first", "run: first, uses: other")).is_err());
    }
    #[test]
    fn bounded_card() {
        let bytes = b"---\nname: ABC\nversion: '1'\ndescription: Check\n---\nbody";
        let (m, k) = card(bytes).unwrap();
        assert_eq!(m.name, "ABC");
        assert_eq!(&bytes[k..], b"body");
        assert!(card(&bytes[..k - 3]).is_err());
        assert!(!slug("../test"));
        assert!(!slug("a:b"));
    }
    #[test]
    fn risks_validate() {
        assert!(risk("date | export | acord | echipa").is_ok());
        assert!(risk("date | | acord | echipa").is_err())
    }
}
