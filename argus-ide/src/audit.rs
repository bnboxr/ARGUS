//! A chain of local events. Every line holds the digest of the line before it,
//! and the end is kept apart, so an edited, removed or shortened history shows.
//! This proves consistency, not identity: a program with the same rights could
//! write the whole chain again.
use super::*;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::LazyLock;
fn last_line(file: &mut fs::File) -> Result<String> {
    let len = file.metadata()?.len();
    let from = len.saturating_sub(8192);
    file.seek(SeekFrom::Start(from))?;
    let mut tail = vec![];
    file.take(8192).read_to_end(&mut tail)?;
    let text = String::from_utf8_lossy(&tail);
    Ok(text.trim_end().rsplit('\n').next().unwrap_or("").to_owned())
}
/// Who acts, for which request and by which permission.
#[derive(Clone)]
pub struct Scene {
    pub actor: String,
    /// The request that everything in this scene serves.
    pub trace: String,
    pub rule: String,
}
thread_local! {
    static SCENE: RefCell<Scene> = RefCell::new(Scene { actor: "utilizator".into(), trace: String::new(), rule: "acțiune directă".into() });
}
/// One run of the program.
static SESSION: LazyLock<String> = LazyLock::new(|| unique().chars().take(12).collect());
/// Texts older than this are removed. Their digests stay in the chain.
const KEEP: u64 = 90 * 24 * 3600;
const TEXTS: u64 = 8_000_000;
/// Runs `work` as somebody else, then returns to the earlier scene.
pub fn during<T>(actor: &str, trace: &str, rule: &str, work: impl FnOnce() -> T) -> T {
    let next = SCENE.with_borrow(|s| Scene {
        actor: actor.into(),
        trace: if trace.is_empty() { s.trace.clone() } else { trace.into() },
        rule: rule.into(),
    });
    let before = SCENE.replace(next);
    let out = work();
    SCENE.set(before);
    out
}
pub fn log(home: &Path, action: &str, subject: &str) -> Result<()> {
    write(home, action, subject, "", None)
}
/// An event with a readable explanation, for the question "why".
pub fn tell(home: &Path, action: &str, subject: &str, text: &str) -> Result<()> {
    write(home, action, subject, text, None)
}
/// An event that changed files, with the digest of the state on both sides.
pub fn changed(home: &Path, action: &str, id: &str, changes: &[Change]) -> Result<()> {
    let state = |after: bool| {
        let mut all = changes.iter().map(|c| format!("{}\0{}", c.path, if after { &c.after } else { &c.before }.as_ref().map(sha).unwrap_or_default())).collect::<Vec<_>>();
        all.sort();
        sha(all.join("\n"))
    };
    let names = changes.iter().map(|c| c.path.as_str()).collect::<Vec<_>>().join(", ");
    write(home, action, id, &names, Some((state(false), state(true))))
}
fn write(home: &Path, action: &str, subject: &str, text: &str, sides: Option<(String, String)>) -> Result<()> {
    let mut file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(home.join("events.jsonl"))?;
    // Two windows or a job thread may write at once.
    ensure!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } == 0, "Jurnalul este blocat");
    let before = last_line(&mut file)?;
    let n = serde_json::from_str::<Value>(&before).ok().and_then(|v| v["n"].as_u64()).unwrap_or(0) + 1;
    let scene = SCENE.with_borrow(Clone::clone);
    let mut line = json!({
        "n": n, "time": now(), "action": action, "subject_sha256": sha(subject),
        "session": *SESSION, "actor": scene.actor, "trace": scene.trace, "policy": scene.rule,
        "prev": if before.is_empty() { String::new() } else { sha(&before) },
    });
    if let Some((a, b)) = sides {
        line["before_sha256"] = a.into();
        line["after_sha256"] = b.into();
    }
    if !text.is_empty() {
        // Secrets never reach the readable part.
        let text = if forge_dataset::secret(&Value::String(text.into())) { "[text ascuns: poate conține un secret]".to_owned() } else { text.chars().take(1200).collect() };
        line["text_sha256"] = sha(&text).into();
        let path = home.join("events-text.jsonl");
        let mut f = fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&path)?;
        writeln!(f, "{}", json!({"n": n, "time": now(), "text": text}))?;
        if f.metadata()?.len() > TEXTS {
            trim(home, now().saturating_sub(KEEP))?;
        }
    }
    let line = line.to_string();
    writeln!(file, "{line}")?;
    file.sync_data()?;
    fs::write(home.join("events.head"), format!("{n} {}\n", sha(&line)))?;
    Ok(())
}
/// Removes readable texts from before `limit`, and the older half when the file
/// is still too large.
pub fn trim(home: &Path, limit: u64) -> Result<()> {
    let path = home.join("events-text.jsonl");
    let text = fs::read_to_string(&path).unwrap_or_default();
    let mut keep = text.lines().filter(|l| serde_json::from_str::<Value>(l).is_ok_and(|v| v["time"].as_u64() >= Some(limit))).collect::<Vec<_>>();
    if keep.iter().map(|l| l.len() as u64 + 1).sum::<u64>() > TEXTS {
        keep.drain(..keep.len() / 2);
    }
    let mut out = keep.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    atomic(&path, out.as_bytes())
}
pub struct Event {
    pub n: u64,
    pub time: u64,
    pub action: String,
    pub actor: String,
    pub trace: String,
    pub rule: String,
    pub session: String,
    pub sides: Option<(String, String)>,
    /// `None` when the text was never kept or has been deleted.
    pub text: Option<String>,
}
pub fn events(home: &Path) -> Result<Vec<Event>> {
    let mut texts = std::collections::HashMap::new();
    for l in fs::read_to_string(home.join("events-text.jsonl")).unwrap_or_default().lines() {
        if let Ok(v) = serde_json::from_str::<Value>(l) {
            texts.insert(v["n"].as_u64().unwrap_or(0), v["text"].as_str().unwrap_or("").to_owned());
        }
    }
    let raw = fs::read_to_string(home.join("events.jsonl")).context("Nu există încă evenimente")?;
    Ok(raw
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .map(|v| {
            let s = |k: &str| v[k].as_str().unwrap_or("").to_owned();
            let n = v["n"].as_u64().unwrap_or(0);
            // A text that no longer matches its digest is not shown.
            let text = texts.remove(&n).filter(|t| sha(t) == s("text_sha256"));
            let sides = Some((s("before_sha256"), s("after_sha256"))).filter(|x| !x.1.is_empty());
            Event { n, time: v["time"].as_u64().unwrap_or(0), action: s("action"), actor: s("actor"), trace: s("trace"), rule: s("policy"), session: s("session"), sides, text }
        })
        .collect())
}
/// What led to an event: the request, the instructions, the permission, the
/// tools and the result, in the order in which they were written.
pub fn why(home: &Path, n: u64) -> Result<String> {
    let all = events(home)?;
    let e = all.iter().find(|e| e.n == n).context("Evenimentul nu există")?;
    let mut out = format!(
        "DE CE · evenimentul {n}\n{} · {}\nCine · {}\nCu ce permisiune · {}\n",
        utc(e.time),
        name(&e.action),
        if e.actor.is_empty() { "necunoscut (scris de o versiune mai veche)" } else { &e.actor },
        if e.rule.is_empty() { "neînregistrată" } else { &e.rule }
    );
    if e.trace.is_empty() {
        out += "Cererea de la care a pornit · nelegat de o cerere\n";
        return Ok(out);
    }
    let same = all.iter().filter(|x| x.trace == e.trace).collect::<Vec<_>>();
    out += &format!("Cererea · {}\n\nCE S-A ÎNTÂMPLAT, ÎN ORDINE\n", e.trace);
    let from = same.iter().position(|x| x.n == n).unwrap_or(0);
    let shown = same.iter().enumerate().filter(|(i, _)| *i < 3 || i.abs_diff(from) <= 25 || *i + 3 >= same.len());
    let mut last = 0;
    for (i, x) in shown {
        if i > last + 1 {
            out += &format!("   … încă {} evenimente …\n", i - last - 1);
        }
        last = i;
        out += &format!("{} {} · {} · {} · {}", if x.n == n { "▶" } else { " " }, x.n, utc(x.time), x.actor, name(&x.action));
        if let Some(t) = &x.text {
            out += &format!(" · {}", t.replace('\n', " ⏎ "));
        }
        if let Some((a, b)) = &x.sides {
            out += &format!(" · fișiere {} → {}", &a[..12.min(a.len())], &b[..12.min(b.len())]);
        }
        out += "\n";
    }
    let missing = same.iter().filter(|x| x.text.is_none()).count();
    out += "\nRaportul arată numai ce a fost înregistrat atunci. Nu ghicește motivele unui model.";
    if missing > 0 {
        out += &format!(" {missing} evenimente nu au text, pentru că nu a fost păstrat sau l-ai șters.");
    }
    Ok(out)
}
pub fn utc(ts: u64) -> String {
    let secs = ts as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::gmtime_r(&secs, &mut tm) }.is_null() {
        return format!("{ts} UTC");
    }
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}
/// The name of an event in the interface.
pub fn name(action: &str) -> &str {
    match action {
        "queue" => "cerere primită",
        "start" => "cerere începută",
        "goal" => "obiectiv primit",
        "instructions" => "instrucțiuni folosite",
        "team" => "pas al echipei",
        "tool-proposed" => "unealtă cerută",
        "tool-approved" => "unealtă aprobată",
        "tool-denied" => "unealtă refuzată",
        "tool-result" => "rezultatul uneltei",
        "tool-failed" => "unealta nu a reușit",
        "approval" => "modificări aplicate",
        "reject" => "modificări refuzate",
        "save" => "fișiere salvate",
        "git-commit" => "commit creat",
        "git-aside" => "propunere pusă pe altă ramură",
        "command" => "comandă pornită",
        "rules" => "reguli schimbate",
        "night-goal" => "obiectiv de noapte încheiat",
        other => other,
    }
}
pub fn verify(home: &Path) -> Result<String> {
    let path = home.join("events.jsonl");
    ensure!(path.is_file(), "Nu există încă evenimente");
    let mut before = String::new();
    let (mut linked, mut old, mut wrong) = (0u64, 0u64, vec![]);
    let mut n = 0;
    for (i, line) in BufReader::new(fs::File::open(&path)?).lines().enumerate() {
        let line = line?;
        let v: serde_json::Value = serde_json::from_str(&line).unwrap_or_default();
        match v["prev"].as_str() {
            Some(prev) => {
                let expected = if before.is_empty() { String::new() } else { sha(&before) };
                if prev != expected || (linked > 0 && v["n"].as_u64() != Some(n + 1)) {
                    wrong.push(i + 1);
                }
                n = v["n"].as_u64().unwrap_or(0);
                linked += 1;
            }
            // Versions before 9.4 wrote events without links.
            None if linked == 0 && v["action"].is_string() => old += 1,
            None => wrong.push(i + 1),
        }
        before = line;
    }
    let head = fs::read_to_string(home.join("events.head")).unwrap_or_default();
    if linked > 0 && head.trim() != format!("{n} {}", sha(&before)) {
        wrong.push(usize::try_from(old + linked)?);
    }
    wrong.dedup();
    ensure!(
        wrong.is_empty(),
        "Jurnal modificat. Prima ruptură este la linia {} din {}",
        wrong[0],
        path.display()
    );
    Ok(format!("Jurnal intact · {linked} evenimente legate{}", if old > 0 { format!(" · {old} mai vechi, fără legătură") } else { String::new() }))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_action_leads_back_to_its_request() -> Result<()> {
        let home = std::env::temp_dir().join(format!("argus-de-ce-{}", unique()));
        directory(&home)?;
        let change = [Change { path: "a.rs".into(), before: None, after: Some("nou".into()) }];
        during("agent", "cerere-1", "aprobare pentru fiecare unealtă", || -> Result<()> {
            tell(&home, "goal", "x", "Repară funcția aria")?;
            tell(&home, "tool-proposed", "x", "citește a.rs")?;
            during("utilizator", "", "aprobare o dată", || changed(&home, "approval", "id", &change))?;
            tell(&home, "tool-result", "x", &format!("api_key={}", "abcdef123456"))
        })?;
        log(&home, "save", "alt")?;
        let all = events(&home)?;
        let hit = &all[2];
        assert_eq!((hit.actor.as_str(), hit.trace.as_str(), hit.rule.as_str()), ("utilizator", "cerere-1", "aprobare o dată"));
        assert!(hit.sides.as_ref().is_some_and(|s| s.0 != s.1) && !hit.session.is_empty());
        assert_eq!((all[4].actor.as_str(), all[4].trace.as_str()), ("utilizator", ""));
        let text = why(&home, 3)?;
        assert!(text.contains("Repară funcția aria") && text.contains("citește a.rs") && text.contains("▶ 3"), "{text}");
        assert!(!text.contains("abcdef123456") && !fs::read_to_string(home.join("events-text.jsonl"))?.contains("abcdef123456"));
        // A text can be deleted without breaking the chain, but not replaced.
        let path = home.join("events-text.jsonl");
        fs::write(&path, fs::read_to_string(&path)?.replace("Repară", "Strică"))?;
        assert!(!why(&home, 3)?.contains("Strică"));
        trim(&home, now() + 10)?;
        assert!(!why(&home, 3)?.contains("citește"));
        verify(&home)?;
        fs::remove_dir_all(home)?;
        Ok(())
    }
    #[test]
    fn edits_removals_and_truncation_are_found() -> Result<()> {
        let home = std::env::temp_dir().join(format!("argus-audit-{}", unique()));
        directory(&home)?;
        let path = home.join("events.jsonl");
        fs::write(&path, "{\"time\":1,\"action\":\"vechi\",\"subject_sha256\":\"x\"}\n")?;
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| (0..5).for_each(|i| log(&home, "test", &i.to_string()).unwrap()));
            }
        });
        assert!(verify(&home)?.contains("20 evenimente legate · 1 mai"));
        let good = fs::read_to_string(&path)?;
        let lines = good.lines().collect::<Vec<_>>();
        let mut removed = lines.clone();
        removed.remove(7);
        for bad in [good.replacen("test", "alt", 1), removed.join("\n") + "\n", lines[..15].join("\n") + "\n"] {
            fs::write(&path, bad)?;
            assert!(verify(&home).is_err());
        }
        fs::write(&path, good)?;
        verify(&home)?;
        fs::remove_dir_all(home)?;
        Ok(())
    }
}
