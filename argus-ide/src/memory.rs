//! What the owner decided stays with the project between sessions. Everything
//! is stored locally, in the owner's own words, and can be removed at any time.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
const LIMIT: usize = 400;
pub const BUDGET: usize = 1800;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub text: String,
    /// "regulă" is explicit, "preferință" is a quote from a conversation,
    /// "istoric" and "lecție" come from finished work.
    pub kind: String,
    pub time: u64,
    pub pinned: bool,
    pub used: u32,
    /// Why it is no longer sent, until the owner confirms it.
    pub doubt: String,
}
/// Days after which an unconfirmed note from past work is asked about again.
const FRESH: u64 = 120;
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memory {
    pub off: bool,
    pub list: Vec<Entry>,
}
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ă' | 'â' => 'a',
            'î' => 'i',
            'ș' | 'ş' => 's',
            'ț' | 'ţ' => 't',
            c => c,
        })
        .collect()
}
/// The rest of a sentence that starts with an explicit request to remember.
/// The folded text has the same number of characters as the original.
pub fn directive(text: &str) -> Option<String> {
    let text = text.trim();
    let low = fold(text);
    let low = low.strip_prefix("argus").map_or(low.as_str(), |r| r.trim_start_matches([',', ' ']));
    for start in [
        "tine minte ca ", "tine minte: ", "tine minte ", "retine ca ", "retine: ", "retine ",
        "memoreaza ca ", "memoreaza: ", "memoreaza ", "nu uita ca ", "remember that ",
        "remember: ", "remember ",
    ] {
        if let Some(rest) = low.strip_prefix(start) {
            let n = rest.chars().count();
            let skip = text.chars().count().saturating_sub(n);
            let value = text.chars().skip(skip).collect::<String>().trim().to_owned();
            return (value.chars().count() >= 3).then_some(value);
        }
    }
    None
}
/// Sentences in which the owner states a lasting preference.
pub fn preferences(text: &str) -> Vec<String> {
    const SIGNS: &[&str] = &[
        "mereu", "intotdeauna", "niciodata", "de acum inainte", "de acum incolo", "prefer ",
        "nu vreau", "always", "never ", "from now on", "i prefer",
    ];
    text.split(['\n', '.', '!', '?', ';'])
        .map(str::trim)
        .filter(|s| (12..=280).contains(&s.chars().count()))
        .filter(|s| {
            let low = fold(s);
            SIGNS.iter().any(|w| low.contains(w))
        })
        .take(2)
        .map(String::from)
        .collect()
}
/// Says the opposite or another value about the same thing.
fn opposed(a: &str, b: &str) -> bool {
    const NO: &[&str] = &["nu", "niciodata", "fara", "never", "not", "don't", "no"];
    let split = |s: &str| {
        let words = fold(s).split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()).map(str::to_owned).collect::<BTreeSet<_>>();
        let (no, rest): (BTreeSet<_>, BTreeSet<_>) = words.into_iter().partition(|w| NO.contains(&w.as_str()));
        let (numbers, rest): (BTreeSet<_>, BTreeSet<_>) = rest.into_iter().partition(|w| w.bytes().all(|b| b.is_ascii_digit()));
        (no.is_empty(), numbers, rest.into_iter().filter(|w| w.len() > 2 && w != "mereu" && w != "intotdeauna").collect::<BTreeSet<_>>())
    };
    let (x, y) = (split(a), split(b));
    let (same, all) = (x.2.intersection(&y.2).count(), x.2.union(&y.2).count());
    same >= 2 && same * 3 >= all * 2 && (x.0 != y.0 || (!x.1.is_empty() && !y.1.is_empty() && x.1 != y.1))
}
impl Memory {
    /// Marks notes whose premise is gone: a file that no longer exists, or old
    /// conclusions that nobody confirmed. Rules do not age.
    pub fn review(&mut self, root: &Path) {
        for e in &mut self.list {
            if e.pinned || e.doubt.starts_with("Înlocuită") {
                continue;
            }
            let lost = e
                .text
                .split_whitespace()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '/' && c != '_'))
                .find(|w| w.contains('/') && sources(w) && !w.contains("://") && safe(root, w).is_ok_and(|p| !p.exists()));
            e.doubt = if let Some(w) = lost {
                format!("{w} nu mai există")
            } else if matches!(e.kind.as_str(), "istoric" | "lecție") && now().saturating_sub(e.time) > FRESH * 86400 {
                "Nu a mai fost confirmată de mult".into()
            } else {
                String::new()
            };
        }
    }
    pub fn add(&mut self, kind: &str, text: &str) -> Result<bool> {
        if self.off {
            return Ok(false);
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        ensure!(!text.is_empty(), "Scrie ce trebuie reținut");
        ensure!(text.len() <= 600, "O însemnare are cel mult 600 de octeți");
        team::clean(&text)?;
        let key = |s: &str| fold(s).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let new = key(&text);
        if let Some(e) = self
            .list
            .iter_mut()
            .find(|e| key(&e.text) == new)
        {
            // The same idea said again is confirmed, not stored twice.
            e.doubt.clear();
            e.time = now();
            e.text = text;
            if kind == "regulă" {
                e.kind = kind.into();
            }
            return Ok(false);
        }
        if matches!(kind, "regulă" | "preferință") {
            for e in self.list.iter_mut().filter(|e| matches!(e.kind.as_str(), "regulă" | "preferință") && e.doubt.is_empty() && opposed(&e.text, &text)) {
                e.doubt = format!("Înlocuită de: {text}");
                e.pinned = false;
            }
        }
        if self.list.len() >= LIMIT {
            let oldest = self
                .list
                .iter()
                .enumerate()
                .filter(|(_, e)| !e.pinned && e.kind != "regulă")
                .min_by_key(|(_, e)| e.time)
                .map(|(i, _)| i)
                .context("Memoria proiectului este plină. Șterge însemnări vechi.")?;
            self.list.remove(oldest);
        }
        self.list.push(Entry {
            text,
            kind: kind.into(),
            time: now(),
            ..Default::default()
        });
        Ok(true)
    }
    /// Pinned rules first, then what matches the topic. Newer wins on a tie.
    pub fn recall(&self, topic: &str, budget: usize) -> Vec<usize> {
        if self.off {
            return vec![];
        }
        let query = master::terms(topic).into_iter().collect::<BTreeSet<_>>();
        let roots = self
            .list
            .iter()
            .map(|e| master::terms(&e.text).into_iter().collect::<BTreeSet<_>>())
            .collect::<Vec<_>>();
        let total = roots.len() as f64;
        let mut ranked = self
            .list
            .iter()
            .enumerate()
            .filter(|(_, e)| e.doubt.is_empty())
            .filter_map(|(i, e)| {
                let shared = roots[i]
                    .intersection(&query)
                    .map(|t| {
                        let with = roots.iter().filter(|r| r.contains(t)).count() as f64;
                        (1.0 + total / with).ln()
                    })
                    .sum::<f64>();
                let own = match (e.pinned, e.kind.as_str()) {
                    (true, _) => 100.0,
                    (_, "regulă") => 2.0,
                    (_, "preferință") => 0.8,
                    _ => 0.0,
                };
                (shared + own > 0.7).then_some((shared + own, e.time, i))
            })
            .collect::<Vec<_>>();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1)));
        let mut left = budget;
        ranked
            .into_iter()
            .map(|(_, _, i)| i)
            .filter(|&i| {
                let n = self.list[i].text.len() + 16;
                let fits = n <= left;
                if fits {
                    left -= n;
                }
                fits
            })
            .take(14)
            .collect()
    }
    pub fn lines(&self, ids: &[usize]) -> Vec<String> {
        ids.iter()
            .map(|&i| format!("{}: {}", self.list[i].kind, self.list[i].text))
            .collect()
    }
}
impl App {
    /// Memory of this request, including the versioned project decisions.
    pub(crate) fn remembered(&mut self, topic: &str) -> Vec<String> {
        self.state.memory.review(&self.root);
        let ids = self.state.memory.recall(topic, BUDGET);
        for &i in &ids {
            self.state.memory.list[i].used += 1;
        }
        let mut lines = self.state.memory.lines(&ids);
        if !self.state.memory.off {
            for d in self.state.decisions.iter().rev().take(8) {
                if let Some((_, v)) = d.versions.last() {
                    let v = v.chars().take(240).collect::<String>();
                    lines.push(format!("decizie: {} = {v}", d.name));
                }
            }
        }
        lines
    }
    /// Learns from the owner's own sentence. Nothing is written by a model.
    pub(crate) fn learn(&mut self, text: &str) -> Option<String> {
        if let Some(rule) = directive(text) {
            return match self.state.memory.add("regulă", &rule) {
                Ok(_) if self.state.memory.off => None,
                Ok(true) => Some(format!("Am reținut: {rule}")),
                Ok(false) => Some(format!("Știam deja, am confirmat: {rule}")),
                Err(e) => Some(format!("Nu am reținut. {e:#}")),
            };
        }
        for p in preferences(text) {
            let _ = self.state.memory.add("preferință", &p);
        }
        None
    }
    pub(crate) fn memory_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        let index = || -> Result<usize> {
            let i = value.parse::<usize>()?;
            Ok(i)
        };
        match key {
            "" => {
                self.state.memory.review(&self.root);
                let mut items = vec![
                    ("+    Reține ceva pentru acest proiect".into(), "memory:add".into()),
                    (
                        if self.state.memory.off {
                            "Pornește memoria"
                        } else {
                            "Oprește memoria · păstrează însemnările"
                        }
                        .into(),
                        "memory:switch".into(),
                    ),
                ];
                for (i, e) in self.state.memory.list.iter().enumerate().rev() {
                    items.push((
                        if e.doubt.is_empty() {
                            format!("{}{} · {}", if e.pinned { "★ " } else { "" }, e.kind, e.text)
                        } else {
                            format!("? {} · {}", e.doubt, e.text)
                        },
                        format!("memory:open:{i}"),
                    ));
                }
                self.menu("Memoria proiectului · scrie pentru căutare", items);
            }
            "add" => self.ask("memory:add", "Ce trebuie să țin minte?", ""),
            "switch" => {
                self.state.memory.off = !self.state.memory.off;
                self.notice = if self.state.memory.off {
                    "Memorie oprită. Agenții nu mai primesc însemnările.".into()
                } else {
                    "Memorie pornită".into()
                };
            }
            "open" => {
                let i = index()?;
                let e = self.state.memory.list.get(i).context("Însemnare absentă")?;
                let title = format!("{} · folosită de {} ori", e.kind, e.used);
                let mut items = vec![
                    (e.text.clone(), format!("memory:edit:{i}")),
                    (
                        if e.pinned { "Nu mai trimite mereu" } else { "Trimite mereu agenților" }
                            .into(),
                        format!("memory:pin:{i}"),
                    ),
                    ("Modifică".into(), format!("memory:edit:{i}")),
                    ("Uită definitiv".into(), format!("memory:forget:{i}")),
                    ("Înapoi".into(), "memory".into()),
                ];
                if !e.doubt.is_empty() {
                    items.insert(0, (format!("{} · este încă valabilă", e.doubt), format!("memory:confirm:{i}")));
                }
                self.menu(&title, items);
            }
            // Pinned notes are the owner's word and are not doubted again.
            "confirm" => {
                let i = index()?;
                let e = self.state.memory.list.get_mut(i).context("Însemnare absentă")?;
                e.time = now();
                e.pinned = true;
                e.doubt.clear();
                self.notice = "Însemnarea este folosită din nou".into();
            }
            "pin" => {
                let i = index()?;
                let e = self.state.memory.list.get_mut(i).context("Însemnare absentă")?;
                e.pinned = !e.pinned;
                return self.memory_action("");
            }
            "edit" => {
                let i = index()?;
                let text = self
                    .state
                    .memory
                    .list
                    .get(i)
                    .context("Însemnare absentă")?
                    .text
                    .clone();
                self.ask(&format!("memory:edit:{i}"), "Modifică însemnarea", &text);
            }
            "forget" => {
                let i = index()?;
                ensure!(i < self.state.memory.list.len(), "Însemnare absentă");
                self.state.memory.list.remove(i);
                self.persist()?;
                self.notice = "Însemnare ștearsă".into();
                return self.memory_action("");
            }
            _ => bail!("Acțiune necunoscută pentru memorie"),
        }
        self.dirty();
        Ok(())
    }
    pub(crate) fn memory_submit(&mut self, arg: &str, text: &str) -> Result<()> {
        if let Some(i) = arg.strip_prefix("edit:") {
            let i = i.parse::<usize>()?;
            let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
            ensure!(
                !clean.is_empty() && clean.len() <= 600,
                "O însemnare are între 1 și 600 de octeți"
            );
            team::clean(&clean)?;
            let e = self.state.memory.list.get_mut(i).context("Însemnare absentă")?;
            e.text = clean;
            e.time = now();
        } else {
            ensure!(!self.state.memory.off, "Pornește întâi memoria proiectului");
            self.state.memory.add("regulă", text)?;
        }
        self.notice = "Memoria proiectului a fost salvată".into();
        self.persist()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_and_implied_preferences() {
        assert_eq!(
            directive("Ține minte că folosim PostgreSQL 16"),
            Some("folosim PostgreSQL 16".into())
        );
        assert_eq!(directive("ARGUS, reține: fără Python"), Some("fără Python".into()));
        assert_eq!(directive("Ce ții minte despre proiect?"), None);
        assert_eq!(
            preferences("Repară bugul. De acum înainte scrie comentariile în română. Mersi!"),
            ["De acum înainte scrie comentariile în română"]
        );
        assert!(preferences("Vreau o funcție nouă în parser").is_empty());
    }
    #[test]
    fn old_premises_and_contradictions_are_not_sent() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-memorie-{}", unique()));
        fs::create_dir_all(root.join("src"))?;
        fs::write(root.join("src/plata.rs"), "")?;
        let mut m = Memory::default();
        m.add("regulă", "Baza de date este PostgreSQL 16")?;
        m.add("istoric", "Aplicat în src/plata.rs rotunjirea banilor")?;
        m.review(&root);
        assert_eq!(m.recall("rotunjirea banilor în baza de date", 1800).len(), 2);
        fs::remove_file(root.join("src/plata.rs"))?;
        m.review(&root);
        assert_eq!((m.recall("rotunjirea banilor", 1800).len(), m.list[1].doubt.as_str()), (1, "src/plata.rs nu mai există"));
        m.add("regulă", "Baza de date este PostgreSQL 17")?;
        assert!(m.list[0].doubt.contains("PostgreSQL 17") && m.list[2].doubt.is_empty());
        m.add("preferință", "Folosește mereu taburi pentru indentare")?;
        m.add("preferință", "Nu folosește taburi pentru indentare")?;
        assert!(m.list[3].doubt.starts_with("Înlocuită") && m.list[4].doubt.is_empty());
        m.add("lecție", "Testele lente se rulează separat")?;
        m.review(&root);
        assert!(m.list[5].doubt.is_empty());
        m.list[5].time = 1;
        m.review(&root);
        assert!(!m.list[5].doubt.is_empty());
        m.add("lecție", "Testele lente se rulează separat")?;
        assert!(m.list[5].doubt.is_empty());
        assert!(!opposed("Baza de date este PostgreSQL 16", "Serverul web este nginx 16"));
        Ok(fs::remove_dir_all(root)?)
    }
    #[test]
    fn recall_is_relevant_bounded_and_deduplicated() -> Result<()> {
        let mut m = Memory::default();
        assert!(m.add("regulă", "Baza de date este PostgreSQL 16")?);
        assert!(!m.add("preferință", "baza de date este PostgreSQL 16")?);
        assert_eq!(m.list[0].kind, "regulă");
        assert!(m.add("istoric", "Baza de date este PostgreSQL 15")?);
        m.list.pop();
        m.add("istoric", "Aplicat: butonul de export din setări")?;
        m.add("istoric", "Aplicat: interogare lentă în baza de date PostgreSQL")?;
        let ids = m.recall("optimizează o interogare din baza de date", BUDGET);
        assert_eq!(ids.len(), 2);
        assert!(!ids.contains(&1));
        assert!(m.add("regulă", &format!("cheia este AKIA{}", "ABCDEFGH12345678")).is_err());
        for i in 0..LIMIT + 20 {
            m.add("istoric", &format!("lucrarea numărul{i} terminată"))?;
        }
        assert_eq!(m.list.len(), LIMIT);
        assert!(m.list.iter().any(|e| e.kind == "regulă"));
        let ids = m.recall("lucrarea terminată", 300);
        assert!(ids.iter().map(|&i| m.list[i].text.len() + 16).sum::<usize>() <= 300);
        m.off = true;
        assert!(m.recall("baza", BUDGET).is_empty());
        Ok(())
    }
}
