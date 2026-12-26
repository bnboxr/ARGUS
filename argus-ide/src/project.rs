use crate::editor::*;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, BTreeSet}, fs, path::Path};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Chat {
    pub awaiting_checks: Vec<String>,
    pub interrupted: String,
    pub queue: Vec<Job>,
    pub mode: usize,
    pub title: String,
    pub profile: String,
    pub draft: String,
    pub log: Vec<(String, String)>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub file: String,
    pub row: usize,
    pub context: String,
    pub conversation: String,
    pub paused: bool,
    pub title: String,
    pub done: bool,
    pub proof: String,
    pub due: u64,
    pub repeat: u64,
    pub hits: u64,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Decision {
    pub name: String,
    pub versions: Vec<(u64, String)>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub illumination: usize,
    /// Why everything was stopped. Empty while ARGUS may run.
    pub locked: String,
    pub panic_report: bool,
    pub risks: Vec<crate::studio::Risk>,
    pub breaks: BTreeMap<String, BTreeMap<usize, String>>,
    pub keys: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, (i32, bool, usize, BTreeMap<String, String>)>,
    pub recent: Vec<(String, usize)>,
    pub chats: Vec<Chat>,
    pub current: usize,
    pub steps: Vec<Step>,
    pub decisions: Vec<Decision>,
    pub memory: crate::memory::Memory,
    pub night: crate::night::Night,
    pub opened: Vec<String>,
    pub file: String,
    pub saved_positions: BTreeMap<String, usize>,
    pub reduced: bool,
    /// Show the letter A instead of the person.
    pub letter: bool,
    pub font: i32,
    pub preview_command: String,
    /// The shell of new terminals. Empty means the usual one.
    pub shell: String,
    pub rules: crate::rules::Rules,
    /// The model that finds code by meaning. Empty when off.
    pub sense: String,
    /// A second GGUF for the critic. Empty means the model of the team.
    pub critic_model: String,
    /// The owner allowed language services to start with this project.
    pub language_start: bool,
    pub mcp_allowed: BTreeSet<String>,
    /// Agent checks run in the isolated copy without a question each time.
    pub agent_checks: bool,
    pub no_model: bool,
    pub full_prompt: bool,
    pub think: bool,
    pub modal: usize,
    pub metrics: Vec<[u64; 4]>,
    pub traces: Vec<crate::measure::Trace>,
    pub limits: [u64; 2],
    pub bookmarks: Vec<(String, usize)>,
    pub last: String,
    pub archived: Vec<String>,
    pub show_assistant: bool,
    pub voice: String,
    pub wake: bool,
    pub no_interrupt: bool,
    /// Another evaluated model may answer when it is measurably better.
    pub route: bool,
    pub improve_off: bool,
    /// With the lid closed ARGUS pauses with the computer.
    pub lid_sleeps: bool,
    pub research: crate::research::Research,
    /// The last commit that was reviewed on each branch.
    pub reviewed: BTreeMap<String, String>,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub plan_file: String,
    pub voiced: bool,
    pub recorded: bool,
    pub redirect: bool,
    pub adjustments: u32,
    pub recoveries: u32,
    pub id: String,
    pub status: String,
    pub mode: usize,
    pub model: String,
    pub title: String,
    pub context: String,
    pub system: String,
    pub edit: Option<Change>,
    pub batch: Vec<Change>,
    pub proof: String,
    pub stamp: u64,
}
impl State {
    pub fn load(home: &Path, clean: bool) -> Result<Self> {
        let p = home.join("session.json");
        let mut state: Self = if clean || !p.is_file() {
            Self {
                font: 15,
                show_assistant: true,
                ..Default::default()
            }
        } else {
            serde_json::from_slice(&fs::read(&p)?)
                .context("Stare locală invalidă. Copia a fost păstrată.")?
        };
        if state.chats.is_empty() {
            state.chats.push(Chat {
                title: "Principal".into(),
                ..Default::default()
            })
        }
        state.current = state.current.min(state.chats.len() - 1);
        for c in &mut state.chats {
            if !c.interrupted.is_empty() {
                c.log.push((
                    "ARGUS · întrerupt".into(),
                    std::mem::take(&mut c.interrupted),
                ));
            }
            c.mode = c.mode.min(5);
            for item in &mut c.queue {
                item.redirect = false;
                if item.status == "în curs" || item.status == "așteaptă" {
                    item.status = "întrerupt".into();
                }
            }
        }
        // A night that ended with the program can be started again by the owner.
        state.night.cut |= state.night.running && !state.night.held;
        state.night.running = false;
        for g in state.night.goals.iter_mut().filter(|g| g.ended == 0) {
            g.status = "așteaptă".into();
        }
        state.font = state.font.clamp(11, 24);
        Ok(state)
    }
    pub fn save(&self, home: &Path) -> Result<()> {
        atomic(&home.join("session.json"), &serde_json::to_vec(self)?)
    }
    pub fn active(&self) -> &Chat {
        &self.chats[self.current]
    }
    pub fn active_mut(&mut self) -> &mut Chat {
        &mut self.chats[self.current]
    }
    pub fn clock(&mut self) -> Option<String> {
        let mut notice = None;
        for s in &mut self.steps {
            if !s.done && !s.paused && s.due > 0 && s.due <= now() {
                s.hits += 1;
                notice = Some(s.title.clone());
                s.due = if s.repeat == 0 {
                    0
                } else {
                    s.due + ((now() - s.due) / s.repeat + 1) * s.repeat
                };
            }
        }
        notice
    }
}
pub use crate::audit::log;
pub fn proof(d: &Doc) -> String {
    let (a, b) = d.selection();
    format!(
        "{}#{}-{}  {}",
        d.name,
        d.pos(a).0 + 1,
        d.pos(b).0 + 1,
        sha(d.saved())
    )
}
pub fn filtered(files: &[String], query: &str) -> Vec<String> {
    let q = query.to_lowercase();
    let mut matches = vec![];
    for f in files {
        let full = f.to_lowercase();
        let stem = full.rsplit('/').next().unwrap_or(&full);
        let score = if q.is_empty() {
            0
        } else if stem == q {
            1
        } else if stem.starts_with(&q) {
            2
        } else if full.contains(&q) {
            3
        } else {
            let mut letters = full.chars();
            if !q.chars().all(|c| letters.any(|x| x == c)) {
                continue;
            }
            4
        };
        matches.push((score, f.clone()));
    }
    matches.sort_by_key(|r| r.0);
    matches.into_iter().map(|(_, f)| f).collect()
}
pub fn sources(n: &str) -> bool {
    matches!(
        n.rsplit('.').next(),
        Some(
            "rs" | "hh"
                | "h"
                | "cpp"
                | "c"
                | "cc"
                | "hpp"
                | "md"
                | "toml"
                | "txt"
                | "json"
                | "go"
                | "py"
                | "js"
                | "ts"
                | "kt"
                | "java"
                | "swift"
                | "rb"
                | "cs"
                | "sql"
                | "xml"
                | "yaml"
                | "yml"
        )
    )
}
pub fn search(root: &Path, files: &[String], q: &str) -> Vec<(String, usize, String)> {
    let mut result = vec![];
    let q = q.to_lowercase();
    for file in files.iter().filter(|n| sources(n)) {
        let Ok(path) = safe(root, file) else { continue };
        let Ok(text) = read(&path) else { continue };
        for (i, s) in text.lines().enumerate() {
            if s.to_lowercase().contains(&q) {
                result.push((file.clone(), i, s.trim().chars().take(112).collect()));
                if result.len() >= 500 {
                    return result;
                }
            }
        }
    }
    result
}
pub fn diagnostics(files: &[String], root: &Path) -> Vec<(String, usize, String)> {
    let mut found = vec![];
    for f in files.iter().filter(|f| sources(f)) {
        if let Ok(t) = safe(root, f).and_then(|p| read(&p)) {
            for (i, line) in t.lines().enumerate() {
                let s = line.trim_start();
                if s.starts_with("<<<<<<< ") || s.starts_with(">>>>>>> ") {
                    found.push((f.clone(), i, "Conflict de rezolvat".into()));
                }
                if s.contains("TODO:") || s.contains("FIXME:") {
                    found.push((f.clone(), i, s.chars().take(128).collect()))
                }
                if found.len() >= 500 {
                    return found;
                }
            }
        }
    }
    found
}
