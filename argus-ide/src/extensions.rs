//! Project-local, data-only extension host. Version 1 does not load native code.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
const DB: &str = "extensions-v1.json";
const HELP: &str = "SDK ARGUS v1 · fișier JSON local · aprobarea se acordă pe proiect\ncheck · read + diagnostics · caută un literal în fila activă\nreplace · read + propose · propune înlocuirea unei singure apariții\nbefore_agent / before_patch / before_apply · read + rules · require sau forbid\nFără shell, rețea, procese, biblioteci încărcate sau scriere directă.";
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
enum Capability {
    Read,
    Diagnostics,
    Propose,
    Rules,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Op {
    Check { find: String },
    Replace { find: String, by: String },
}
#[derive(Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Stage {
    BeforeAgent,
    BeforePatch,
    BeforeApply,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    id: String,
    stage: Stage,
    path: String,
    #[serde(default)]
    require: Option<String>,
    #[serde(default)]
    forbid: Option<String>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Package {
    api: u32,
    id: String,
    version: u32,
    permissions: BTreeSet<Capability>,
    #[serde(default)]
    commands: BTreeMap<String, Op>,
    #[serde(default)]
    rules: Vec<Rule>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Installed {
    enabled: bool,
    digest: String,
    package: Package,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
struct Store(BTreeMap<String, Installed>);

fn identifier(s: &str) -> bool {
    (1..=42).contains(&s.len())
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
}
fn literal(s: &str) -> bool {
    !s.is_empty() && s.len() <= 1024 && !s.contains('\0')
}
impl Package {
    fn validate(&self) -> Result<String> {
        use Capability::*;
        ensure!(
            self.api == 1 && self.version > 0 && identifier(&self.id),
            "ID, versiune sau API incompatibil"
        );
        ensure!(
            (1..=32).contains(&(self.commands.len() + self.rules.len())),
            "Sunt acceptate 1–32 operații"
        );
        let mut need = BTreeSet::from([Read]);
        for (id, op) in &self.commands {
            ensure!(identifier(id), "Nume de comandă invalid");
            match op {
                Op::Check { find } => {
                    ensure!(literal(find), "Literal invalid");
                    need.insert(Diagnostics);
                }
                Op::Replace { find, by } => {
                    ensure!(
                        literal(find) && by != find && by.len() <= 4096 && !by.contains('\0'),
                        "Înlocuire invalidă"
                    );
                    need.insert(Propose);
                }
            }
        }
        let mut keys = BTreeSet::new();
        for r in &self.rules {
            ensure!(
                identifier(&r.id)
                    && (r.path == "*" || agent::allowed(&r.path))
                    && keys.insert((r.stage, &r.id, &r.path)),
                "Regulă ambiguă sau cale nepermisă"
            );
            ensure!(
                r.require.is_some() != r.forbid.is_some()
                    && r.require
                        .as_deref()
                        .or(r.forbid.as_deref())
                        .is_some_and(literal),
                "Alege exact un literal require sau forbid"
            );
            need.insert(Rules);
        }
        ensure!(
            need == self.permissions,
            "Permisiuni necesare și suficiente · {}",
            serde_json::to_string(&need)?
        );
        let canonical = serde_json::to_vec(self)?;
        ensure!(canonical.len() <= 32768, "Pachet prea mare");
        Ok(sha(canonical))
    }
}
impl Store {
    fn load(home: &Path) -> Result<Self> {
        let path = safe(home, DB)?;
        let Some(s) = disk(&path)? else {
            return Ok(Self::default());
        };
        let store: Self = serde_json::from_str(&s).context("Registru de extensii invalid")?;
        ensure!(store.0.len() <= 24, "Prea multe pachete");
        for (id, entry) in &store.0 {
            ensure!(
                entry.package.id == *id && entry.package.validate()? == entry.digest,
                "Extensie alterată · {id}"
            );
        }
        Ok(store)
    }
    fn save(&self, home: &Path) -> Result<()> {
        atomic(&safe(home, DB)?, &serde_json::to_vec(self)?)
    }
    fn install(&mut self, package: Package, approved: &str) -> Result<()> {
        let digest = package.validate()?;
        ensure!(approved == digest, "Pachet schimbat după previzualizare");
        let old = self.0.get(&package.id);
        ensure!(old.is_some() || self.0.len() < 24, "Limita de 24 extensii");
        ensure!(
            old.is_none_or(|o| o.package.version < package.version),
            "Actualizarea necesită o versiune mai nouă"
        );
        let enabled = old.is_none_or(|o| o.enabled);
        self.0.insert(
            package.id.clone(),
            Installed {
                enabled,
                digest,
                package,
            },
        );
        Ok(())
    }
}
pub(crate) fn check(home: &Path, stage: Stage, path: &str, text: &str) -> Result<Vec<String>> {
    if !home.join(DB).try_exists()? {
        return Ok(vec![]);
    }
    let store = Store::load(home)?;
    let mut receipts = vec![];
    for e in store.0.values().filter(|v| v.enabled) {
        let pkg = &e.package;
        let mut selected = BTreeMap::new();
        for rule in pkg.rules.iter().filter(|r| r.stage == stage) {
            if rule.path == path {
                selected.insert(&rule.id, rule);
            } else if rule.path == "*" {
                selected.entry(&rule.id).or_insert(rule);
            }
        }
        for r in selected.values() {
            let from = format!(
                "{}@{} · {} · {} · {} · {}",
                pkg.id,
                pkg.version,
                r.id,
                serde_json::to_value(stage)?.as_str().unwrap_or(""),
                e.digest,
                path
            );
            let pass = match (&r.require, &r.forbid) {
                (Some(s), None) => text.contains(s),
                (None, Some(s)) => !text.contains(s),
                _ => false,
            };
            if !pass {
                log(home, "extension-denied", &from)?;
                bail!("Regulă refuzată · {from}");
            }
            receipts.push(from);
        }
    }
    for receipt in &receipts {
        log(home, "extension-pass", receipt)?;
    }
    Ok(receipts)
}
fn visible_text(doc: &Doc) -> Result<&str> {
    ensure!(
        agent::allowed(&doc.name) && !doc.dirty() && doc.original.is_some(),
        "Selectează un fișier eligibil și salvat"
    );
    team::clean(&doc.text)?;
    Ok(&doc.text)
}
impl App {
    fn manifest(&self) -> Result<Package> {
        let doc = self.doc();
        let s = visible_text(doc)?;
        ensure!(
            s.len() <= 32768
                && doc.name.ends_with(".json")
                && read(&safe(&self.root, &doc.name)?)? == s,
            "Selectează un manifest JSON salvat, nemodificat de maximum 32 KiB"
        );
        serde_json::from_str(s).context("Manifest incompatibil cu SDK v1")
    }
    pub(crate) fn sdk(&mut self, raw: &str) -> Result<()> {
        let (op, arg) = raw.split_once(':').unwrap_or((raw, ""));
        if op == "help" {
            self.report(HELP);
            self.show_dock = true;
            return Ok(());
        }
        let mut store = Store::load(&self.home)?;
        match op {
            "install" => {
                let pkg = self.manifest()?;
                let hash = pkg.validate()?;
                let permissions = serde_json::to_string(&pkg.permissions)?;
                self.report(&format!(
                    "{HELP}\n{} v{} · SHA-256 {hash}\n{permissions}",
                    pkg.id, pkg.version
                ));
                self.show_dock = true;
                self.menu(
                    &format!("{} v{} · {permissions}", pkg.id, pkg.version),
                    vec![
                        ("Anulează".into(), "sdk:cancel".into()),
                        (
                            format!("Acordă permisiunile în proiect · {}", &hash[..12]),
                            format!("sdk:grant:{hash}"),
                        ),
                    ],
                );
            }
            "cancel" => {
                self.notice = "Extensii neschimbate".into();
            }
            "grant" => {
                let pkg = self.manifest()?;
                let id = pkg.id.clone();
                store.install(pkg, arg)?;
                store.save(&self.home)?;
                log(&self.home, "extension-install", arg)?;
                self.notice = format!("Instalat · {id}");
            }
            "list" => {
                let mut menu = vec![
                    ("Contract și permisiuni".into(), "sdk:help".into()),
                    ("Instalează din fila activă".into(), "sdk:install".into()),
                ];
                for (id, v) in &store.0 {
                    let tag = format!("{id} v{}", v.package.version);
                    if v.enabled {
                        for name in v.package.commands.keys() {
                            menu.push((format!("{tag} · {name}"), format!("sdk:run:{id}:{name}")));
                        }
                    }
                    menu.push((
                        format!(
                            "{tag} · {}",
                            if v.enabled {
                                "Dezactivează"
                            } else {
                                "Activează"
                            }
                        ),
                        format!("sdk:toggle:{id}"),
                    ));
                    menu.push((format!("{tag} · Detalii"), format!("sdk:details:{id}")));
                    menu.push((format!("{tag} · Elimină"), format!("sdk:remove:{id}")));
                }
                self.menu("Extensii native · acest proiect", menu);
            }
            "toggle" | "remove" | "details" => {
                let e = store.0.get_mut(arg).context("Extensie absentă")?;
                let fingerprint = e.digest.clone();
                if op == "details" {
                    self.report(&format!(
                        "SHA-256 {fingerprint}\n{}",
                        serde_json::to_string_pretty(&e.package)?
                    ));
                    self.show_dock = true;
                    return Ok(());
                }
                if op == "toggle" {
                    e.enabled = !e.enabled;
                } else {
                    store.0.remove(arg);
                }
                store.save(&self.home)?;
                log(&self.home, &format!("extension-{op}"), &fingerprint)?;
                self.sdk("list")?;
            }
            "run" => {
                let (id, command) = arg.split_once(':').context("Comandă incompletă")?;
                let e = store
                    .0
                    .get(id)
                    .filter(|e| e.enabled)
                    .context("Extensie inactivă")?;
                let doc = self.doc();
                let text = visible_text(doc)?;
                ensure!(
                    read(&safe(&self.root, &doc.name)?)? == text,
                    "Revizia activă diferă de disc"
                );
                let title = format!("SDK · {} · {id} · {command}", e.digest);
                match e.package.commands.get(command).context("Comandă absentă")? {
                    Op::Check { find } => {
                        let mut out = format!("{id} · {command} · {} · {}", doc.name, sha(text));
                        let mut n = 0;
                        for (i, l) in text.lines().enumerate().filter(|(_, l)| l.contains(find)) {
                            n += 1;
                            if n <= 80 {
                                out.push_str(&format!(
                                    "\n{}#{} · {}",
                                    doc.name,
                                    i + 1,
                                    l.chars().take(105).collect::<String>()
                                ));
                            }
                        }
                        self.report(&format!("{out}\n{n} linii găsite"));
                        self.show_dock = true;
                    }
                    Op::Replace { find, by } => {
                        ensure!(
                            self.pending.is_none() && text.matches(find).count() == 1,
                            "Este necesară o apariție unică și nicio propunere în așteptare"
                        );
                        let mut change = doc.change();
                        let result = text.replacen(find, by, 1);
                        team::clean(&result)?;
                        change.after = Some(result);
                        self.pending = Some(Pending {
                            title: title.clone(),
                            changes: vec![change],
                            top: 0,
                        });
                    }
                }
                log(&self.home, "extension-run", &title)?;
            }
            _ => bail!("Operație SDK necunoscută"),
        }
        Ok(())
    }
}
pub(crate) fn guard(home: &Path, p: &Pending) -> Result<()> {
    if let Some(tag) = p.title.strip_prefix("SDK · ") {
        let (digest, _) = tag.split_once(" · ").context("Identificator lipsă")?;
        ensure!(
            Store::load(home)?
                .0
                .values()
                .any(|e| e.enabled && e.digest == digest),
            "Extensia a fost înlocuită sau dezactivată"
        );
    }
    if p.title.starts_with("Echipă · ")
        || p.title.starts_with("SDK · ")
        || p.title.starts_with("Agent · ")
    {
        for c in &p.changes {
            check(
                home,
                Stage::BeforeApply,
                &c.path,
                c.after.as_deref().unwrap_or(""),
            )?;
        }
    }
    Ok(())
}
