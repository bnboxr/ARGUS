//! Working methods given to each agent. Built-in sheets ship inside the
//! executable. Project sheets are pinned to the exact bytes the owner chose.
//! A sheet can only narrow a proposal. It never grants files, tools or rights.
use super::*;
use crate::studio::{self as sheets, Sheet};
use std::sync::OnceLock;

pub(super) const PER_AGENT: usize = 4;
const BODY_LIMIT: usize = 12 * 1024;
const TITLE: &str = "Skill · A";

struct Route {
    id: &'static str,
    raw: &'static str,
    /// File extensions the method is written for.
    files: &'static [&'static str],
    /// Word stems without diacritics. A leading `=` asks for the exact word.
    words: &'static [&'static str],
}
macro_rules! route {
    ($id:literal, $files:expr, $words:expr) => {
        Route {
            id: $id,
            raw: include_str!(concat!("../../skills/", $id, "/SKILL.md")),
            files: &$files,
            words: &$words,
        }
    };
}
static ROUTES: [Route; 15] = [
    route!("rust-sigur", ["rs"], []),
    route!("cpp-nativ", ["c", "cc", "cpp", "h", "hh", "hpp"], []),
    route!("python-clar", ["py"], []),
    route!(
        "web-accesibil",
        ["html", "css", "js", "jsx", "ts", "tsx", "vue"],
        []
    ),
    route!("date-sql", ["sql"], ["sql", "migrar", "interogar"]),
    route!(
        "configurare-exacta",
        ["toml", "json", "yaml", "yml", "ini", "xml"],
        ["configur"]
    ),
    route!(
        "documentatie-clara",
        ["md", "txt", "rst"],
        ["document", "readme", "ghid"]
    ),
    route!("teste-utile", [], ["test"]),
    route!(
        "depanare-metodica",
        [],
        ["repar", "defect", "bug", "eroar", "erori", "depan", "debug", "=fix", "crash"]
    ),
    route!(
        "securitate",
        [],
        [
            "secur",
            "parol",
            "cript",
            "crypto",
            "auth",
            "autentific",
            "permis"
        ]
    ),
    route!(
        "performanta",
        [],
        ["perform", "optimiz", "rapid", "lent", "viteza", "memori", "cache"]
    ),
    route!(
        "refactorizare",
        [],
        ["refactor", "simplific", "curat", "restructur"]
    ),
    route!(
        "contracte-module",
        [],
        ["contract", "=api", "=abi", "integr", "modul", "protocol"]
    ),
    route!(
        "interfata-lizibila",
        [],
        [
            "=ui", "interfat", "ecran", "draw", "desen", "render", "panel", "panou", "window",
            "buton"
        ]
    ),
    route!(
        "constructie-pas-cu-pas",
        [],
        ["adaug", "constru", "implement", "creeaz"]
    ),
];
fn builtin() -> &'static [Sheet] {
    static LIST: OnceLock<Vec<Sheet>> = OnceLock::new();
    LIST.get_or_init(|| {
        ROUTES
            .iter()
            .map(|r| sheets::sheet(r.raw.as_bytes()).expect(r.id))
            .collect()
    })
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub(super) struct Choice {
    pub id: String,
    pub name: String,
    /// Empty for a built-in sheet, otherwise the SHA-256 of the chosen file.
    #[serde(default)]
    pub sha: String,
}
#[derive(Clone)]
pub(super) struct Loaded {
    pub id: String,
    pub sheet: Sheet,
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ă' | 'â' => 'a',
            'î' => 'i',
            'ș' | 'ş' => 's',
            'ț' | 'ţ' => 't',
            _ => c,
        })
        .collect::<String>()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}
fn choice(at: usize) -> Choice {
    Choice {
        id: ROUTES[at].id.into(),
        name: builtin()[at].name.clone(),
        sha: String::new(),
    }
}
/// One sheet for the language, then up to two for the work itself. The path
/// says most about the role, then the personal target, then the shared goal.
fn matching(file: &str, target: &str, goal: &str) -> Vec<Choice> {
    let ext = file.rsplit_once('.').map_or("", |x| x.1).to_lowercase();
    let mut picked = ROUTES
        .iter()
        .position(|r| r.files.contains(&&*ext))
        .into_iter()
        .collect::<Vec<_>>();
    let limit = picked.len() + 2;
    for text in [
        file.strip_suffix(&format!(".{ext}")).unwrap_or(file),
        target,
        goal,
    ] {
        let words = words(text);
        for (i, r) in ROUTES.iter().enumerate() {
            let hit = r.words.iter().any(|k| match k.strip_prefix('=') {
                Some(exact) => words.iter().any(|w| w == exact),
                None => words.iter().any(|w| w.starts_with(k)),
            });
            if hit && picked.len() < limit && !picked.contains(&i) {
                picked.push(i)
            }
        }
    }
    if picked.len() + 2 == limit {
        picked.push(ROUTES.len() - 1)
    }
    picked.into_iter().map(choice).collect()
}
pub(super) fn valid(list: &[Choice]) -> bool {
    list.len() <= PER_AGENT
        && list.iter().enumerate().all(|(i, c)| {
            sheets::slug(&c.id)
                && c.name.len() <= 90
                && (c.sha.is_empty() || c.sha.len() == 64)
                && !list[..i].iter().any(|o| o.id == c.id)
        })
}
fn load(root: &Path, c: &Choice) -> Result<Loaded> {
    let sheet = if c.sha.is_empty() {
        let at = ROUTES
            .iter()
            .position(|r| r.id == c.id)
            .with_context(|| format!("Skillul {} nu mai există. Alege altul.", c.name))?;
        builtin()[at].clone()
    } else {
        let s = sheets::project_sheet(root, &c.id)
            .with_context(|| format!("Skillul {} nu poate fi citit", c.name))?;
        ensure!(
            s.sha == c.sha,
            "Skillul {} s-a schimbat pe disc. Citește-l și alege-l din nou în Skilluri.",
            c.name
        );
        s
    };
    Ok(Loaded {
        id: c.id.clone(),
        sheet,
    })
}
/// Occurrences that start a word, so `gets(` does not match `fgets(` and
/// `eval(` does not match `model.eval(`.
fn count(text: &str, needle: &str) -> usize {
    let word = needle.starts_with(|c: char| c.is_alphanumeric());
    text.match_indices(needle)
        .filter(|(i, _)| {
            !word || !text[..*i].ends_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '.'))
        })
        .count()
}
/// A sheet may refuse constructs. Existing ones stay, new ones are rejected.
pub(super) fn guard(list: &[Loaded], old: &str, new: &str) -> Result<()> {
    for l in list {
        for f in &l.sheet.forbid {
            ensure!(
                count(new, f) <= count(old, f),
                "Skillul {} nu permite adăugarea «{f}». Rezolvă altfel.",
                l.sheet.name
            );
        }
    }
    Ok(())
}
/// Name, version and digest stay in the journal. The model gets the method.
pub(super) fn payload(list: &[Loaded]) -> serde_json::Value {
    list.iter()
        .map(|l| serde_json::json!({"id":l.id,"method":l.sheet.body,"forbid":l.sheet.forbid}))
        .collect()
}
pub(super) fn limits(list: &[Loaded]) -> serde_json::Value {
    list.iter()
        .filter(|l| !l.sheet.forbid.is_empty())
        .map(|l| serde_json::json!({"id":l.id,"forbid":l.sheet.forbid}))
        .collect()
}
/// Raised by the engine before inference, so a second attempt is cheap.
pub(super) fn no_room(e: &anyhow::Error) -> bool {
    let s = e.to_string();
    s.starts_with("Context insuficient") || s.starts_with("RAM insuficientă")
}
pub(super) fn proof(list: &[Loaded]) -> String {
    if list.is_empty() {
        return "fără skilluri".into();
    }
    list.iter()
        .map(|l| format!("{}@{}#{}", l.id, l.sheet.version, &l.sheet.sha[..12]))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Board {
    pub(super) fn skills_of(&self, i: usize) -> Vec<Choice> {
        let p = &self.people[i];
        p.skills
            .clone()
            .unwrap_or_else(|| matching(&p.file, &p.target, &self.goal))
    }
    pub(super) fn skills_loaded(&self, root: &Path, i: usize) -> Result<Vec<Loaded>> {
        let list = self
            .skills_of(i)
            .iter()
            .map(|c| load(root, c))
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            list.iter().map(|l| l.sheet.body.len()).sum::<usize>() <= BODY_LIMIT,
            "Skillurile lui A{} depășesc împreună 12 KiB. Scoate unul.",
            i + 1
        );
        Ok(list)
    }
    pub(super) fn skills_label(&self, i: usize) -> String {
        let list = self.skills_of(i);
        if list.is_empty() {
            return "Fără skilluri".into();
        }
        let names = list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
        names.join("  ·  ")
    }
    pub(super) fn skills_short(&self, i: usize) -> String {
        match &self.skills_of(i)[..] {
            [] => "Skilluri · alege".into(),
            [one] => format!("Skilluri · {}", one.name),
            [first, rest @ ..] => format!("Skilluri · {} +{}", first.name, rest.len()),
        }
    }
    pub(super) fn skills_report(&self, root: &Path, i: usize) -> String {
        let p = &self.people[i];
        let mut s = format!(
            "Skilluri A{} · {} · {}\n",
            i + 1,
            p.file,
            if p.skills.is_some() {
                "alese de tine"
            } else {
                "potrivite automat după fișier și țintă"
            }
        );
        for c in self.skills_of(i) {
            let used = p.used.get(&c.id).copied().unwrap_or(0);
            match load(root, &c) {
                Ok(l) => s.push_str(&format!(
                    "\n{} · v{} · {} · SHA-256 {}\nPași în care agentul a declarat că l-a aplicat · {used}\n{}\n{}",
                    l.sheet.name,
                    l.sheet.version,
                    if c.sha.is_empty() { "ARGUS" } else { "din proiect" },
                    l.sheet.sha,
                    l.sheet.body,
                    if l.sheet.forbid.is_empty() {
                        String::new()
                    } else {
                        format!("Refuză adăugarea · {}\n", l.sheet.forbid.join("   "))
                    }
                )),
                Err(e) => s.push_str(&format!("\n{} · {e:#}\n", c.name)),
            }
        }
        s
    }
}

/// `arg:<id>` is built in, `loc:<id>:<sha>` is a project sheet.
fn parse(arg: &str) -> Result<(&str, &str)> {
    if let Some(id) = arg.strip_prefix("arg:") {
        return Ok((id, ""));
    }
    arg.strip_prefix("loc:")
        .and_then(|s| s.split_once(':'))
        .filter(|(_, h)| h.len() == 64)
        .context("Skill invalid")
}
fn slugify(name: &str) -> String {
    let s = words(name).join("-");
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(48)
        .collect::<String>()
        .trim_matches('-')
        .into()
}
fn path(id: &str) -> String {
    format!(".argus/skills/{id}/SKILL.md")
}
/// Called only after the owner approves a new sheet.
pub(crate) fn folders(root: &Path, p: &Pending) -> Result<()> {
    if !p.title.starts_with(TITLE) {
        return Ok(());
    }
    for c in &p.changes {
        let mut at = String::new();
        let parent = Path::new(&c.path).parent().context("Cale invalidă")?;
        for part in parent.iter() {
            if !at.is_empty() {
                at.push('/')
            }
            at.push_str(&part.to_string_lossy());
            let dir = safe(root, &at)?;
            if !dir.try_exists()? {
                fs::create_dir(&dir)?
            }
            ensure!(dir.is_dir(), "Calea {at} nu este director");
        }
    }
    Ok(())
}

impl App {
    fn skill_set(&mut self, i: usize, list: Option<Vec<Choice>>, what: &str) -> Result<()> {
        self.team.editable()?;
        ensure!(
            list.as_ref().is_none_or(|l| valid(l)),
            "Alege cel mult {PER_AGENT} skilluri pentru un agent"
        );
        let grows = list
            .as_ref()
            .is_some_and(|l| l.len() >= self.team.board.skills_of(i).len());
        let old = std::mem::replace(&mut self.team.board.people[i].skills, list);
        // Removal must work even while another chosen sheet is unreadable.
        if grows {
            if let Err(e) = self.team.board.skills_loaded(&self.root, i) {
                self.team.board.people[i].skills = old;
                return Err(e);
            }
        }
        self.team.change(Some(i))?;
        self.team
            .board
            .record(&format!("Skilluri A{}", i + 1), what);
        self.team.board.save(&self.home)
    }
    fn skill_menu(&mut self, focus: &str) -> Result<()> {
        let i = self.team.selected;
        let mine = self.team.board.skills_of(i);
        let auto = self.team.board.people[i].skills.is_none();
        let mark = |on| if on { "●" } else { "○" };
        let mut items = vec![(
            format!(
                "{}  Automat · după fișier, ținta agentului și obiectiv",
                mark(auto)
            ),
            "team:skill:auto".to_owned(),
        )];
        for (label, cmd) in [
            ("Citește skillurile acestui agent", "read"),
            ("Scrie un skill nou pentru acest agent", "new"),
            ("Pornește de la un skill ARGUS și schimbă-l", "forks"),
            ("Dă aceleași skilluri tuturor agenților", "all"),
        ] {
            items.push((format!("→  {label}"), format!("team:skill:{cmd}")));
        }
        let (local, bad) = sheets::project_sheets(&self.root)?;
        // A chosen sheet stays removable even when its file is gone or edited.
        for c in mine.iter().filter(|c| !c.sha.is_empty()) {
            if !local.iter().any(|(id, s)| *id == c.id && s.sha == c.sha) {
                items.push((
                    format!(
                        "●  {} · schimbat sau șters de pe disc · apasă ca să îl scoți",
                        c.name
                    ),
                    format!("team:skill:drop:{}", c.id),
                ));
            }
        }
        for (id, s) in &local {
            let on = mine.iter().any(|c| c.id == *id && c.sha == s.sha);
            items.push((
                format!(
                    "{}  {} · proiect v{} · {}",
                    mark(on),
                    s.name,
                    s.version,
                    s.description
                ),
                if on {
                    format!("team:skill:drop:{id}")
                } else {
                    format!("team:skill:view:loc:{id}:{}", s.sha)
                },
            ));
        }
        for (r, s) in ROUTES.iter().zip(builtin()) {
            let on = mine.iter().any(|c| c.id == r.id && c.sha.is_empty());
            items.push((
                format!("{}  {} · {}", mark(on), s.name, s.description),
                format!(
                    "team:skill:{}{}",
                    if on { "drop:" } else { "add:arg:" },
                    r.id
                ),
            ));
        }
        if bad > 0 {
            items.push((
                format!("{bad} intrări nevalide în .argus/skills au fost ignorate"),
                "team:skills".into(),
            ));
        }
        let title = format!(
            "Skillurile lui A{} · {} din {PER_AGENT} · derulează pentru toate",
            i + 1,
            mine.len()
        );
        self.menu(&title, items);
        if let Some(q) = &mut self.query {
            q.selected = q
                .items
                .iter()
                .position(|(_, cmd)| cmd.split(':').any(|part| part == focus))
                .unwrap_or(0)
        }
        Ok(())
    }
    /// Prepares a file. Nothing is written until the owner approves the diff.
    fn skill_draft(&mut self, id: &str, text: String) -> Result<()> {
        sheets::sheet(text.as_bytes())?;
        let file = path(id);
        let full = self.root.join(&file);
        ensure!(
            sheets::slug(id) && full.symlink_metadata().is_err(),
            "Există deja {file}. Deschide-l în editor sau alege alt nume."
        );
        self.pending = Some(Pending {
            title: format!("{TITLE}{} · {id}", self.team.selected + 1),
            changes: vec![Change {
                path: file,
                before: None,
                after: Some(text),
            }],
            top: 0,
        });
        Ok(())
    }
    pub(super) fn skill_new(&mut self, input: &str) -> Result<()> {
        let (name, body) = input
            .split_once('|')
            .map(|(a, b)| (a.trim(), b.trim()))
            .filter(|(a, b)| !a.is_empty() && !b.is_empty())
            .context("Scrie numele, apoi | și ce trebuie să facă agentul")?;
        let id = slugify(name);
        ensure!(!id.is_empty(), "Numele are nevoie de litere sau cifre");
        let head = serde_json::to_string(name)?;
        let about = serde_json::to_string(&short(body, 110))?;
        self.skill_draft(
            &id,
            format!("---\nname: {head}\nversion: '1'\ndescription: {about}\n---\n{body}\n"),
        )
    }
    /// After approval the sheet goes to the agent it was written for.
    pub(crate) fn skill_saved(&mut self, title: &str) -> Result<()> {
        let Some((n, id)) = title.strip_prefix(TITLE).and_then(|s| s.split_once(" · ")) else {
            return Ok(());
        };
        let i = n
            .parse::<usize>()?
            .checked_sub(1)
            .context("Agent invalid")?;
        ensure!(i < self.team.board.people.len(), "Agent invalid");
        let s = sheets::project_sheet(&self.root, id)?;
        let mut list = self.team.board.skills_of(i);
        // A personal version replaces the built-in one with the same id.
        list.retain(|c| c.id != id);
        ensure!(
            list.len() < PER_AGENT,
            "Skill salvat. A{n} are deja {PER_AGENT}. Scoate unul ca să îl adaugi."
        );
        let name = s.name.clone();
        list.push(Choice {
            id: id.into(),
            name: s.name,
            sha: s.sha,
        });
        self.skill_set(i, Some(list), &format!("Adăugat · {name}"))?;
        self.notice = format!("{name} a fost salvat în proiect și adăugat la A{n}");
        Ok(())
    }
    pub(super) fn skill_action(&mut self, raw: &str) -> Result<()> {
        let i = self.team.selected;
        ensure!(
            self.team.board.people.get(i).is_some_and(|p| !p.revoked),
            "Selectează un agent activ"
        );
        let (op, arg) = raw.split_once(':').unwrap_or((raw, ""));
        if op == "read" {
            let text = self.team.board.skills_report(&self.root, i);
            self.report(&text);
            self.show_dock = true;
            self.team.visible = false;
            return Ok(());
        }
        self.team.editable()?;
        let mut list = self.team.board.skills_of(i);
        match op {
            "" => (),
            "auto" => self.skill_set(i, None, "Potrivire automată")?,
            "drop" => {
                list.retain(|c| c.id != arg);
                self.skill_set(i, Some(list), &format!("Scos · {arg}"))?
            }
            "add" => {
                let (id, sha) = parse(arg)?;
                let mut c = Choice {
                    id: id.into(),
                    name: id.into(),
                    sha: sha.into(),
                };
                c.name = load(&self.root, &c)?.sheet.name;
                list.retain(|c| c.id != id);
                let what = format!("Adăugat · {}", c.name);
                list.push(c);
                self.skill_set(i, Some(list), &what)?
            }
            // Project text comes from outside ARGUS, so it is shown first.
            "view" => {
                let (id, sha) = parse(arg)?;
                let c = Choice {
                    id: id.into(),
                    name: id.into(),
                    sha: sha.into(),
                };
                let s = load(&self.root, &c)?.sheet;
                let mut items = vec![
                    (
                        format!("Adaugă la A{}", i + 1),
                        format!("team:skill:add:{arg}"),
                    ),
                    ("Înapoi".into(), "team:skills".into()),
                ];
                items.extend(
                    s.body
                        .lines()
                        .filter(|l| !l.trim().is_empty())
                        .flat_map(|l| draw::wrap(l, 88))
                        .map(|l| (l, format!("team:skill:{raw}"))),
                );
                self.menu(&format!("Din proiect · {} · v{}", s.name, s.version), items);
                return Ok(());
            }
            "all" => {
                for c in &list {
                    load(&self.root, c)?;
                }
                self.team.change(None)?;
                for p in self.team.board.people.iter_mut().filter(|p| !p.revoked) {
                    p.skills = Some(list.clone());
                }
                let names = self.team.board.skills_label(i);
                self.team
                    .board
                    .record("Skilluri", &format!("Toți agenții · {names}"));
                self.team.board.save(&self.home)?;
                self.notice = format!("Toți agenții folosesc · {names}");
                return Ok(());
            }
            "new" => {
                self.ask(
                    "crew:skill",
                    "Nume | ce trebuie să facă agentul de fiecare dată",
                    "",
                );
                return Ok(());
            }
            "forks" => {
                let items = ROUTES
                    .iter()
                    .zip(builtin())
                    .map(|(r, s)| {
                        let label = format!("{} · {}", s.name, s.description);
                        (label, format!("team:skill:fork:{}", r.id))
                    })
                    .collect();
                self.menu("Copiază în proiect · apoi îl modifici în editor", items);
                return Ok(());
            }
            "fork" => {
                let r = ROUTES.iter().find(|r| r.id == arg);
                let text = r.context("Skill invalid")?.raw.to_owned();
                return self.skill_draft(arg, text);
            }
            _ => bail!("Comandă de skill necunoscută"),
        }
        let focus = match op {
            "drop" => arg,
            "add" => parse(arg)?.0,
            _ => "auto",
        };
        self.skill_menu(focus)
    }
}

#[cfg(test)]
#[path = "skills_tests.rs"]
mod tests;
