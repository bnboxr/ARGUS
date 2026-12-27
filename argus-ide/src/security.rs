//! Security check of the open project, made on this computer: forgotten
//! secrets, risky code and dependencies with known problems. The list of known
//! problems comes from osv.dev and is downloaded only when the owner asks;
//! afterwards the check works without a network and sends nothing.
use super::*;
use regex::Regex;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::mpsc::{channel, Receiver};
use std::sync::OnceLock;
type Hit = (String, usize, String);
const SOURCE: &str = "https://storage.googleapis.com/osv-vulnerabilities";
const MARKS: [(&str, &str, u64); 3] = [("crates.io", "Rust", 64), ("PyPI", "Python", 256), ("npm", "JavaScript", 1024)];
pub enum News {
    Note(String),
    Done(Vec<Hit>, String),
    Failed(String),
}
/// Extensions, what to look for, and why it matters.
fn rules() -> &'static Vec<(&'static [&'static str], Regex, &'static str)> {
    static RULES: OnceLock<Vec<(&[&str], Regex, &str)>> = OnceLock::new();
    RULES.get_or_init(|| {
        const PY: &[&str] = &["py"];
        const JS: &[&str] = &["js", "ts", "jsx", "tsx", "mjs", "cjs", "vue", "svelte", "html"];
        const C: &[&str] = &["c", "cc", "cpp", "cxx", "h", "hpp"];
        const RS: &[&str] = &["rs"];
        const SH: &[&str] = &["sh", "bash", "zsh"];
        const ALL: &[&str] = &["py", "js", "ts", "jsx", "tsx", "mjs", "cjs", "rs", "go", "java", "kt", "rb", "php", "c", "cpp", "cs", "swift", "dart"];
        [
            (PY, r"(?:^|[^\w.])(?:eval|exec)\s*\(", "execută text ca program"),
            (PY, r"\bpickle\.loads?\s*\(|\bmarshal\.loads?\s*\(", "deserializarea poate executa cod"),
            (PY, r"\byaml\.load\s*\((?:[^)]*\)?)$", "folosește yaml.safe_load"),
            (PY, r"shell\s*=\s*True|\bos\.system\s*\(", "comandă prin shell, sensibilă la injectare"),
            (PY, r"verify\s*=\s*False", "verificarea certificatului este oprită"),
            (PY, r"\bdebug\s*=\s*True", "mod de depanare activ, periculos pe un server public"),
            (JS, r"(?:^|[^\w.])eval\s*\(|new\s+Function\s*\(", "execută text ca program"),
            (JS, r"\.(?:innerHTML|outerHTML)\s*\+?=|dangerouslySetInnerHTML|document\.write\s*\(", "HTML nefiltrat, risc de XSS"),
            (JS, r"\bexec(?:Sync)?\s*\(\s*(?:`[^`]*\$\{|[^)]*\+)", "comandă compusă din text, sensibilă la injectare"),
            (JS, r"rejectUnauthorized\s*:\s*false", "verificarea certificatului este oprită"),
            (C, r"\b(?:gets|strcpy|strcat|sprintf|vsprintf)\s*\(", "poate depăși memoria alocată"),
            (C, r"\b(?:system|popen)\s*\(", "comandă prin shell"),
            (RS, r#"\.arg\(\s*"-c"\s*\)[^;]*format!"#, "comandă compusă din text, sensibilă la injectare"),
            (RS, r"danger_accept_invalid_certs\s*\(\s*true", "verificarea certificatului este oprită"),
            (SH, r"curl[^|]*\|\s*(?:sudo\s+)?(?:ba|z)?sh\b", "execută un script descărcat, fără verificare"),
            (SH, r"chmod\s+(?:-R\s+)?777", "oricine poate modifica fișierul"),
            (ALL, r#"(?i)["'`]\s*(?:select|insert\s+into|update|delete\s+from)\s[^"'`]*["'`]\s*(?:\+|%|\.format)|(?i)f["'](?:select|insert\s+into|update|delete\s+from)\s[^"']*\{"#, "interogare SQL compusă din text"),
            (ALL, r"(?i)\b(?:md5|sha1)\s*\(|\bhashlib\.(?:md5|sha1)\b", "amprentă slabă, nepotrivită pentru parole sau semnături"),
        ]
        .into_iter()
        .map(|(e, r, why)| (e, Regex::new(r).unwrap(), why))
        .collect()
    })
}
fn commented(line: &str) -> bool {
    let l = line.trim_start();
    ["//", "#", "*", "/*", "<!--"].iter().any(|c| l.starts_with(c))
}
/// Secrets are named by place. Their text is never shown.
fn scan_text(name: &str, text: &str, out: &mut Vec<Hit>) {
    let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
    for (i, line) in text.lines().enumerate() {
        if line.len() > 4000 {
            continue;
        }
        if forge_dataset::secret(&Value::String(line.into())) && !sample(line) {
            out.push((name.into(), i, "SECRET · pare o cheie sau o parolă. Mut-o în afara proiectului și schimb-o".into()));
        }
        if !commented(line) {
            for (ends, rule, why) in rules() {
                if ends.contains(&end.as_str()) && rule.is_match(line) {
                    out.push((name.into(), i, format!("RISC · {why}")));
                }
            }
        }
    }
}
/// A value read at run time, or an obvious placeholder, is not a secret.
fn sample(line: &str) -> bool {
    let l = line.to_lowercase();
    if l.contains("-----begin") {
        return false;
    }
    let value = l.rsplit([':', '=']).next().unwrap_or("").trim().trim_matches(['"', '\'', ',', ';', ' ']);
    ["env", "getenv", "example", "exemplu", "xxxx", "your", "<", "${", "input(", "config", "args", "changeme", "(", "[", "self.", "none", "null"].iter().any(|s| value.contains(s))
        || value.bytes().all(|b| matches!(b, b'*' | b'.' | b'x' | b'-'))
}
#[derive(PartialEq, Eq, Debug, Clone)]
struct Package {
    kind: &'static str,
    name: String,
    version: String,
    file: String,
    row: usize,
}
fn row(text: &str, name: &str, version: &str) -> usize {
    let lines = text.lines().collect::<Vec<_>>();
    let named = |l: &str| l.contains(&format!("\"{name}\"")) || l.contains(&format!("/{name}\"")) || l.to_lowercase().starts_with(&name.to_lowercase());
    (0..lines.len())
        .find(|&i| named(lines[i]) && lines[i..(i + 3).min(lines.len())].iter().any(|l| l.contains(version)))
        .unwrap_or(0)
}
fn packages(name: &str, text: &str) -> Result<Vec<Package>> {
    let mut out = vec![];
    let mut add = |kind, n: &str, v: &str| {
        out.push(Package { kind, name: n.into(), version: v.into(), file: name.into(), row: row(text, n, v) });
    };
    match name.rsplit('/').next().unwrap_or("") {
        "Cargo.lock" | "poetry.lock" | "uv.lock" => {
            let kind = if name.ends_with("Cargo.lock") { "crates.io" } else { "PyPI" };
            let doc: toml::Value = toml::from_str(text)?;
            for p in doc.get("package").and_then(|p| p.as_array()).into_iter().flatten() {
                // Packages of the project itself have no source.
                if kind == "crates.io" && p.get("source").is_none() {
                    continue;
                }
                if let (Some(n), Some(v)) = (p.get("name").and_then(|v| v.as_str()), p.get("version").and_then(|v| v.as_str())) {
                    add(kind, n, v);
                }
            }
        }
        "package-lock.json" => {
            let doc: Value = serde_json::from_str(text)?;
            for (path, p) in doc["packages"].as_object().into_iter().flatten() {
                if let (Some((_, n)), Some(v)) = (path.rsplit_once("node_modules/"), p["version"].as_str()) {
                    add("npm", p["name"].as_str().unwrap_or(n), v);
                }
            }
            for (n, p) in doc["dependencies"].as_object().into_iter().flatten().filter(|_| doc["packages"].is_null()) {
                if let Some(v) = p["version"].as_str() {
                    add("npm", n, v);
                }
            }
        }
        n if n.starts_with("requirements") && n.ends_with(".txt") => {
            for line in text.lines() {
                let l = line.split(['#', ';']).next().unwrap_or("");
                if let Some((n, v)) = l.split_once("==") {
                    let n = n.split('[').next().unwrap_or("").trim();
                    add("PyPI", n, v.split([',', ' ', '\\']).next().unwrap_or("").trim());
                }
            }
        }
        _ => {}
    }
    Ok(out)
}
/// Python treats upper case, dots, dashes and underscores in names alike.
fn plain(kind: &str, name: &str) -> String {
    if kind != "PyPI" {
        return name.into();
    }
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        let c = if matches!(c, '_' | '.') { '-' } else { c };
        if c != '-' || !out.ends_with('-') {
            out.push(c)
        }
    }
    out
}
fn compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let split = |s: &str| {
        let s = s.trim_start_matches('v').split('+').next().unwrap_or("").to_owned();
        let (n, pre) = s.split_once('-').map_or((s.clone(), None), |(n, p)| (n.into(), Some(p.to_owned())));
        (n.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>(), pre)
    };
    let ((x, p), (y, q)) = (split(a), split(b));
    for i in 0..x.len().max(y.len()) {
        let o = x.get(i).unwrap_or(&0).cmp(y.get(i).unwrap_or(&0));
        if o != Equal {
            return o;
        }
    }
    match (p, q) {
        (None, None) => Equal,
        (None, _) => Greater,
        (_, None) => Less,
        (Some(p), Some(q)) => {
            let (p, q) = (p.split('.').collect::<Vec<_>>(), q.split('.').collect::<Vec<_>>());
            for (a, b) in p.iter().zip(&q) {
                let o = match (a.parse::<u64>(), b.parse::<u64>()) {
                    (Ok(a), Ok(b)) => a.cmp(&b),
                    (Ok(_), _) => Less,
                    (_, Ok(_)) => Greater,
                    _ => a.cmp(b),
                };
                if o != Equal {
                    return o;
                }
            }
            p.len().cmp(&q.len())
        }
    }
}
/// Whether an entry of the list covers this version, and where it is repaired.
fn affected(entry: &Value, version: &str) -> Option<String> {
    use std::cmp::Ordering::*;
    let mut fixed = String::new();
    let mut hit = entry["versions"].as_array().is_some_and(|l| l.iter().any(|v| v == version));
    for r in entry["ranges"].as_array().into_iter().flatten().filter(|r| r["type"] != "GIT") {
        let mut inside = false;
        for e in r["events"].as_array().into_iter().flatten() {
            if let Some(v) = e["introduced"].as_str() {
                if v == "0" || compare(version, v) != Less {
                    inside = true
                }
            } else if let Some(v) = e["fixed"].as_str() {
                if compare(version, v) != Less {
                    inside = false
                } else if fixed.is_empty() {
                    fixed = v.into()
                }
            } else if let Some(v) = e["last_affected"].as_str() {
                if compare(version, v) == Greater {
                    inside = false
                }
            }
        }
        hit |= inside;
    }
    hit.then_some(fixed)
}
fn database(base: &Path) -> Result<rusqlite::Connection> {
    directory(base)?;
    let c = rusqlite::Connection::open(base.join("vulnerabilitati.sqlite3"))?;
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS known(kind TEXT,name TEXT,id TEXT,summary TEXT,entry TEXT);
        CREATE INDEX IF NOT EXISTS byname ON known(kind,name);
        CREATE TABLE IF NOT EXISTS fetched(kind TEXT PRIMARY KEY,time INTEGER,entries INTEGER);",
    )?;
    Ok(c)
}
/// Every file of a zip archive, one at a time.
/// Every file of an archive, with its name. The checksum of each is verified.
pub(crate) fn unzip(file: &mut (impl Read + Seek), mut each: impl FnMut(&str, &[u8]) -> Result<()>) -> Result<()> {
    let size = file.seek(SeekFrom::End(0))?;
    let from = size.saturating_sub(66_000);
    file.seek(SeekFrom::Start(from))?;
    let mut tail = vec![];
    file.read_to_end(&mut tail)?;
    let at = tail.windows(4).rposition(|w| w == b"PK\x05\x06").context("Arhivă incompletă")?;
    let n4 = |b: &[u8], i: usize| -> Result<u64> { Ok(u32::from_le_bytes(b.get(i..i + 4).context("Arhivă incompletă")?.try_into()?) as u64) };
    let n2 = |b: &[u8], i: usize| -> Result<usize> { Ok(u16::from_le_bytes(b.get(i..i + 2).context("Arhivă incompletă")?.try_into()?) as usize) };
    let (mut length, mut start) = (n4(&tail, at + 12)?, n4(&tail, at + 16)?);
    if n2(&tail, at + 10)? == 0xffff || start == 0xffff_ffff {
        // Archives with very many files keep their numbers in a second record.
        let z = tail.windows(4).rposition(|w| w == b"PK\x06\x06").context("Arhivă incompletă")?;
        let n8 = |i: usize| -> Result<u64> { Ok(u64::from_le_bytes(tail.get(i..i + 8).context("Arhivă incompletă")?.try_into()?)) };
        (length, start) = (n8(z + 40)?, n8(z + 48)?);
    }
    ensure!(start.checked_add(length).is_some_and(|e| e <= size), "Arhivă incompletă");
    let mut list = vec![0; usize::try_from(length)?];
    file.seek(SeekFrom::Start(start))?;
    file.read_exact(&mut list)?;
    let mut i = 0;
    while i + 46 <= list.len() {
        ensure!(&list[i..i + 4] == b"PK\x01\x02", "Arhivă deteriorată");
        let (method, packed, real, offset) = (n2(&list, i + 10)?, n4(&list, i + 20)?, n4(&list, i + 24)?, n4(&list, i + 42)?);
        let (sum, long) = (n4(&list, i + 16)?, n2(&list, i + 28)?);
        let name = String::from_utf8_lossy(list.get(i + 46..i + 46 + long).context("Arhivă incompletă")?).into_owned();
        i += 46 + n2(&list, i + 28)? + n2(&list, i + 30)? + n2(&list, i + 32)?;
        if real == 0 || real > 20_000_000 || packed > 20_000_000 {
            continue;
        }
        let mut head = [0; 30];
        file.seek(SeekFrom::Start(offset))?;
        file.read_exact(&mut head)?;
        file.seek(SeekFrom::Current((n2(&head, 26)? + n2(&head, 28)?) as i64))?;
        let mut data = vec![0; packed as usize];
        file.read_exact(&mut data)?;
        if method == 8 {
            let mut plain = vec![];
            flate2::read::DeflateDecoder::new(&data[..]).take(real).read_to_end(&mut plain)?;
            data = plain;
        }
        let mut crc = flate2::Crc::new();
        crc.update(&data);
        ensure!(u64::from(crc.sum()) == sum, "Arhivă deteriorată · {name}");
        each(&name, &data)?;
    }
    Ok(())
}
fn load(base: &Path, kind: &str, file: &mut fs::File, say: &dyn Fn(String)) -> Result<u64> {
    let mut c = database(base)?;
    let t = c.transaction()?;
    t.execute("DELETE FROM known WHERE kind=?", [kind])?;
    let mut n = 0u64;
    {
        let mut put = t.prepare("INSERT INTO known VALUES(?,?,?,?,?)")?;
        unzip(file, |_, raw| {
            let v: Value = serde_json::from_slice(raw)?;
            if v["withdrawn"].is_string() {
                return Ok(());
            }
            let id = v["aliases"].as_array().and_then(|a| a.iter().filter_map(|x| x.as_str()).find(|s| s.starts_with("CVE-"))).or(v["id"].as_str()).unwrap_or("");
            let text = v["summary"].as_str().or(v["details"].as_str()).unwrap_or("").lines().next().unwrap_or("").chars().take(160).collect::<String>();
            for a in v["affected"].as_array().into_iter().flatten().filter(|a| a["package"]["ecosystem"] == kind) {
                let note = a["database_specific"]["informational"].as_str().unwrap_or("");
                let entry = serde_json::json!({"ranges": a["ranges"], "versions": a["versions"], "note": note});
                put.execute((kind, plain(kind, a["package"]["name"].as_str().unwrap_or("")), id, &text, entry.to_string()))?;
                n += 1;
                if n % 20_000 == 0 {
                    say(format!("Pregătesc lista {kind} · {n} înregistrări"));
                }
            }
            Ok(())
        })?;
    }
    ensure!(n > 0, "Lista {kind} este goală");
    t.execute("INSERT OR REPLACE INTO fetched VALUES(?,?,?)", (kind, now() as i64, n as i64))?;
    t.commit()?;
    Ok(n)
}
fn fetch(base: &Path, kind: &str, limit: u64, say: &dyn Fn(String)) -> Result<u64> {
    let temp = base.join(format!(".osv-{}", unique()));
    let run = || -> Result<u64> {
        let client = reqwest::blocking::Client::builder().connect_timeout(Duration::from_secs(20)).timeout(Duration::from_secs(1800)).build()?;
        let mut r = client.get(format!("{SOURCE}/{kind}/all.zip")).send()?.error_for_status()?;
        let total = r.content_length().unwrap_or(0);
        ensure!(total <= limit * hardware::MIB, "Lista {kind} este neașteptat de mare");
        let mut file = fs::OpenOptions::new().create_new(true).read(true).write(true).open(&temp)?;
        let (mut buffer, mut done, mut told) = (vec![0; 1 << 20], 0u64, 0);
        loop {
            let n = r.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            file.write_all(&buffer[..n])?;
            done += n as u64;
            ensure!(done <= limit * hardware::MIB, "Lista {kind} este neașteptat de mare");
            if done >> 24 != told {
                told = done >> 24;
                say(format!("Descarc lista {kind} · {} din {} MB", done / 1_000_000, total / 1_000_000));
            }
        }
        load(base, kind, &mut file, say)
    };
    let result = run();
    let _ = fs::remove_file(&temp);
    result
}
/// Every fixed dependency of the project: kind, name, version and its file.
pub fn components(root: &Path) -> Result<Vec<(&'static str, String, String, String)>> {
    let mut out = vec![];
    for f in editor::list(root) {
        let end = f.rsplit('/').next().unwrap_or("");
        if !(matches!(end, "Cargo.lock" | "poetry.lock" | "uv.lock" | "package-lock.json") || end.starts_with("requirements")) {
            continue;
        }
        let text = safe(root, &f).and_then(|p| read(&p))?;
        out.extend(packages(&f, &text)?.into_iter().map(|p| (p.kind, p.name, p.version, p.file)));
    }
    Ok(out)
}
fn known(base: &Path, list: &[Package], out: &mut Vec<Hit>) -> Result<Vec<&'static str>> {
    let c = database(base)?;
    let mut find = c.prepare("SELECT id,summary,entry FROM known WHERE kind=? AND name=?")?;
    let mut missing = vec![];
    for (kind, _, _) in MARKS {
        let mine = list.iter().filter(|p| p.kind == kind).collect::<Vec<_>>();
        let have = c.query_row("SELECT count(*) FROM fetched WHERE kind=?", [kind], |r| r.get::<_, i64>(0))? > 0;
        if !mine.is_empty() && !have {
            missing.push(kind);
        }
        for p in mine {
            let mut seen = BTreeSet::new();
            let rows = find.query_map((kind, plain(kind, &p.name)), |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
            for r in rows {
                let (id, text, entry) = r?;
                let entry: Value = serde_json::from_str(&entry)?;
                let Some(fixed) = affected(&entry, &p.version) else { continue };
                if !seen.insert(id.clone()) {
                    continue;
                }
                let level = if entry["note"].as_str().is_some_and(|s| !s.is_empty()) { "DE URMĂRIT" } else { "VULNERABIL" };
                let cure = if fixed.is_empty() { "fără versiune reparată".to_owned() } else { format!("reparat în {fixed}") };
                out.push((p.file.clone(), p.row, format!("{level} · {} {} · {id} · {cure} · {text}", p.name, p.version)));
            }
        }
    }
    Ok(missing)
}
fn check(root: &Path, files: &[String], base: &Path, say: &dyn Fn(String)) -> Result<(Vec<Hit>, String)> {
    let mut out = vec![];
    let mut list = vec![];
    let mut read_files = 0;
    for (i, f) in files.iter().enumerate() {
        if i % 2000 == 1999 {
            say(format!("Verific fișierele · {i} din {}", files.len()));
        }
        let Ok(text) = safe(root, f).and_then(|p| read(&p)) else { continue };
        read_files += 1;
        match packages(f, &text) {
            Ok(mut p) if !p.is_empty() => list.append(&mut p),
            Err(e) => out.push((f.clone(), 0, format!("NECITIT · {e}"))),
            _ if out.len() < 2000 => scan_text(f, &text, &mut out),
            _ => {}
        }
    }
    // A private settings file is normal on the disk, and a leak in the history.
    let tracked = std::process::Command::new("git")
        .args(["ls-files", "--", ".env", ".env.*", "*/.env", "*.pem", "*.p12", "*/id_rsa", "id_rsa"])
        .current_dir(root)
        .stdin(std::process::Stdio::null())
        .output();
    for f in tracked.iter().flat_map(|o| std::str::from_utf8(&o.stdout).unwrap_or("").lines()) {
        if ![".example", ".sample", ".template"].iter().any(|e| f.ends_with(e)) {
            out.push((f.into(), 0, "SECRET · fișier privat urmărit de Git. Scoate-l cu git rm --cached și schimbă valorile".into()));
        }
    }
    let missing = known(base, &list, &mut out)?;
    let rank = |t: &str| ["SECRET", "VULNERABIL", "RISC", "DE URMĂRIT", "NECITIT"].iter().position(|k| t.starts_with(k)).unwrap_or(9);
    out.sort_by(|a, b| (rank(&a.2), &a.0, a.1).cmp(&(rank(&b.2), &b.0, b.1)));
    let count = |k: &str| out.iter().filter(|h| h.2.starts_with(k)).count();
    let mut text = format!(
        "Securitate · {} fișiere și {} dependențe · {} secrete, {} vulnerabilități, {} locuri riscante, {} de urmărit",
        read_files, list.len(), count("SECRET"), count("VULNERABIL"), count("RISC"), count("DE URMĂRIT")
    );
    if !missing.is_empty() {
        text += &format!(". Dependențele {} nu au fost comparate: descarcă întâi lista", missing.join(", "));
    }
    Ok((out, text + ". Lipsa unei semnalări nu dovedește că proiectul este sigur"))
}
/// The same check from a terminal. Fails when something needs repair.
pub fn command(root: &Path, get: Option<&str>) -> Result<()> {
    let base = recovery::base();
    directory(&base)?;
    let say = |s: String| eprintln!("{s}");
    if let Some(kind) = get {
        let (kind, name, limit) = MARKS.iter().find(|m| m.0.eq_ignore_ascii_case(kind)).context("Liste disponibile · crates.io, PyPI, npm")?;
        eprintln!("Lista {name} este pregătită · {} probleme cunoscute", fetch(&base, kind, *limit, &say)?);
    }
    let (hits, text) = check(root, &editor::list(root), &base, &say)?;
    for (f, n, t) in &hits {
        println!("{f}:{}: {t}", n + 1);
    }
    println!("{text}");
    ensure!(!hits.iter().any(|h| h.2.starts_with("SECRET") || h.2.starts_with("VULNERABIL")), "Proiectul are secrete sau dependențe vulnerabile");
    Ok(())
}
impl App {
    pub(crate) fn security_action(&mut self, arg: &str) -> Result<()> {
        let base = recovery::base();
        match arg {
            "" => {
                let mut items = vec![("Verifică proiectul · fără internet".to_owned(), "security:check".to_owned())];
                let c = database(&base)?;
                for (kind, name, _) in MARKS {
                    let age = c.query_row("SELECT time,entries FROM fetched WHERE kind=?", [kind], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))).ok();
                    items.push((
                        match age {
                            Some((t, n)) => format!("Actualizează lista {name} · {n} probleme cunoscute, de acum {} zile", (now() as i64 - t).max(0) / 86_400),
                            None => format!("Descarcă lista {name} de la osv.dev · {}", match kind { "npm" => "circa 230 MB", "PyPI" => "circa 40 MB", _ => "circa 5 MB" }),
                        },
                        format!("security:get:{kind}"),
                    ));
                }
                self.menu("Securitate · rămâne pe calculatorul tău", items);
            }
            _ => {
                ensure!(self.guard.is_none(), "O verificare este deja în lucru");
                let get = arg.strip_prefix("get:").and_then(|k| MARKS.iter().find(|m| m.0 == k));
                ensure!(get.is_some() || arg == "check", "Acțiune de securitate necunoscută");
                let (tx, rx) = channel();
                let (root, files) = (self.root.clone(), self.files.clone());
                directory(&base)?;
                std::thread::spawn(move || {
                    let say = |s: String| {
                        let _ = tx.send(News::Note(s));
                    };
                    let done = match get {
                        Some((kind, name, limit)) => fetch(&base, kind, *limit, &say).map(|n| (vec![], format!("Lista {name} este pregătită · {n} probleme cunoscute"))),
                        None => check(&root, &files, &base, &say),
                    };
                    let _ = tx.send(match done {
                        Ok((hits, text)) => News::Done(hits, text),
                        Err(e) => News::Failed(format!("{e:#}")),
                    });
                });
                self.guard = Some((rx, arg == "check"));
                self.report("Verificarea de securitate a pornit");
            }
        }
        Ok(())
    }
    pub(crate) fn security_poll(&mut self) {
        while let Some((rx, list)) = &self.guard {
            let list = *list;
            match rx.try_recv() {
                Ok(News::Note(s)) => self.report(&s),
                Ok(News::Done(hits, text)) => {
                    self.guard = None;
                    self.report(&text);
                    if list {
                        self.matches = hits;
                        self.console_scroll = 0;
                        self.console = "matches".into();
                        self.show_dock = true;
                    }
                }
                Ok(News::Failed(s)) => {
                    self.guard = None;
                    self.report(&format!("Securitate · {s}"));
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(_) => self.guard = None,
            }
        }
    }
}
pub type Guard = (Receiver<News>, bool);
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn archive(files: &[(&str, &str)]) -> Vec<u8> {
        let (mut out, mut list) = (vec![], vec![]);
        for (name, t) in files {
            let mut crc = flate2::Crc::new();
            crc.update(t.as_bytes());
            let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::fast());
            e.write_all(t.as_bytes()).unwrap();
            let d = e.finish().unwrap();
            let at = out.len() as u32;
            let mut fixed = vec![20u8, 0, 0, 0, 8, 0, 0, 0, 0, 0];
            fixed.extend(crc.sum().to_le_bytes());
            fixed.extend((d.len() as u32).to_le_bytes());
            fixed.extend((t.len() as u32).to_le_bytes());
            fixed.extend((name.len() as u16).to_le_bytes());
            fixed.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&fixed);
            out.extend(name.as_bytes());
            out.extend(d);
            list.extend(b"PK\x01\x02\x14\x00");
            list.extend(&fixed);
            list.extend([0; 10]);
            list.extend(at.to_le_bytes());
            list.extend(name.as_bytes());
        }
        let at = out.len() as u32;
        out.extend(&list);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((files.len() as u16).to_le_bytes());
        out.extend((list.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        out.extend([0, 0]);
        out
    }
    #[test]
    fn secrets_risks_and_known_problems() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-paza-{}", unique()));
        fs::create_dir_all(&root)?;
        let cargo = "version = 4\n\n[[package]]\nname = \"eu\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"rau\"\nversion = \"1.2.9\"\nsource = \"registry+x\"\n\n[[package]]\nname = \"bun\"\nversion = \"2.0.0\"\nsource = \"registry+x\"\n";
        let py = "import os\napi_key = \"k9f8s7d6a5s4d3\"\napi_key = os.getenv('API')\n# eval(x)\nx = eval(y)\nq = \"SELECT * FROM t WHERE id=\" + i\n";
        fs::write(root.join("Cargo.lock"), cargo)?;
        fs::write(root.join("a.py"), py)?;
        let files = ["Cargo.lock".to_owned(), "a.py".to_owned()];
        let (_, text) = check(&root, &files, &root, &|_| ())?;
        assert!(text.contains("nu au fost comparate"), "{text}");
        let entry = |name: &str, events: &str, extra: &str| format!(r#"{{"id":"RUSTSEC-1","aliases":["CVE-2026-1"],"summary":"probă"{extra},"affected":[{{"package":{{"ecosystem":"crates.io","name":"{name}"}},"ranges":[{{"type":"SEMVER","events":{events}}}]}}]}}"#);
        let one = entry("rau", r#"[{"introduced":"1.0.0"},{"fixed":"1.2.10"}]"#, "");
        let two = entry("bun", r#"[{"introduced":"0"},{"fixed":"2.0.0"}]"#, "");
        let old = entry("bun", r#"[{"introduced":"0"}]"#, r#","withdrawn":"2026-01-01""#);
        fs::write(root.join("x.zip"), archive(&[("a", &one), ("b", &two), ("c", &old)]))?;
        assert_eq!(load(&root, "crates.io", &mut fs::File::open(root.join("x.zip"))?, &|_| ())?, 2);
        let (hits, text) = check(&root, &files, &root, &|_| ())?;
        let view = hits.iter().map(|h| (h.0.as_str(), h.1, h.2.split(" ·").next().unwrap())).collect::<Vec<_>>();
        assert_eq!(view, [("a.py", 1, "SECRET"), ("Cargo.lock", 7, "VULNERABIL"), ("a.py", 4, "RISC"), ("a.py", 5, "RISC")], "{hits:?}");
        assert!(hits[1].2.contains("reparat în 1.2.10") && !hits[0].2.contains("k9f8"));
        assert!(!text.contains("nu au fost"));
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    fn versions_and_lock_files() -> Result<()> {
        use std::cmp::Ordering::*;
        for (a, b, o) in [("1.2.10", "1.2.9", Greater), ("1.0.0-rc.1", "1.0.0", Less), ("1.0.0-rc.2", "1.0.0-rc.10", Less), ("1.0", "1.0.0+x", Equal)] {
            assert_eq!(compare(a, b), o, "{a} {b}");
        }
        let npm = r#"{"packages":{"":{"version":"1.0.0"},"node_modules/a":{"version":"1.1.0"},"node_modules/a/node_modules/@b/c":{"version":"2.0.0"}}}"#;
        let p = packages("web/package-lock.json", npm)?;
        assert_eq!(p.iter().map(|p| (&*p.name, &*p.version)).collect::<Vec<_>>(), [("a", "1.1.0"), ("@b/c", "2.0.0")]);
        let p = packages("requirements.txt", "Flask_Login==0.4.1 # x\nrequests>=2\n")?;
        assert_eq!((p.len(), plain("PyPI", &p[0].name)), (1, "flask-login".into()));
        Ok(())
    }
}
