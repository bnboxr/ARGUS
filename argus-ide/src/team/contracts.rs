//! Optional project assertions. The evaluator does not interpret commands or
//! load code. The policy is read before applying the proposed overlay.
use super::*;

pub const FILE: &str = "argus.tests.json";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    path: String,
    #[serde(default)]
    contains: Vec<String>,
    #[serde(default)]
    excludes: Vec<String>,
    #[serde(default)]
    exact: Option<String>,
}
pub struct Evaluator {
    rules: Vec<Rule>,
    names: BTreeSet<String>,
}
impl Evaluator {
    pub fn load(root: &Path, changes: &[Change], joint: bool) -> Result<Self> {
        let names = changes
            .iter()
            .map(|c| c.path.clone())
            .collect::<BTreeSet<_>>();
        ensure!(
            !names.contains(FILE),
            "Agenții nu pot modifica regulile de acceptare"
        );
        let mut rules = vec![];
        if let Some(raw) = disk(&safe(root, FILE)?)? {
            ensure!(raw.len() <= 256000, "Registru de teste peste 256 KB");
            let policy: Vec<Rule> =
                serde_json::from_str(&raw).context("Structură invalidă în argus.tests.json")?;
            ensure!(policy.len() <= 128, "Maximum 128 de reguli");
            for r in policy {
                ensure!(
                    agent::allowed(&r.path) && r.path != FILE,
                    "Cale de test refuzată"
                );
                let n = r.contains.len() + r.excludes.len();
                ensure!(
                    n <= 32
                        && (n > 0 || r.exact.is_some())
                        && r.contains.iter().chain(&r.excludes).all(|s| !s.is_empty()),
                    "Regulă goală sau prea mare"
                );
                if joint || names.contains(&r.path) {
                    rules.push(r)
                }
            }
        }
        Ok(Self { rules, names })
    }
    pub fn run(&self, root: &Path, stop: &AtomicBool) -> Result<Vec<String>> {
        let mut results = vec![];
        for name in &self.names {
            ensure!(!stop.load(Ordering::Acquire), "Oprit la cerere");
            let Some(text) = disk(&safe(root, name)?)? else {
                results.push(format!("EȘEC · {name} · absent"));
                continue;
            };
            let ext = name.rsplit('.').next().unwrap_or("");
            let ok = match ext {
                "rs" if text.len() <= 1_000_000 => syn::parse_file(&text).is_ok(),
                "rs" => bail!("Analiză Rust limitată la 1 MB · {name}"),
                "toml" => toml::from_str::<toml::Value>(&text).is_ok(),
                "yaml" | "yml" => serde_yaml::from_str::<serde_yaml::Value>(&text).is_ok(),
                "json" => serde_json::from_str::<serde_json::Value>(&text).is_ok(),
                "jsonl" => text
                    .lines()
                    .all(|l| serde_json::from_str::<serde_json::Value>(l).is_ok()),
                _ => {
                    ensure!(
                        self.rules.iter().any(|r| &r.path == name),
                        "Adaugă reguli în {FILE} pentru {name}"
                    );
                    continue;
                }
            };
            results.push(format!(
                "{} · {name} · sintaxă {ext}",
                if ok { "OK" } else { "EȘEC" }
            ));
        }
        for (i, r) in self.rules.iter().enumerate() {
            ensure!(!stop.load(Ordering::Acquire), "Oprit la cerere");
            let ok = disk(&safe(root, &r.path)?)?.is_some_and(|s| {
                r.contains.iter().all(|v| s.contains(v))
                    && r.excludes.iter().all(|v| !s.contains(v))
                    && r.exact.as_ref().is_none_or(|v| v == &s)
            });
            results.push(format!(
                "{} · {} · regula {}",
                if ok { "OK" } else { "EȘEC" },
                r.path,
                i + 1
            ));
        }
        Ok(results)
    }
}
