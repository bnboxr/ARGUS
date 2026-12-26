use super::*;
use x11_dl::keysym::*;
#[derive(Clone)]
pub(crate) enum Stroke {
    Move(&'static str, bool),
    Edit(String, i8),
}
fn push_bounded(steps: &mut Vec<Stroke>, step: &Stroke) -> bool {
    let n = |s: &Stroke| match s {
        Stroke::Edit(v, _) => v.len(),
        _ => 0,
    };
    if steps.len() >= 512 || n(step) + steps.iter().map(n).sum::<usize>() > 65536 {
        steps.clear();
        return false;
    }
    steps.push(step.clone());
    true
}
pub(crate) fn valid_binding(k: &str) -> bool {
    let key = k.strip_prefix("shift+").unwrap_or(k);
    key.len() == 1 && key.as_bytes()[0].is_ascii_lowercase()
}
pub fn commands() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Deschide fișier    Ctrl+P", "quick"),
        ("Memorie · ce ține minte ARGUS despre proiect", "memory"),
        ("Memorie · reține ceva nou", "memory:add"),
        ("Echipă · obiective și agenți locali", "team:show"),
        ("Echipă · fă planul singur dintr-un obiectiv", "autoplan"),
        ("Previzualizare live · pagină, Markdown sau program", "preview"),
        ("Peste noapte · obiective, lucru și raport", "night"),
        ("Siguranță · oprire de urgență, stare și repornire", "safety"),
        ("Oprire de urgență · oprește tot acum", "safety:stop"),
        ("Securitate · secrete, cod riscant și dependențe vulnerabile", "security"),
        ("Stare · verifică fiecare parte din ARGUS", "health"),
        ("Progres · ce s-a îmbunătățit și ce merită făcut", "progress"),
        ("Îmbunătățire · ipoteze și experimente măsurate", "research"),
        ("Spune cum a fost ultimul răspuns", "feedback"),
        ("Progres · pornește sau oprește propunerile", "progress:switch"),
        ("Modele · alege automat după sarcină, pornit sau oprit", "route"),
        ("Git · revizuiește ramura cu modelul local", "review"),
        ("Securitate · inventarul bibliotecilor, CycloneDX", "sbom"),
        ("Căutare după sens · găsește codul cu propriile cuvinte", "sense"),
        ("Calculatorul tău · procesor, memorie, placă video", "hardware"),
        ("Clapa închisă · lucrează mai departe sau ia pauză", "lid"),
        ("Reguli pentru comenzi · fișiere, rețea, memorie, timp", "rules"),
        ("Proiecte · deschide sau creează altul", "projects"),
        ("Proiect prin SSH · fișiere, terminal și comenzi pe alt calculator", "ssh"),
        ("Instalează ARGUS în meniul de aplicații", "install"),
        ("Echipă · alege numărul de agenți la masă", "team:seats"),
        ("Echipă · skillurile agentului selectat", "team:skills"),
        ("Echipă · pornește sau oprește agentul critic", "team:critic"),
        ("Extensii native · gestiune și comenzi", "sdk:list"),
        ("Extensii native · instalează din fila JSON", "sdk:install"),
        ("Extensii native · contract SDK v1", "sdk:help"),
        ("Stadiu ARGUS · 243 cerințe", "status:243"),
        ("Stadiu ARGUS · 361 implementări", "status:361"),
        ("Stadiu ARGUS · 541 probe de rulare", "status:541"),
        ("Stadiu ARGUS · 263 decizii și repere", "status:263"),
        ("Înapoi la o poziție recentă", "recent"),
        ("Coada asistentului", "jobs"),
        ("Prompt master · amprentă și utilizare", "master"),
        ("Agent · verifică acțiunea propusă", "tool8"),
        ("Agent · refuză propunerea", "drop8"),
        ("Oprește Agent, voce, Cargo și Forge", "panic8"),
        ("Refactorizare · hartă de impact pentru numele de sub cursor", "impact:start"),
        ("Agent · servere și unelte MCP", "mcp"),
        ("LSP · pornește serviciul pentru limbajul deschis", "tools:language"),
        ("LSP · conectează un serviciu local", "lsplink"),
        ("LSP · deconectează", "lang:disconnect"),
        ("LSP · completări    Ctrl+Space", "lang:completion"),
        ("LSP · formatează cu previzualizare", "lang:formatting"),
        ("LSP · explicație simbol", "lang:hover"),
        ("LSP · definiție    F12", "lang:definition"),
        ("LSP · referințe    Shift+F12", "lang:references"),
        ("LSP · înapoi la sursă    Alt+Stânga", "lang:back"),
        ("LSP · simboluri document", "lang:documentSymbol"),
        ("LSP · redenumește simbol    F2", "lsprename"),
        ("LSP · acțiuni pentru selecție", "lang:codeAction"),
        ("LSP · diagnostic", "lang:problems"),
        ("LSP · explică diagnosticele cu Plan", "diagnosticplan"),
        ("DAP · pornește depanatorul local gdb", "debug:gdb"),
        ("Depanează o configurație din launch.json", "tools:launch"),
        ("DAP · conectează un adaptor de încredere", "daplink"),
        ("DAP · pornește un executabil din proiect", "dapstart"),
        ("DAP · adaugă sau scoate breakpoint    F9", "debug:break"),
        ("DAP · condiție pentru breakpoint", "dapcondition"),
        ("DAP · puncte de oprire", "debug:list"),
        ("DAP · fire", "debug:threads"),
        ("DAP · stiva de apeluri", "debug:stack"),
        ("DAP · variabile", "debug:values"),
        ("DAP · evaluează expresie", "dapeval"),
        ("DAP · pauză", "debug:pause"),
        ("DAP · continuă    F5", "debug:continue"),
        ("DAP · pas peste    F10", "debug:next"),
        ("DAP · intră    F11", "debug:stepIn"),
        ("DAP · ieși    Shift+F11", "debug:stepOut"),
        ("DAP · oprire    Shift+F5", "debug:stop"),
        ("Lumină albă · discretă, contur sau fluidă", "lighting"),
        (
            "CI · verifică GitHub Actions și ordinea joburilor",
            "studio:ci",
        ),
        ("Cargo · inventar și audit local al dependențelor", "audit9"),
        (
            "Arhitectură · generează diagrama Rust și deciziile",
            "studio:graph",
        ),
        (
            "Arhitectură · verifică raportul de pe disc",
            "studio:verify",
        ),
        ("Arhitectură · adaugă sau actualizează un risc", "risk9"),
        ("Fișe reutilizabile · SKILL.md în ciorna de chat", "cards9"),
        ("Recuperare · salvează punct manual", "backup9"),
        ("Recuperare · arată copiile disponibile", "copies9"),
        (
            "Confidențialitate · raport local de panică Rust",
            "panicreport9",
        ),
        (
            "Evaluare · limite p95 pentru primul token și durata răspunsului",
            "limits9",
        ),
        ("Performanță · export local de măsurători JSON", "trace9"),
        ("Monitor · CPU, RAM, GPU, disc și rețea", "resources"),
        ("Extensii · importă sau actualizează fragmente VSIX", "vsix"),
        ("Extensii · activează, dezactivează sau elimină", "plugins"),
        ("Fragmente VSIX · inserează în editor", "snips"),
        ("Activitate locală", "events"),
        ("Defecte · cauză, dovezi și repornire", "defects"),
        ("Activitate · verifică lanțul de dovezi", "auditcheck"),
        ("Caută în activitate", "eventsfind"),
        ("Salvează profil editor", "snapshot"),
        ("Încarcă profil editor", "profiles"),
        ("Configurează Alt sau Alt + Shift + literă", "keymap"),
        ("Exportă profilul curent în proiect", "exportprofile"),
        ("Importă profil editor din JSON", "importprofile"),
        ("Rezultatul următor", "nextresult"),
        ("Rezultatul anterior", "prevresult"),
        ("Vezi identificatorii comenzilor", "keynames"),
        ("Caută și înlocuiește cu regex", "regex"),
        ("Caută identificator în arborele Rust", "ast"),
        ("Teste Rust din proiect", "tests"),
        ("Deschide terminal PTY local", "ptynew"),
        ("Selector terminale", "ptylist"),
        ("Închide terminalul activ", "ptyclose"),
        ("Terminal nou, alături de cel activ", "ptysplit"),
        ("Terminal nou cu alt shell", "shell:profiles"),
        ("Comenzile din terminal și rezultatul lor", "shell:list"),
        ("Explică ultima comandă din terminal", "shell:why"),
        ("Arată numai terminalul activ", "ptyone"),
        ("Deschide CSV, TSV sau PDF", "viewer"),
        ("Tabel din documentul deschis", "table"),
        (
            "Forge · grafic loss din jurnalul JSONL deschis",
            "forgeplot",
        ),
        ("Forge · pregătește setul JSONL", "dataset"),
        (
            "Forge · antrenează predictorul de octeți pe CPU",
            "trainbytes",
        ),
        ("Forge · învață modelul din exemplele tale", "lora"),
        ("Răspuns bun · păstrează-l ca exemplu", "example"),
        ("Corectează răspunsul · păstrează varianta ta ca exemplu", "examplefix"),
        ("Forge · graficul ultimei antrenări CPU", "byteplot"),
        ("Forge · propune ultimul lot pentru setul de date", "inbox"),
        ("Sarcini locale · istoric și reluare", "jobs8"),
        ("Cargo · verifică formatarea", "fmtcheck"),
        ("Cargo · Clippy", "clippy"),
        ("Cargo · testează workspace-ul", "test"),
        ("CI local · fmt, check, clippy, build, test", "ci"),
        ("Anulează operația Cargo sau Forge", "canceljob"),
        ("Artefactele proiectului", "side:artifacts"),
        ("Fișier nou    Ctrl+N", "new"),
        ("Salvează    Ctrl+S", "save"),
        ("Salvează tot    Ctrl+Shift+S", "saveall"),
        ("Caută în proiect    Ctrl+Shift+F", "search"),
        ("Înlocuiește în proiect cu aprobare", "replace"),
        ("Caută în document    Ctrl+F", "find"),
        ("Sari la linie    Ctrl+G", "goto"),
        ("Arată două fișiere    Ctrl+\\", "split"),
        ("Arată același fișier în două locuri", "twin"),
        ("Semn de carte    Ctrl+M", "bookmark"),
        ("Redenumește fișierul", "rename"),
        ("Reîncarcă de pe disc", "reload"),
        ("Închide fila    Ctrl+W", "closecurrent"),
        ("Echipă · atașează surse după obiectiv", "contextteam"),
        ("Echipă · retrage sursele din index", "clearteam"),
        ("Caută în indexul surselor", "retrieve"),
        ("Adaugă pas în plan", "step"),
        ("Înregistrează decizie", "note"),
        ("Rezumat Wiki.md", "wiki"),
        ("Exportă starea proiectului", "handoff"),
        ("Istoricul modificărilor", "side:history"),
        ("Git local", "side:git"),
        ("Git · revino la selecția anterioară din index", "undoindex"),
        ("Git · commit din index", "gitcommit"),
        ("Git · ramură nouă", "gitbranch"),
        ("Git · schimbă ramura", "gitdo:branches"),
        ("Git · server, trimite și adu modificări", "remote"),
        ("Git · istoric commituri", "remote:log"),
        ("Git · oprește operația cu serverul", "remote:stop"),
        ("Git · rezolvă conflicte în trei coloane", "merge:open"),
        ("Aplică fragmentul Git previzualizat", "confirmhunk"),
        ("Git · rezolvă conflictele din fișier", "conflict"),
        ("Git · diferențe față de index", "changes"),
        ("Git · diferențe din index", "cached"),
        (
            "Resurse · măsoară CPU, RAM și disc fără descărcare",
            "inspect9",
        ),
        ("Profil economic și timpi de desenare", "pace9"),
        ("Eliberează memoria modelului și a contextului", "unload9"),
        ("Reîncarcă modelul înregistrat fără rețea", "resume9"),
        ("Modele locale", "side:model"),
        ("GGUF · pregătește un candidat", "candidate"),
        ("GGUF · activează candidatul", "promote"),
        ("Evaluare locală din JSONL", "eval"),
        ("Compară modelul activ și candidatul", "compare"),
        ("Modele · ce știe fiecare, măsurat aici", "abilities"),
        ("Asistent    Ctrl+J", "assistant"),
        ("Începe o conversație", "newchat"),
        ("Ajustează cererea în curs    Ctrl+Enter", "adjust"),
        ("Conversații", "sessions"),
        ("Microfon · o replică / termină    F4", "mic"),
        ("Dialog vocal pe rând    F7", "dialog"),
        ("Voce · pauză sau continuă    F9", "pauseaudio"),
        ("Oprește vocea    Esc", "silence"),
        ("Citește ultimul răspuns", "replay"),
        ("Alege vocea ARGUS", "voices"),
        ("Comută ascultarea „Hey ARGUS”", "wake"),
        ("Comută întreruperea prin voce", "barge"),
        ("Schimbă chipul: persoană sau litera A", "person"),
        ("Comută citirea răspunsurilor la mesajele scrise", "speaker"),
        ("Timpi de răspuns și voce", "metrics"),
        ("Preferințe de răspuns", "profile"),
        ("Arhivează conversația", "archive"),
        ("Exportă conversația", "exportchat"),
        ("Recuperează conversația arhivată", "unarchive"),
        ("Diagnostice locale", "problems"),
        ("Cargo check    Ctrl+Shift+B", "check"),
        ("Cargo build", "build"),
        ("Preferințe", "side:settings"),
        ("Prompt ARGUS · adaptat sau integral", "fullprompt"),
        ("Gândire extinsă înainte de răspuns", "think"),
        ("Arată panoul    Ctrl+`", "dock"),
        ("Activează editarea modală    F6", "modal"),
        ("Ascunde exploratorul    Ctrl+B", "toggle"),
        ("Conversație extinsă    Ctrl+F7", "dialogue"),
        ("Animația emblemei", "brand"),
    ]
}
fn number(s: &str) -> Result<usize> {
    Ok(s.parse()?)
}
fn scroll(i: usize, up: bool, n: usize) -> usize {
    if up {
        i.saturating_sub(n)
    } else {
        i.saturating_add(n)
    }
}
/// The questions that come with ARGUS, grouped by skill.
pub(crate) const EVALUATION: &str = include_str!("../docs/evaluare.jsonl");
impl App {
    pub(crate) fn evaluate(&mut self, file: &str, compare: bool) -> Result<()> {
        let cases = match file.trim() {
            "inclus" => EVALUATION.into(),
            "ascuns" => exam::sheet(research::seed(&recovery::base().join("models"), false)?),
            f => read(&safe(&self.root, f)?)?,
        };
        let dest = self.home.join(format!("evaluare-{}.json", unique()));
        self.ai.begin(Request::Evaluate { cases, limits: self.state.limits, dest, compare })
    }
    pub(crate) fn ask(&mut self, kind: &str, title: &str, text: &str) {
        self.query = Some(Query {
            kind: kind.into(),
            title: title.into(),
            text: text.into(),
            ..Default::default()
        });
        self.candidates()
    }
    pub(crate) fn menu(&mut self, title: &str, items: Vec<(String, String)>) {
        self.query = Some(Query {
            kind: "choose".into(),
            title: title.into(),
            items,
            ..Default::default()
        })
    }
    fn candidates(&mut self) {
        let Some(q) = &mut self.query else { return };
        let needle = q.text.to_lowercase();
        q.selected = 0;
        match q.kind.as_str() {
            "crew:add" => {
                q.items.clear();
                if !needle.is_empty() {
                    q.items = filtered(&self.files, &q.text)
                        .into_iter()
                        .filter(|f| agent::allowed(f) && *f != team::contracts::FILE)
                        .take(100)
                        .map(|name| (name.clone(), format!("team:assign:{name}")))
                        .collect();
                    if !q.items.iter().any(|(s, _)| s == &q.text) && agent::allowed(&q.text) {
                        q.items.push((
                            format!("Fișier nou · {}", q.text),
                            format!("team:assign:{}", q.text),
                        ));
                    }
                }
            }
            "crewlist" => {
                q.items = register::all()
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.in_group("361") && r.category != "Finalizat")
                    .filter_map(|(i, r)| {
                        let desc = format!("{} · {} · {}", r.category, r.id, r.title);
                        desc.to_lowercase()
                            .contains(&needle)
                            .then(|| (desc, format!("team:item:{i}")))
                    })
                    .collect();
            }
            "status243" | "status361" | "status541" | "status263" => {
                let group = q.kind.trim_start_matches("status");
                q.items = register::all()
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| r.in_group(group))
                    .filter_map(|(i, r)| {
                        let row = format!("{}    {}    {}", r.category, r.id, r.title);
                        row.to_lowercase()
                            .contains(&needle)
                            .then(|| (row, format!("evidence:{i}")))
                    })
                    .collect()
            }
            "cmd" => {
                q.items = commands()
                    .into_iter()
                    .filter(|(l, _)| l.to_lowercase().contains(&needle))
                    .map(|(l, v)| (l.into(), v.into()))
                    .collect()
            }
            "quick" => {
                q.items = filtered(&self.files, &q.text)
                    .into_iter()
                    .take(400)
                    .map(|name| (name.clone(), format!("file:{name}")))
                    .collect()
            }
            _ => (),
        }
    }
    pub fn goto(&mut self, n: usize) {
        let d = self.doc_mut();
        d.folds.clear();
        d.go(d.start(n.min(d.rows.len() - 1)), false);
        self.reveal();
        self.dirty()
    }
    pub(crate) fn submit(&mut self) -> Result<()> {
        let Some(q) = self.query.take() else {
            return Ok(());
        };
        if let Some((_, v)) = q.items.get(q.selected) {
            return self.action(v);
        }
        let (key, arg) = q.kind.split_once(':').unwrap_or((&q.kind, ""));
        let s = q.text.trim();
        ensure!(!s.is_empty() || key == "profile", "Nu ai introdus text");
        match key {
            "events" => return self.activity_log(s),
            "memory" => return self.memory_submit(arg, &q.text),
            "preview" => return self.preview_action(&format!("run:{}", q.text)),
            "tasks" => return self.preview_action(&format!("once:{}", q.text)),
            "lora" => return self.lora_action(&format!("path:{}", q.text)),
            "research" => {
                ensure!(s.len() <= 400, "Scrie cel mult 400 de octeți");
                team::clean(s)?;
                let fresh = self.state.research.suggest(s);
                ensure!(fresh, "Această instrucțiune a fost deja încercată sau este în folosință");
                self.persist()?;
                return self.research_action("");
            }
            "feedback" => {
                let kept = self.state.memory.add("regulă", s)?;
                self.report(if kept { "Am ținut minte regula pentru acest proiect" } else { "Regula era deja în memorie" });
                return self.persist();
            }
            "examplefix" => return self.keep_example(Some(&q.text)),
            "projects" => return self.projects_action(&format!("open:{}", q.text)),
            "sense" => return self.sense_action(&format!("use:{}", q.text)),
            "ssh" => return self.ssh_action(&format!("open:{}", q.text)),
            "nightplan" => return self.night_plan(arg, &q.text),
            "night" => {
                self.night_add(&q.text)?;
                return self.night_action("");
            }
            "autoplan" => {
                ensure!(!self.state.night.running && self.planner.is_none(), "Un plan este deja în lucru");
                ensure!(!self.team.working(), "Pune echipa în pauză întâi");
                self.planner = Some(self.plan_goal(&q.text, "")?);
                self.report("Aleg fișierele și sarcinile pentru obiectiv…");
                return Ok(());
            }
            "impact" => return self.impact_submit(arg, q.text.trim()),
            "crew" => self.team_submit(arg, s)?,
            "lsplink" => self.language_command("connect", s)?,
            "lsprename" => self.language_command("rename", s)?,
            "daplink" => self.debug_command("connect", s)?,
            "dapcondition" => self.debug_command("condition", s)?,
            "dapeval" => self.debug_command("eval", s)?,
            "dapstart" => {
                safe(&self.root, s)?;
                self.menu(
                    "Permiți executarea acestui program în depanator?",
                    vec![
                        ("Renunță".into(), "dismiss".into()),
                        (format!("Execută {s}"), format!("debug:launch:{s}")),
                    ],
                );
            }
            "gitcommit" => self.git_command("message", s)?,
            "remote" => return self.remote_action(&format!("connect:{}", q.text)),
            "remotetree" => return self.remote_action(&format!("newtree:{}", q.text)),
            "gitbranch" => self.git_command("new", s)?,
            "audit9" => self.studio_start("audit", s)?,
            "risk9" => self.add_risk(s)?,
            "limits9" => {
                self.state.limits = measure::budget(s)?;
                self.persist()?;
                self.notice = "Limite salvate · schimbarea lor cere o comparație nouă".into();
            }
            "importprofile" => {
                let data = read(&safe(&self.root, s)?)?;
                let (f, r, m, k): (i32, bool, usize, std::collections::BTreeMap<String, String>) =
                    serde_json::from_str(&data)?;
                ensure!(
                    (11..=24).contains(&f)
                        && m <= 1
                        && k.iter().all(|(key, value)| valid_binding(key)
                            && commands().iter().any(|(_, cmd)| *cmd == value)),
                    "Profil incompatibil"
                );
                self.state.font = f;
                self.state.reduced = r;
                self.state.modal = m;
                self.state.keys = k;
            }
            "eventsfind" => self.activity_log(s)?,
            "keymap" => self.keymap(s)?,
            "snapshot" => {
                self.state.profiles.insert(
                    s.into(),
                    (
                        self.state.font,
                        self.state.reduced,
                        self.state.modal,
                        self.state.keys.clone(),
                    ),
                );
            }
            "renameplan" => self.state.steps[number(arg)?].title = s.into(),
            "regex" | "ast" => self.refactor(key, s)?,
            "vsix" => self.extension_preview(s)?,
            "trainbytes" => self.start_job("trainbytes", s, None)?,
            "dataset" => self.dataset(s)?,
            "inbox" => self.inbox(s)?,
            "viewer" => self.view_file(s)?,
            "quick" => self.open(s)?,
            "new" | "rename" => {
                let target = safe(&self.root, s)?;
                ensure!(
                    !target.try_exists()? && !self.docs.iter().any(|d| d.name == s),
                    "Fișier existent"
                );
                if key == "rename" {
                    let d = self.doc();
                    ensure!(!d.dirty(), "Salvează înainte de redenumire");
                    self.pending = Some(Pending {
                        title: "Redenumire".into(),
                        changes: vec![
                            Change {
                                path: s.into(),
                                before: None,
                                after: d.original.clone(),
                            },
                            Change {
                                path: d.name.clone(),
                                before: d.original.clone(),
                                after: None,
                            },
                        ],
                        top: 0,
                    });
                } else {
                    self.docs.push(Doc::from(s.into(), None));
                    self.activate(self.docs.len() - 1);
                }
            }
            "find" => {
                self.find = s.into();
                self.action("next")?
            }
            "goto" => self.goto(number(s)?.saturating_sub(1)),
            "search" => {
                self.find_everywhere(s)?;
                self.action("matches")?;
            }
            "replace" => {
                let (old, new) = q
                    .text
                    .split_once("=>")
                    .context("Separă expresiile prin =>")?;
                let old = old.trim();
                let new = new.trim();
                ensure!(!old.is_empty(), "Textul de căutat lipsește");
                let mut changes = vec![];
                let mut total = 0;
                for name in self.files.iter().filter(|n| sources(n)) {
                    let Ok(before) = read(&safe(&self.root, name)?) else {
                        continue;
                    };
                    if before.contains(old) {
                        let len = before.len().saturating_add(
                            before
                                .matches(old)
                                .count()
                                .saturating_mul(new.len().saturating_sub(old.len())),
                        );
                        total += len;
                        ensure!(
                            changes.len() < 512 && total < 48_000_000 && len <= 5_000_000,
                            "Restrânge selecția de înlocuire"
                        );
                        let after = before.replace(old, new);
                        changes.push(Change {
                            path: name.clone(),
                            before: Some(before),
                            after: Some(after),
                        })
                    }
                }
                ensure!(!changes.is_empty(), "Nu există potriviri");
                self.pending = Some(Pending {
                    title: "Înlocuire în proiect".into(),
                    changes,
                    top: 0,
                });
            }
            "retrieve" => self.index_panel(s)?,

            "newchat" => {
                self.state.chats.push(Chat {
                    title: s.into(),
                    ..Default::default()
                });
                self.stop_voice();
                self.state.current = self.state.chats.len() - 1;
                self.mode = self.state.active().mode;
                self.action("focus")?
            }
            "profile" => self.state.active_mut().profile = s.into(),
            "candidate" => {
                self.auto = false;
                self.ai
                    .begin(Request::Stage(PathBuf::from(s).canonicalize()?))?;
            }
            "eval" | "compare" => {
                self.evaluate(s, key == "compare")?;
            }
            "import" => {
                self.auto = false;
                self.ai
                    .begin(Request::Open(PathBuf::from(s).canonicalize()?))?;
            }
            "step" | "due" | "repeat" => {
                let mut step = Step::default();
                let title = if key == "step" {
                    s
                } else {
                    let (n, title) = s
                        .split_once(' ')
                        .context("Scrie numărul de minute urmat de text")?;
                    let n = n.parse::<u64>()?;
                    ensure!(
                        (1..=525600).contains(&n),
                        "Interval de la 1 la 525600 minute"
                    );
                    step.due = now() + n * 60;
                    if key == "repeat" {
                        step.repeat = n * 60;
                    }
                    title
                };
                step.title = title.into();
                step.row = self.doc().pos(self.doc().cursor).0;
                step.file = self.doc().name.clone();
                step.context = proof(self.doc());
                step.conversation = self.state.active().title.clone();
                self.state.steps.push(step);
                self.pane = "plan".into();
                self.show_side = true;
            }
            "note" => {
                let (name, value) = s.split_once('=').context("Folosește nume = decizie")?;
                let name = name.trim();
                let value = value.trim();
                ensure!(
                    !name.is_empty() && !value.is_empty(),
                    "Lipsește titlul sau textul"
                );
                if let Some(d) = self.state.decisions.iter_mut().find(|d| d.name == name) {
                    d.versions.push((now(), value.into()))
                } else {
                    self.state.decisions.push(Decision {
                        name: name.into(),
                        versions: vec![(now(), value.into())],
                    })
                }
                self.pane = "notes".into();
                self.show_side = true;
            }
            "update" => self.state.decisions[number(arg)?]
                .versions
                .push((now(), s.into())),
            _ => bail!("Nu există o potrivire"),
        }
        self.dirty();
        Ok(())
    }
    fn side(&mut self, p: &str) -> Result<()> {
        self.show_side = true;
        self.pane = p.into();
        self.side_scroll = 0;
        match p {
            "git" => {
                self.git.clear();
                self.branch = "Git indisponibil".into();
                (self.branch, self.git) = git::status(&self.root)?;
            }
            "history" => {
                self.summary.clear();
                for path in history(&self.home).into_iter().take(300) {
                    let title = fs::read(path)
                        .ok()
                        .and_then(|b| serde_json::from_slice::<Batch>(&b).ok())
                        .map(|b| {
                            format!(
                                "{} · {}",
                                b.reason,
                                b.files.first().map(|r| r.path.as_str()).unwrap_or("—")
                            )
                        })
                        .unwrap_or_else(|| "Jurnal deteriorat".into());
                    self.summary
                        .push_str(&format!("{}\n", title.replace(['\n', '\r'], " ")));
                }
            }
            _ => (),
        }
        Ok(())
    }
    fn export_notes(&mut self, only_chat: bool) -> Result<()> {
        let mut out = format!("# ARGUS · {}\n\n", self.root.display());
        if !only_chat {
            out.push_str(&format!(
                "## Editor\n\n{} · linia {}\n\n",
                self.doc().name,
                self.doc().pos(self.doc().cursor).0 + 1
            ));
            for (title, want_done) in [("Finalizat", true), ("De continuat", false)] {
                out.push_str(&format!("## {title}\n\n"));
                for s in self.state.steps.iter().filter(|s| s.done == want_done) {
                    out.push_str(&format!("- {}  {}\n", s.title, s.proof))
                }
                out.push('\n')
            }
            out.push_str("## Decizii\n\n");
            for d in &self.state.decisions {
                for (i, (_, v)) in d.versions.iter().enumerate() {
                    out.push_str(&format!("- {} · v{} · {}\n", d.name, i + 1, v))
                }
            }
        }
        let c = self.state.active();
        out.push_str(&format!("\n## {}\n\n", c.title));
        for (role, line) in &c.log {
            out.push_str(&format!("### {role}\n\n{line}\n\n"))
        }
        let name = format!(
            "ARGUS-{}-{}.md",
            if only_chat { "chat" } else { "predare" },
            unique()
        );
        self.pending = Some(Pending {
            title: "Export Markdown în proiect".into(),
            changes: vec![Change {
                path: name,
                before: None,
                after: Some(out),
            }],
            top: 0,
        });
        Ok(())
    }
    pub(crate) fn action(&mut self, action: &str) -> Result<()> {
        let (key, s) = action.split_once(':').unwrap_or((action, ""));
        self.dirty();
        self.allowed(key, s)?;
        match key {
            "team" => self.team_action(s)?,
            "memory" => self.memory_action(s)?,
            "impact" => self.impact_action(s)?,
            "preview" => match s {
                "area" => {}
                _ => self.preview_action(s)?,
            },
            "night" => self.night_action(s)?,
            "lora" => self.lora_action(s)?,
            "security" => self.security_action(s)?,
            "research" => self.research_action(s)?,
            "feedback" => self.feedback(s)?,
            "health" | "progress" | "route" | "review" | "sbom" => self.health_action(key, s)?,
            "abilities" => {
                let text = assistant::capabilities(&recovery::base().join("models"));
                self.report(&text);
                self.show_dock = true;
            }
            "safety" => self.safety_action(s)?,
            "example" => self.keep_example(None)?,
            "examplefix" => self.ask(key, "Cum trebuia să răspundă ARGUS?", ""),
            "projects" => self.projects_action(s)?,
            "ssh" => self.ssh_action(s)?,
            "rules" => self.rules_action(s)?,
            "hardware" => self.hardware_action(s)?,
            "lid" => self.lid_action()?,
            "background" => self.background_action(s)?,
            "sense" => self.sense_action(s)?,
            "install" => {
                let text = install::install()?;
                self.report(&text);
                self.show_dock = true;
            }
            "autoplan" => self.ask(key, "Obiectiv · ARGUS alege fișierele și sarcinile", ""),
            "sdk" => self.sdk(s)?,
            "diagnosticplan" => {
                let d = self.doc();
                ensure!(
                    !self.lang.evidence(d).is_empty(),
                    "Deschide un document salvat, cu diagnostice LSP pentru versiunea curentă."
                );
                ensure!(
                    self.state.active().draft.trim().is_empty(),
                    "Păstrează sau trimite întâi mesajul deja scris."
                );
                self.state.active_mut().draft=format!("Explică fiecare diagnostic LSP disponibil pentru {}. Citează fișierul, linia și revizia, apoi propune o remediere și o verificare. Dacă nu primești diagnostice, spune explicit acest lucru.",self.doc().name);
                self.mode = 3;
                self.state.active_mut().mode = 3;
                self.state.show_assistant = true;
                self.focus = "chat".into();
                self.notice = "Plan pregătit · verifică întrebarea și trimite".into();
            }
            "master" => {
                self.report(&master::info());
                self.show_dock = true;
            }
            "vsix" => self.ask(
                "vsix",
                "VSIX · cale relativă în proiect, doar fragmente JSON",
                "",
            ),
            "dropvsix" => self.vsix = None,
            "installvsix" | "plugins" | "delvsix" | "togglevsix" | "removevsix" | "snips"
            | "putsnippet" => self.extensions(key, s)?,
            "tool8" => self.inspect_tool()?,
            "grant8" => self.grant(s)?,
            "checks8" => {
                self.state.agent_checks = true;
                self.grant(s)?
            }
            "drop8" => {
                self.ticket = None;
                log(&self.home, "tool-revoked", "user")?;
                self.notice = "Propunere retrasă".into();
                self.agent_refused()?;
            }
            "panic8" => self.stop_local()?,
            "lsplink" => self.ask(
                key,
                "Serviciu LSP de încredere · va primi surse · socket sau 127.0.0.1:port",
                "",
            ),
            "lsprename" => self.ask(key, "Noua denumire", ""),
            "lang" => {
                let (op, args) = s.split_once(':').unwrap_or((s, ""));
                self.language_command(op, args)?;
            }
            "daplink" => self.ask(
                key,
                "Adaptor DAP de încredere · socket sau 127.0.0.1:port",
                "",
            ),
            "dapstart" => self.ask(key, "Program local din proiect", "target/debug/"),
            "dapcondition" => self.ask(key, "Condiție la linia curentă", ""),
            "dapeval" => self.ask(
                key,
                "Evaluează în cadrul selectat · pot exista efecte secundare",
                "",
            ),
            "debug" => {
                let (op, args) = s.split_once(':').unwrap_or((s, ""));
                self.debug_command(op, args)?;
            }
            "remote" => self.remote_action(s)?,
            "tools" => self.tools_action(s)?,
            "auditcheck" => {
                let text = audit::verify(&self.home)?;
                self.report(&text);
                self.show_dock = true;
            }
            "mcp" => self.mcp_action(s)?,
            "gitcommit" => self.ask(key, "Mesaj pentru commit local", ""),
            "gitbranch" => self.ask(key, "Ramură locală nouă de la HEAD", ""),
            "gitdo" => {
                let (op, args) = s.split_once(':').unwrap_or((s, ""));
                self.git_command(op, args)?;
            }
            "merge" => self.merge_action(s)?,
            "lighting" => self.menu(
                "Lumină albă",
                vec![
                    (
                        "Discretă · reflexii și unde fine".into(),
                        "lightmode:0".into(),
                    ),
                    ("Contur · negru fără unde".into(), "lightmode:1".into()),
                    ("Fluidă · unde mai vizibile".into(), "lightmode:2".into()),
                ],
            ),
            "lightmode" => {
                self.state.illumination = number(s)?.min(2);
                self.persist()?;
            }
            "studio" => self.studio_start(s, "")?,
            "audit9" => self.ask(key, "Responsabil pentru verificarea dependențelor", ""),
            "risk9" => self.ask(key, "Resursă | risc | măsură | responsabil", ""),
            "cards9" => self.cards()?,
            "usecard" => self.use_card(s)?,
            "backup9" => self.backup_now()?,
            "copies9" => self.backups()?,
            "panicreport9" => self.panic_menu(),
            "consent9" => self.panic_action(s)?,
            "limits9" => self.ask(
                key,
                "p95 în ms · primul token și timpul total · 0 fără limită",
                &format!("{} {}", self.state.limits[0], self.state.limits[1]),
            ),
            "trace9" => {
                let file = self.home.join(format!("performanta-{}.json", unique()));
                ensure!(!self.state.traces.is_empty(), "Nu există încă măsurători");
                let report = serde_json::json!({"traces":self.state.traces,"distribution_all_models":measure::distribution(&self.state.traces),"cost":null,"scope":"successful local generations only"});
                atomic(&file, &serde_json::to_vec_pretty(&report)?)?;
                self.report(&format!("Raport local salvat · {}", file.display()));
                self.show_dock = true;
            }
            "inspect9" => self.ai.begin(Request::Inspect)?,
            "pace9" => {
                let text = if self.pace.eco { "economic" } else { "normal" };
                self.menu(
                    &format!("Profil {text} · ultimul cadru {} ms", self.pace.render_ms),
                    vec![
                        (
                            "Automat · în funcție de resurse și cadre".into(),
                            "pacepick:auto".into(),
                        ),
                        (
                            "Economic · prioritate editorului".into(),
                            "pacepick:eco".into(),
                        ),
                    ],
                );
            }
            "pacepick" => self.pace = hardware::Pace::new(s == "eco" || hardware::weak()),
            "file" => self.open(s)?,
            "tab" => self.activate(number(s)?),
            "dir" => {
                self.tree_cache.clear();
                if !self.folded.remove(s) {
                    self.folded.insert(s.into());
                }
            }
            "fold" => {
                let (i, n) = s.split_once(':').context("Poziție lipsă")?;
                self.activate(number(i)?);
                self.doc_mut().toggle_fold(number(n)?);
            }
            "select" => {
                if let Some(q) = &mut self.query {
                    q.selected = number(s)?;
                    self.submit()?
                }
            }
            "closecurrent" => self.action(&format!("close:{}", self.active))?,
            "close" | "discard" => {
                let i = number(s)?;
                if let Some(d) = self.docs.get(i) {
                    if d.dirty() && key == "close" {
                        self.menu(
                            "Modificări nesalvate",
                            vec![
                                ("Păstrează fila deschisă".into(), "dismiss".into()),
                                (
                                    "Renunță la modificările din această filă".into(),
                                    format!("discard:{i}"),
                                ),
                            ],
                        )
                    } else {
                        self.docs.remove(i);
                        if self.docs.is_empty() {
                            self.docs.push(Doc::from("nou.rs".into(), None))
                        }
                        self.right = None;
                        self.active =
                            (self.active - usize::from(i < self.active)).min(self.docs.len() - 1);
                        self.activate(self.active);
                    }
                }
            }
            "reload" => {
                ensure!(!self.doc().dirty(), "Fișier cu modificări locale");
                let d = open_document(&self.root, &self.doc().name)?;
                self.docs[self.active] = d;
            }
            "split" => {
                self.twin = None;
                self.right = if self.right.is_some() {
                    None
                } else {
                    ensure!(self.docs.len() > 1, "Deschide două fișiere mai întâi");
                    Some((self.active + 1) % self.docs.len())
                };
            }
            "twin" => {
                self.right = None;
                self.twin = if self.twin.is_some() { None } else { Some((self.doc().top, false)) };
            }
            "side" => self.side(s)?,
            "toggle" => self.show_side = !self.show_side,
            "assistant" => {
                self.stop_voice();
                self.state.show_assistant = !self.state.show_assistant;
                self.focus = "editor".into();
            }
            "dock" => self.show_dock = !self.show_dock,
            "focus" => {
                self.state.show_assistant = true;
                self.focus = "chat".into();
            }
            "adjust" => self.adjust_job()?,
            "send" => self.send()?,
            "mic" | "dialog" | "silence" | "speaker" | "pauseaudio" | "replay" | "voices"
            | "wake" | "barge" => self.voice_action(key)?,
            "voice" => self.voice_action(action)?,
            "importprofile" => self.ask(key, "Profil ARGUS din proiect", ""),
            "exportprofile" => {
                let data = serde_json::to_string_pretty(&(
                    self.state.font,
                    self.state.reduced,
                    self.state.modal,
                    &self.state.keys,
                ))?;
                self.pending = Some(Pending {
                    title: "Profil local de editor".into(),
                    changes: vec![Change {
                        path: format!("ARGUS-profil-{}.json", unique()),
                        before: None,
                        after: Some(data),
                    }],
                    top: 0,
                });
            }
            "status" => self.ask(
                &format!("status{s}"),
                &format!("ARGUS · {s} poziții · filtrează după stare, ID sau titlu"),
                "",
            ),
            "evidence" => {
                let r = register::all().get(number(s)?).context("Poziție lipsă")?;
                let info = format!("{} · {}\n{}\n{}", r.id, r.category, r.title, r.info);
                let wrapped = info
                    .lines()
                    .flat_map(|l| {
                        l.chars()
                            .collect::<Vec<_>>()
                            .chunks(62)
                            .map(|p| p.iter().collect::<String>())
                            .collect::<Vec<_>>()
                    })
                    .collect::<Vec<_>>();
                self.report(&wrapped.join("\n"));
                self.show_dock = true;
            }
            "events" => self.events_action(s)?,
            "defects" => self.defects(s)?,
            "eventsfind" => self.ask(key, "Activitate · nume acțiune sau fragment de hash", ""),
            "recent" => self.menu(
                "Poziții recente",
                self.state
                    .recent
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(i, (f, n))| (format!("{} · {}", f, n + 1), format!("back:{i}")))
                    .collect(),
            ),
            "back" => {
                let (file, n) = self.state.recent[number(s)?].clone();
                self.open(&file)?;
                self.goto(n)
            }
            "keynames" => self.menu(
                "Identificatori pentru Alt + literă",
                commands()
                    .iter()
                    .map(|(name, cmd)| (format!("{cmd}    {name}"), format!("bind:{cmd}")))
                    .collect(),
            ),
            "bind" => self.ask("keymap", "Scrie litera = comandă", &format!("k = {s}")),
            "keymap" => self.ask(key, "Alt · r = recent sau shift+r = recent", ""),
            "snapshot" => self.ask(key, "Nume profil · font, mișcare, mod și scurtături", ""),
            "profiles" => self.menu(
                "Profiluri de editor",
                self.state
                    .profiles
                    .keys()
                    .map(|p| (p.clone(), format!("activateprofile:{p}")))
                    .collect(),
            ),
            "activateprofile" => {
                let (f, r, m, k) = self
                    .state
                    .profiles
                    .get(s)
                    .context("Profil indisponibil")?
                    .clone();
                self.state.font = f.clamp(11, 24);
                self.state.reduced = r;
                self.state.modal = m;
                self.state.keys = k;
            }
            "jobs" => self.menu(
                "Coada sesiunii",
                self.state
                    .active()
                    .queue
                    .iter()
                    .enumerate()
                    .rev()
                    .map(|(i, j)| (format!("{}  ·  {}", j.status, j.title), format!("job:{i}")))
                    .collect(),
            ),
            "job" => {
                let item = &self.state.active().queue[number(s)?];
                let mut menu = vec![(
                    "Detalii și dovada contextului".into(),
                    format!("jobinfo:{s}"),
                )];
                if matches!(item.status.as_str(), "în curs" | "așteaptă") {
                    menu.push(("Anulare".into(), format!("abortjob:{s}")))
                } else {
                    menu.push((
                        "Reîncearcă explicit cu același context".into(),
                        format!("retryjob:{s}"),
                    ));
                    menu.push(("Elimină din coadă".into(), format!("removejob:{s}")))
                }
                self.menu("Cerere locală", menu)
            }
            "jobinfo" => {
                let j = &self.state.active().queue[number(s)?];
                self.report(&format!(
                    "{} · {} · {}\n{}\n{}",
                    j.id, j.model, j.status, j.title, j.proof
                ));
                self.show_dock = true;
            }
            "removejob" => {
                let k = number(s)?;
                ensure!(
                    self.state.active().queue[k].status != "în curs",
                    "Cerere activă"
                );
                self.state.active_mut().queue.remove(k);
            }
            "abortjob" => {
                let j = &mut self.state.active_mut().queue[number(s)?];
                if j.status == "în curs" {
                    j.redirect = false;
                    self.ai.cancel()
                } else {
                    j.status = "anulat".into()
                }
            }
            "retryjob" => {
                let j = &mut self.state.active_mut().queue[number(s)?];
                ensure!(j.status != "în curs", "Cerere deja activă");
                j.status = "așteaptă".into();
                j.stamp = now();
                self.persist()?;
            }

            "mode" => {
                self.mode = number(s)?.min(5);
                self.state.active_mut().mode = self.mode;
                self.action("focus")?;
            }
            "sessions" => self.menu(
                "Alege o conversație",
                self.state
                    .chats
                    .iter()
                    .enumerate()
                    .map(|(i, c)| (c.title.clone(), format!("chat:{i}")))
                    .collect(),
            ),
            "chat" => {
                self.stop_voice();
                self.state.current = number(s)?;
                self.mode = self.state.active().mode;
                self.chat_scroll = 0;
                self.action("focus")?;
            }
            "archive" => {
                ensure!(!self.ai.busy, "Se generează răspunsul");
                self.stop_voice();
                let chat = self.state.chats.remove(self.state.current);
                self.state.archived.push(serde_json::to_string(&chat)?);
                if self.state.chats.is_empty() {
                    self.state.chats.push(Chat {
                        title: "Principal".into(),
                        ..Default::default()
                    })
                }
                self.state.current = 0;
                self.mode = self.state.active().mode;
                self.report("Conversație arhivată local");
            }
            "unarchive" => {
                let item = self.state.archived.last().context("Arhivă goală")?;
                let chat = serde_json::from_str(item)?;
                self.state.archived.pop();
                self.state.chats.push(chat);
                self.stop_voice();
                self.state.current = self.state.chats.len() - 1;
                self.mode = self.state.active().mode;
                self.action("focus")?;
            }
            "newchat" => self.ask(key, "Numele conversației", ""),
            "profile" => self.ask(
                key,
                "Cum vrei să răspundă asistentul?",
                &self.state.active().profile.clone(),
            ),
            "gitrefresh" => self.side("git")?,
            "undoindex" => self.undo_index(s)?,
            "gititem" => {
                let name = &self.git[number(s)?].0;
                self.menu(
                    "Git local · modificări în directorul de lucru",
                    vec![
                        (format!("Deschide {name}"), format!("file:{name}")),
                        (
                            "Vizualizează fragmentele nestadializate".into(),
                            format!("hunks:work:{name}"),
                        ),
                        (
                            "Vezi fragmentele deja adăugate în index".into(),
                            format!("hunks:index:{name}"),
                        ),
                        (
                            format!("Adaugă în indexul Git   ·   {name}"),
                            format!("stage:{name}"),
                        ),
                    ],
                )
            }
            "changes" | "cached" => {
                let report = git::diff(&self.root, key == "cached")?;
                self.report(&report);
                self.show_dock = true;
            }
            "conflict" => self.menu(
                "Rezolvă blocurile marcate · previzualizare",
                vec![
                    ("Păstrează versiunea curentă".into(), "resolve:ours".into()),
                    (
                        "Păstrează versiunea de integrat".into(),
                        "resolve:theirs".into(),
                    ),
                    ("Păstrează ambele părți".into(), "resolve:both".into()),
                ],
            ),
            "resolve" => {
                let d = self.doc();
                ensure!(!d.dirty(), "Salvează mai întâi documentul");
                let mut change = d.change();
                change.after = Some(git::resolution(&d.saved(), s)?);
                self.pending = Some(Pending {
                    title: "Rezolvare conflicte".into(),
                    top: 0,
                    changes: vec![change],
                });
            }
            "hunks" => {
                let (direction, name) = s.split_once(':').context("Nume lipsă")?;
                let list = git::parts(&self.root, name, direction == "index")?;
                self.menu(
                    "Alege fragmentul pentru previzualizare",
                    list.iter()
                        .enumerate()
                        .map(|(i, v)| {
                            (
                                v.lines().nth(3).unwrap_or_default().into(),
                                format!("hunk:{i}:{s}"),
                            )
                        })
                        .collect(),
                );
            }
            "hunk" => {
                let mut fields = s.splitn(3, ':');
                let i = number(fields.next().context("Index lipsă")?)?;
                let staged = fields.next() == Some("index");
                let name = fields.next().context("Nume lipsă")?;
                let list = git::parts(&self.root, name, staged)?;
                let part = list.get(i).context("Fragment modificat")?;
                self.report(part);
                self.show_dock = true;
                self.work.hunk = Some((name.into(), part.clone(), staged));
                self.notice =
                    "Fragment afișat jos · Ctrl+Shift+P și caută Aplică fragmentul Git".into();
            }
            "acceptpart" => {
                let (name, part, staged) = self
                    .work
                    .hunk
                    .clone()
                    .context("Previzualizează un fragment mai întâi")?;
                ensure!(
                    git::parts(&self.root, &name, staged)?.contains(&part),
                    "Modificări Git după previzualizare"
                );
                self.stage_with_history(&part, true)?;
                self.work.hunk = None;
                log(&self.home, "git-hunk", &part)?;
                self.side("git")?;
                self.report("Index Git actualizat");
            }
            "confirmhunk" => {
                let (name, _, staged) = self
                    .work
                    .hunk
                    .as_ref()
                    .context("Alege mai întâi un fragment Git")?;
                self.menu(
                    "Actualizare index",
                    vec![
                        ("Renunță".into(), "dismiss".into()),
                        (
                            format!(
                                "{} · {name}",
                                if *staged {
                                    "Scoate fragmentul din index"
                                } else {
                                    "Adaugă fragmentul în index"
                                }
                            ),
                            "acceptpart".into(),
                        ),
                    ],
                )
            }
            "stage" => {
                ensure!(
                    !self.docs.iter().any(|d| d.name == s && d.dirty()),
                    "Salvează fișierul înainte de adăugare"
                );
                self.stage_with_history(s, false)?;
                self.side("git")?;
                log(&self.home, "git-stage", s)?
            }
            "history" => self.side("history")?,
            "revert" => {
                let p = history(&self.home);
                let file = p.get(number(s)?).context("Intrare indisponibilă")?;
                self.pending = Some(Pending {
                    title: "Restaurare din jurnal".into(),
                    changes: reverse(&self.root, file)?,
                    top: 0,
                });
            }
            "refresh" => {
                self.rescan();
                self.side("files")?;
            }
            "save" | "saveall" => self.save(key == "saveall")?,
            "apply" => {
                if let Err(e) = self.apply() {
                    self.lang.answer(false, &e.to_string())?;
                    if self
                        .pending
                        .as_ref()
                        .is_some_and(|p| p.title.starts_with("LSP"))
                    {
                        self.pending = None;
                    }
                    return Err(e);
                }
                self.lang.answer(true, "")?;
                if self.pane == "history" {
                    self.side("history")?
                }
            }
            "aside" => self.put_aside()?,
            "decline" => {
                self.pending = None;
                self.lang.answer(false, "Respins de utilizator")?;
                log(&self.home, "reject", "local")?;
            }
            "dismiss" => {
                self.viewer = None;
                self.impact = None;
                self.query = None;
                self.focus = "editor".into();
            }
            "ast" | "regex" => self.ask(
                key,
                if key == "ast" {
                    "Rust · identificator sau nume => înlocuitor"
                } else {
                    "Expresie regulată sau expresie => înlocuitor"
                },
                "",
            ),
            "tests" => self.tests_list()?,
            "trainbytes" => {
                let n = self.doc().name.clone();
                self.ask(
                    key,
                    "Predictor de octeți CPU · fișier JSONL cu drept de folosire, max. 5 MB",
                    if n.ends_with(".jsonl") { &n } else { "" },
                )
            }
            "byteplot" => self.predictor_plot()?,
            "dataset" => self.ask(
                key,
                "Forge · fișier JSONL cu repository și license",
                &self.doc().name.clone(),
            ),
            "inbox" => self.ask(
                key,
                "Propunere locală din salvarea recentă · licența acordată",
                "",
            ),
            "canceljob" => self
                .work
                .cancel
                .store(true, std::sync::atomic::Ordering::Release),
            "viewer" => self.ask(key, "Cale din proiect către PDF, CSV sau TSV", ""),
            "table" => self.view_file(&self.doc().name.clone())?,
            "view" => self.focus = "editor".into(),
            "viewclose" => {
                self.viewer = None;
                self.impact = None;
            }
            "viewpage" => self.page_view(s)?,
            "ptynew" => self.menu(
                "Terminal în proiectul curent",
                vec![
                    ("Renunță".into(), "dismiss".into()),
                    (
                        "Deschide shell-ul meu local în terminalul nativ".into(),
                        "ptyspawn".into(),
                    ),
                    ("Deschide un shell protejat, numai cu acest proiect".into(), "ptyspawn:closed".into()),
                ],
            ),
            "ptyspawn" => {
                ensure!(self.work.terms.len() < 12, "Închide o sesiune înainte");
                let shell = match self.state.shell.as_str() {
                    s if Path::new(s).is_file() => s.to_owned(),
                    _ => std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into()),
                };
                let t = match &self.ssh.place {
                    Some(p) => terminal::Terminal::start(&self.root, "ssh", p.shell(), vec![])?,
                    None if s == "closed" => {
                        let rules = rules::Rules { closed: true, ..self.state.rules.clone() };
                        let (exe, args) = rules.wrap(&self.root, &shell, vec!["--norc".into(), "-i".into()])?;
                        terminal::Terminal::start(&self.root, &exe, args, vec![])?
                    }
                    None => terminal::Terminal::spawn_shell(&self.root, &shell, &self.home)?,
                };
                self.work.terms.push(t);
                self.work.idx = self.work.terms.len() - 1;
                self.action("pty")?;
            }
            "shell" => self.shell_action(s)?,
            "ptysplit" => {
                self.work.arrange();
                self.action("ptyspawn")?;
                self.work.split();
            }
            "ptyone" => {
                self.work.alone();
                self.action("pty")?;
            }
            "ptylist" => {
                let mut items = vec![
                    ("Terminal nou".into(), "ptynew".into()),
                    ("Terminal nou cu alt shell…".into(), "shell:profiles".into()),
                    ("Comenzile încheiate și rezultatul lor".into(), "shell:list".into()),
                ];
                if !self.work.terms.is_empty() {
                    items.push(("Terminal nou, alături de acesta".into(), "ptysplit".into()));
                }
                if self.work.panes.len() > 1 {
                    items.push(("Arată numai terminalul activ".into(), "ptyone".into()));
                }
                for (i, t) in self.work.terms.iter().enumerate() {
                    items.push((
                        format!(
                            "Terminal {} · PID {} · {}",
                            i + 1,
                            t.pid().unwrap_or_default(),
                            if t.alive { "activ" } else { "închis" }
                        ),
                        format!("pty:{i}"),
                    ))
                }
                self.menu("Terminale", items)
            }
            "pty" => {
                if self.work.terms.is_empty() {
                    self.action("ptynew")?
                } else {
                    if !s.is_empty() {
                        self.work.idx = number(s)?
                    }
                    self.focus = "pty".into();
                    self.console = "pty".into();
                    self.show_dock = true;
                }
            }
            "ptyclose" => {
                if !self.work.terms.is_empty() {
                    self.menu(
                        "Închiderea oprește sesiunea",
                        vec![
                            ("Păstrează".into(), "dismiss".into()),
                            ("Încheie sesiunea".into(), "ptydrop".into()),
                        ],
                    )
                }
            }
            "ptydrop" => {
                self.work.close();
                if self.work.terms.is_empty() {
                    self.action("output")?
                }
            }
            "cmd" => self.ask(key, "Comenzi · scrie pentru filtrare", ""),
            "quick" => self.ask(key, "Deschide un fișier", ""),
            "new" => self.ask(key, "Cale nouă în proiect · salvează cu Ctrl+S", ""),
            "rename" => self.ask(key, "Redenumire în proiect", &self.doc().name.clone()),
            "find" | "search" => self.ask(
                key,
                if key == "find" {
                    "Caută în fișier · F3 pentru următorul rezultat"
                } else {
                    "Caută în proiectul salvat"
                },
                &self.doc().selected().chars().take(100).collect::<String>(),
            ),
            "replace" => self.ask(key, "Înlocuiește în fișierele salvate · vechi => nou", ""),
            "goto" => self.ask(key, "Numărul liniei", ""),
            "next" => {
                let pattern = self.find.clone();
                ensure!(self.doc_mut().find(&pattern), "Nicio potrivire");
                self.reveal();
            }
            "bookmark" => {
                let d = self.doc();
                let v = (d.name.clone(), d.pos(d.cursor).0);
                if let Some(i) = self.state.bookmarks.iter().position(|k| k == &v) {
                    self.state.bookmarks.remove(i);
                } else {
                    self.state.bookmarks.push(v);
                }
            }
            "mark" => {
                let (f, n) = self.state.bookmarks[number(s)?].clone();
                self.open(&f)?;
                self.goto(n)
            }
            "problems" => {
                self.matches = diagnostics(&self.files, &self.root);
                self.action("matches")?;
            }
            "forgeplot" => {
                self.watch = Some(forge_watch::Watch::start(&self.root, &self.doc().name)?);
                self.console = "forgeplot".into();
                self.focus = "editor".into();
                self.show_dock = true;
                self.console_scroll = 0;
            }
            "clear" if self.console == "forgeplot" => {
                self.watch = None;
                self.console = "output".into();
            }
            "resources" | "matches" | "output" => {
                self.work.quickfix = None;
                self.focus = "editor".into();
                self.show_dock = true;
                self.console = key.into();
                self.console_scroll = 0;
            }
            "nextresult" | "prevresult" => {
                let count = self.matches.len();
                ensure!(count > 0, "Lista rezultatelor e goală");
                let next = match self.work.quickfix {
                    Some(i) if key == "nextresult" => (i + 1) % count,
                    Some(i) => (i + count - 1) % count,
                    None => 0,
                };
                self.action(&format!("match:{next}"))?;
            }
            "match" => {
                let idx = number(s)?;
                self.work.quickfix = Some(idx);
                let (f, n, _) = self.matches.get(idx).context("Lista s-a schimbat")?.clone();
                self.open(&f)?;
                self.goto(n);
            }
            "clear" if self.console == "resources" => {
                self.resources = Default::default();
                self.resource_tick = None;
            }
            "clear" if self.console == "pty" => {
                if let Some(t) = self.work.terms.get_mut(self.work.idx) {
                    t.clear_scrollback();
                    t.key("CTRL:L")?
                }
            }
            "clear" => {
                if self.console == "matches" {
                    self.matches.clear()
                } else {
                    self.output.clear()
                }
            }

            "build" | "check" | "test" | "ci" | "clippy" | "fmtcheck" if !self.root.join("Cargo.toml").is_file() => self.tools_action("tasks")?,
            "check" | "build" | "fmtcheck" | "test" | "clippy" | "ci" => self.menu(
                &format!("Cargo {key} · copie offline · poate executa cod din proiect"),
                vec![
                    ("Renunță".into(), "dismiss".into()),
                    (
                        format!(
                            "Am încredere în surse. Pornește {}",
                            if key == "ci" {
                                "fmt, check, clippy, build, test"
                            } else {
                                key
                            }
                        ),
                        format!("compile:{key}"),
                    ),
                ],
            ),
            "compile" => self.start_job(s, "", None)?,
            "jobs8" => self.job_history(s.parse().unwrap_or(0))?,
            "job8" => self.job_info(s)?,
            "replay8" => self.start_job("", "", Some(s))?,
            "step" | "due" | "repeat" => self.ask(
                key,
                match key {
                    "step" => "Adaugă un pas în plan",
                    "due" => "Termen · minute urmate de descriere",
                    _ => "Repetare · minute urmate de descriere",
                },
                "",
            ),
            "resume" => self.resume_step(number(s)?)?,
            "renameplan" => self.ask(
                action,
                "Redenumește pasul",
                &self.state.steps[number(s)?].title.clone(),
            ),
            "pause" => {
                let item = &mut self.state.steps[number(s)?];
                item.paused = !item.paused;
            }
            "shiftstep" => {
                let k = number(s)?;
                if k > 0 {
                    self.state.steps.swap(k, k - 1)
                }
            }
            "stepitem" => {
                let item = self.state.steps[number(s)?].clone();
                self.menu(
                    &item.title,
                    vec![
                        (
                            if item.done {
                                "Redeschide pasul"
                            } else {
                                "Finalizează cu referință la selecția curentă"
                            }
                            .into(),
                            format!("complete:{s}"),
                        ),
                        (
                            format!("Detalii · {} alerte", item.hits),
                            format!("detail:{s}"),
                        ),
                        (
                            "Reia de la sursă și pregătește contextul".into(),
                            format!("resume:{s}"),
                        ),
                        ("Redenumește".into(), format!("renameplan:{s}")),
                        ("Mută mai sus".into(), format!("shiftstep:{s}")),
                        (
                            if item.paused {
                                "Reia alertele"
                            } else {
                                "Suspendă alertele"
                            }
                            .into(),
                            format!("pause:{s}"),
                        ),
                    ],
                )
            }
            "complete" => {
                let proof = proof(self.doc());
                let step = &mut self.state.steps[number(s)?];
                step.done = !step.done;
                step.proof = if step.done { proof } else { String::new() };
            }
            "detail" => {
                let step = &self.state.steps[number(s)?];
                self.report(&format!(
                    "{} · {}\n{} · {} alerte",
                    step.title,
                    if step.done { "Finalizat" } else { "În lucru" },
                    step.proof,
                    step.hits
                ));
                self.show_dock = true;
            }
            "note" => self.ask(key, "Decizie · nume = conținut", ""),
            "decision" => {
                let d = &self.state.decisions[number(s)?];
                let mut items = vec![("Adaugă o versiune".into(), format!("update:{s}"))];
                for (i, (_, v)) in d.versions.iter().enumerate().rev() {
                    items.push((format!("v{}   {v}", i + 1), format!("readnote:{s}:{i}")))
                }
                self.menu(&d.name.clone(), items)
            }
            "update" => self.ask(action, "Actualizează decizia", ""),
            "readnote" => {
                let (n, v) = s.split_once(':').context("Versiune necunoscută")?;
                let d = &self.state.decisions[number(n)?];
                self.report(&format!("{}\n{}", d.name, d.versions[number(v)?].1));
                self.show_dock = true;
            }
            "contextteam" => self.index_team()?,
            "clearteam" => self.team.clear_context(&self.home)?,
            "wiki" => self.index_panel("")?,
            "retrieve" => self.ask(key, "Căutare în indexul local", ""),
            "handoff" | "exportchat" => self.export_notes(key == "exportchat")?,
            "unload9" => {
                ensure!(
                    !self.ai.busy,
                    "Oprește operația AI înainte de a elibera memoria."
                );
                self.auto = false;
                self.stop_voice();
                self.ai.begin(Request::Unload)?;
            }
            "resume9" => {
                self.auto = false;
                self.ai.begin(Request::ResumeLocal)?;
            }
            "auto" => {
                ensure!(!self.offline, "Modul fără descărcări este activ");
                self.auto = false;
                self.ai.begin(Request::Recommend)?;
            }
            "candidate" => self.ask(key, "Calea către candidatul GGUF de încredere", ""),
            "promote" => self.menu(
                "Activezi candidatul verificat local?",
                vec![
                    ("Renunță".into(), "dismiss".into()),
                    (
                        "Încarcă și păstrează modelul precedent".into(),
                        "promoteapproved".into(),
                    ),
                ],
            ),
            "promoteapproved" => {
                self.auto = false;
                self.ai.begin(Request::Promote(self.state.limits))?;
            }
            "eval" | "compare" => self.ask(
                key,
                "Fișier JSONL de evaluare din proiect · sau scrie „inclus”",
                "inclus",
            ),
            "import" => self.ask(
                key,
                "Calea absolută către un fișier GGUF local de încredere",
                "",
            ),
            "previous" => {
                self.auto = false;
                self.ai.begin(Request::Revert)?;
            }
            "stop" => {
                if let Some(ch) = self.state.chats.get_mut(self.job_session) {
                    for j in &mut ch.queue {
                        j.redirect = false;
                    }
                }
                self.auto = false;
                if self.ai.busy {
                    self.ai.cancel()
                } else {
                    self.agent_stopped("Lucrul agentului a fost oprit.");
                }
            }
            "metrics" => {
                self.report(&self.talk.metrics());
                self.report(&measure::display(&self.state.traces));
                let mut out = format!(
                    "{} răspunsuri locale\nIntrare   Ieșire   Primul token   Durată",
                    self.state.metrics.len()
                );
                for [a, b, c, d] in self.state.metrics.iter().rev().take(100) {
                    out.push_str(&format!("\n{a:>7}  {b:>7}   {c:>8} ms    {d:>6} ms"))
                }
                self.report(&out);
                self.show_dock = true;
            }
            "size+" => self.state.font = (self.state.font + 1).min(24),
            "size-" => self.state.font = (self.state.font - 1).max(11),
            "think" => self.state.think = !self.state.think,
            "fullprompt" => {
                ensure!(!self.ai.busy && !self.team.working(), "Așteaptă finalul lucrului curent, apoi schimbă promptul.");
                self.state.full_prompt = !self.state.full_prompt;
                master::set_full(self.state.full_prompt);
                self.persist()?;
                if self.ai.active.is_empty() {
                    self.notice = "Modul promptului se aplică la următoarea încărcare".into();
                } else {
                    self.team.model(&self.home, None)?;
                    self.ai.begin(Request::Reload)?;
                }
            }
            "reduce" => self.state.reduced = !self.state.reduced,
            "person" => {
                self.state.letter = !self.state.letter;
                self.persist()?;
            }
            "automodel" => {
                self.state.no_model = !self.state.no_model;
                self.auto = !self.state.no_model && !self.offline && self.ai.active.is_empty();
            }
            "modal" => {
                self.state.modal = usize::from(self.state.modal == 0);
                self.insert = false;
                self.recording = false;
                self.focus = "editor".into();
            }
            "dialogue" => {
                self.dialogue = !self.dialogue;
                self.state.show_assistant = true;
                self.focus = "chat".into();
                self.chat_scroll = 0;
            }
            "brand" => {
                if self.talk.active() {
                    self.dialogue = true;
                    return Ok(());
                }
                self.brand = true;
                self.started = Instant::now();
            }
            _ => (),
        }
        Ok(())
    }
    /// The half under the pointer becomes the one with the caret.
    pub(crate) fn face(&mut self, x: f64, y: f64) {
        let half = self.areas.iter().position(|(r, _)| r.has(x, y));
        if let (Some((other, right)), Some(i)) = (self.twin, half) {
            if self.areas.len() == 2 && (i == 1) != right {
                let top = std::mem::replace(&mut self.doc_mut().top, other);
                self.twin = Some((top, !right));
            }
        }
    }
    fn position(&mut self, x: f64, y: f64, extend: bool) {
        if !extend {
            self.face(x, y);
        }
        for (r, id) in self.areas.clone() {
            if r.has(x, y) && id < self.docs.len() {
                if self.active != id {
                    self.activate(id)
                }
                let lh = (self.state.font as f64 * 1.53).round();
                let dy = ((y - r.1) / lh) as usize;
                let col = ((x - r.0) / self.logfont).round() as usize;
                let d = self.doc_mut();
                let visible = d.visible();
                let idx = visible.partition_point(|p| *p < d.top);
                let row = visible.get(idx + dy).copied().unwrap_or(d.rows.len() - 1);
                d.go(d.at(row, d.horizontal + col), extend);
                self.focus = "editor".into();
                self.drag = true;
                self.dirty();
                break;
            }
        }
    }
    fn paste_text(&mut self, text: &str) {
        let clean = text.replace("\r\n", "\n").replace(['\r', '\0'], "");
        if let Some(q) = &mut self.query {
            if q.kind != "choose" {
                q.text
                    .extend(clean.chars().filter(|x| !x.is_control()).take(4096));
                self.candidates()
            }
        } else if self.focus == "chat" {
            self.state
                .active_mut()
                .draft
                .extend(clean.chars().take(24000))
        } else if self.viewer.is_none() {
            self.stroke(Stroke::Edit(clean, 0));
            self.reveal();
        }
        self.dirty()
    }
    fn perform(&mut self, step: &Stroke) {
        match step {
            Stroke::Move(direction, select) => self.doc_mut().navigate(direction, *select),
            Stroke::Edit(text, delete) => self.doc_mut().edit(text, *delete),
        }
    }
    fn replay(&mut self, steps: Vec<Stroke>) {
        if steps.is_empty() {
            return;
        }
        let fold = self.doc_mut().group_start();
        for step in &steps {
            self.perform(step);
        }
        fold(self.doc_mut());
    }
    fn stroke(&mut self, step: Stroke) {
        if self.state.modal != 0 {
            if self.recording && !push_bounded(&mut self.macro_keys, &step) {
                self.recording = false;
                self.notice = "Macrocomanda a depășit limita și a fost anulată".into();
            }
            if self.insert {
                if let Some(changes) = &mut self.insertion {
                    if !push_bounded(changes, &step) {
                        self.insertion = None;
                        self.last_cmd.clear();
                    }
                }
            } else if matches!(step, Stroke::Edit(..)) {
                self.last_cmd.clear();
                push_bounded(&mut self.last_cmd, &step);
            }
        }
        self.perform(&step);
    }
    fn end_insert(&mut self) {
        if let Some(steps) = self.insertion.take() {
            if steps.iter().any(|s| matches!(s, Stroke::Edit(..))) {
                self.last_cmd = steps;
            }
        }
        self.insert = false;
    }
    fn modal_key(&mut self, c: char) {
        match c {
            'q' => {
                self.recording = !self.recording;
                if self.recording {
                    self.macro_keys.clear();
                }
            }
            'i' | 'a' => {
                self.insert = true;
                self.insertion = Some(vec![]);
                if c == 'a' {
                    self.stroke(Stroke::Move("right", false));
                }
            }
            'h' | 'l' | 'k' | 'j' | '0' | '$' | 'g' | 'G' => self.stroke(Stroke::Move(
                match c {
                    'h' => "left",
                    'l' => "right",
                    'k' => "up",
                    'j' => "down",
                    '0' => "home",
                    '$' => "end",
                    'g' => "first",
                    _ => "last",
                },
                false,
            )),
            'x' => self.stroke(Stroke::Edit(String::new(), 1)),
            'u' => {
                if self.recording {
                    self.recording = false;
                    self.macro_keys.clear();
                    self.notice = "Undo a anulat înregistrarea".into();
                }
                self.doc_mut().undo(false)
            }
            '@' if !self.recording => self.replay(self.macro_keys.clone()),
            '.' => {
                let steps = self.last_cmd.clone();
                if self.recording {
                    for step in &steps {
                        if !push_bounded(&mut self.macro_keys, step) {
                            self.recording = false;
                            break;
                        }
                    }
                }
                self.replay(steps)
            }
            _ => (),
        }
    }

    #[allow(non_upper_case_globals)]
    pub fn input(&mut self, desktop: &mut Desktop, e: Event) -> Result<()> {
        if matches!(&e, Event::Key(sym,_,_) if *sym==XK_Escape) && self.talk.active() {
            self.stop_voice();
            self.brand = false;
            self.notice = "Voce oprită".into();
            return Ok(());
        }
        if matches!(e, Event::Close) {
            self.close();
            return Ok(());
        }
        if self.dialogue && self.query.is_none() && self.pending.is_none() {
            if let Event::Key(sym, _, mods) = &e {
                match *sym {
                    XK_Escape => {
                        self.dialogue = false;
                        return Ok(());
                    }
                    XK_F4 if mods & 8 == 0 => return self.action("mic"),
                    XK_F7 if mods & 4 != 0 => return self.action("dialogue"),
                    XK_F7 => {
                        return self.action(if self.talk.active() {
                            "silence"
                        } else {
                            "dialog"
                        })
                    }
                    XK_F9 => return self.action("pauseaudio"),
                    _ => return Ok(()),
                }
            }
            if matches!(e, Event::Paste(..)) {
                return Ok(());
            }
        }
        if self.brand {
            if matches!(e, Event::Click(..) | Event::Key(..)) {
                self.brand = false;
            }
            return Ok(());
        }
        match e {
            Event::Move(x, y, down) => {
                self.mx = x;
                self.my = y;
                if self.team.motion(x, y, down) {
                    return Ok(());
                }
                if self.work.motion(x, y, down) {
                    return Ok(());
                }
                if self.drag && down {
                    self.position(x, y, true)
                }
            }
            Event::Up => {
                self.drag = false;
                self.work.release();
                if let Some(key) = self
                    .team
                    .release()
                    .filter(|_| self.team.visible && self.pending.is_none() && self.query.is_none())
                {
                    self.action(&key)?;
                }
            }
            Event::Click(x, y, button, mods) => {
                let target = self
                    .hit
                    .iter()
                    .rev()
                    .find(|(r, _)| r.has(x, y))
                    .map(|(_, cmd)| cmd.clone())
                    .unwrap_or_default();
                if button == 1
                    && self.pending.is_none()
                    && self.query.is_none()
                    && self.team.grab(x, y, &target)
                {
                    self.drag = false;
                    return Ok(());
                }
                if target == "pty" && self.work.pointer(x, y, button, mods)? {
                    self.focus = "pty".into();
                    return Ok(());
                }
                if button == 4 || button == 5 {
                    if self.team.visible && self.pending.is_none() && self.query.is_none() {
                        self.team.wheel(button == 4);
                        return Ok(());
                    }
                    if self.viewer.is_some() && target.starts_with("view") {
                        return self.page_view(match (mods & 4 != 0, button == 4) {
                            (true, true) => "larger",
                            (true, false) => "smaller",
                            (_, true) => "up",
                            _ => "down",
                        });
                    }
                    if target.starts_with("preview") {
                        return self.preview_action(if button == 4 { "up" } else { "down" });
                    }
                    if self.impact.is_some() && target.starts_with("impact") {
                        return self.impact_action(if button == 4 { "up" } else { "down" });
                    }
                    let up = button == 4;
                    if self.pending.is_none() && self.query.is_none() {
                        self.face(x, y);
                    }
                    if let Some(p) = &mut self.pending {
                        p.top = scroll(p.top, up, 4)
                    } else if let Some(q) = &mut self.query {
                        q.selected = scroll(q.selected, up, 1).min(q.items.len().saturating_sub(1))
                    } else if let Some((_, id)) = self.areas.iter().find(|(r, _)| r.has(x, y)) {
                        if let Some(d) = self.docs.get_mut(*id) {
                            d.top = scroll(d.top, up, 3).min(d.rows.len().saturating_sub(1));
                        }
                    } else if self.hit.iter().any(|(r, c)| c == "chatarea" && r.has(x, y)) {
                        self.chat_scroll = scroll(self.chat_scroll, !up, 4)
                    } else if self.hit.iter().any(|(r, c)| c == "dockarea" && r.has(x, y)) {
                        self.console_scroll = scroll(
                            self.console_scroll,
                            if self.console == "matches" { up } else { !up },
                            3,
                        )
                    } else {
                        self.side_scroll = scroll(self.side_scroll, up, 4)
                    }
                } else if button == 1 {
                    if target.starts_with("source:") {
                        self.position(x, y, mods & 1 != 0)
                    } else if self.pending.is_some() {
                        if matches!(&*target, "apply" | "decline" | "aside") {
                            self.action(&target)?
                        }
                    } else if self.query.is_some() {
                        if target.starts_with("select:") {
                            self.action(&target)?
                        }
                    } else if !target.is_empty() {
                        self.action(&target)?
                    }
                } else if button == 3 && self.pending.is_none() && self.query.is_none() {
                    self.action("cmd")?
                }
            }
            Event::Paste(text) => {
                if self.team.visible && self.query.is_none() {
                    return Ok(());
                }
                if self.pending.is_none()
                    && self.query.is_none()
                    && self.focus == "pty"
                    && self.console == "pty"
                    && self.show_dock
                {
                    return self.work.terms[self.work.idx].paste(&text);
                }
                if self.pending.is_none() {
                    self.paste_text(&text)
                }
            }
            Event::Key(sym, text, mods) => self.key(desktop, sym, &text, mods)?,
            _ => (),
        }
        Ok(())
    }

    #[allow(non_upper_case_globals)]
    fn key(&mut self, desktop: &mut Desktop, sym: u32, text: &str, mods: u32) -> Result<()> {
        let ctrl = mods & 4 != 0;
        let shift = mods & 1 != 0;
        let c = char::from_u32(sym).unwrap_or_default().to_ascii_lowercase();
        let enter = matches!(sym, XK_Return | XK_KP_Enter);
        if self.team.visible && self.query.is_none() && self.pending.is_none() {
            match sym {
                XK_Escape => self.team_action("hide")?,
                _ if ctrl && shift && c == 'p' => self.team_action("sources")?,
                XK_Left => self.team_action("prev")?,
                XK_Right => self.team_action("next")?,
                XK_Return | XK_KP_Enter => self.team_action("zoom")?,
                XK_Up => self.team.scroll = self.team.scroll.saturating_sub(1),
                XK_Down => self.team.scroll += 1,
                _ => (),
            }
            return Ok(());
        }
        if let Some(p) = &mut self.pending {
            match sym {
                XK_Escape => self.action("decline")?,
                XK_Page_Up => p.top = p.top.saturating_sub(20),
                XK_Page_Down => p.top += 20,
                XK_Up => p.top = p.top.saturating_sub(1),
                XK_Down => p.top += 1,
                _ => (),
            }
            return Ok(());
        }
        if self.query.is_none() && self.merge.is_some() {
            match sym {
                XK_Escape => self.merge_action("close")?,
                XK_Page_Up => self.merge_action("up")?,
                XK_Page_Down => self.merge_action("down")?,
                XK_Left => self.merge_action("previous")?,
                XK_Right => self.merge_action("next")?,
                XK_Return => self.merge_action("preview")?,
                _ => {}
            }
            return Ok(());
        }
        if self.query.is_none() && self.focus == "pty" && self.console == "pty" && self.show_dock {
            return self.work.terminal_key(desktop, sym, text, mods);
        }
        if self.query.is_none() && self.impact.is_some() && self.focus == "editor" {
            match sym {
                XK_Escape => self.impact = None,
                XK_Up => self.impact_action("up")?,
                XK_Down => self.impact_action("down")?,
                _ => {}
            }
            self.dirty();
        }
        if self.query.is_none() && self.viewer.is_some() && self.focus == "editor" {
            match sym {
                XK_Escape => self.viewer = None,
                XK_Right => self.page_view("right")?,
                XK_Left => self.page_view("left")?,
                XK_Up => self.page_view("up")?,
                XK_Down => self.page_view("down")?,
                XK_Page_Up => self.page_view("previous")?,
                XK_Page_Down => self.page_view("next")?,
                XK_plus | XK_equal | XK_KP_Add => self.page_view("larger")?,
                XK_minus | XK_KP_Subtract => self.page_view("smaller")?,
                XK_0 => self.page_view("fit")?,
                _ => (),
            }
            return Ok(());
        }
        if ctrl && c == 'v' {
            desktop.paste();
            return Ok(());
        }
        if let Some(q) = &mut self.query {
            if enter {
                return self.submit();
            }
            match sym {
                XK_Escape => self.query = None,
                XK_Up | XK_Down => {
                    q.selected =
                        scroll(q.selected, sym == XK_Up, 1).min(q.items.len().saturating_sub(1))
                }
                XK_BackSpace => {
                    q.text.pop();
                    self.candidates()
                }
                _ if q.kind != "choose" => {
                    if ctrl && c == 'a' {
                        q.text.clear()
                    } else {
                        q.text.extend(text.chars().filter(|v| !v.is_control()))
                    }
                    self.candidates()
                }
                _ => (),
            }
            return Ok(());
        }
        if sym == XK_Escape {
            if self.ai.busy && !self.insert {
                self.action("stop")?
            } else {
                self.focus = "editor".into();
                self.end_insert();
                let pos = self.doc().cursor;
                self.doc_mut().go(pos, false);
                self.doc_mut().leave_snippet();
            }
            return Ok(());
        }
        if mods & 8 != 0 && !ctrl {
            let key = if shift {
                format!("shift+{c}")
            } else {
                c.to_string()
            };
            if let Some(action) = self.state.keys.get(&key).cloned() {
                if commands().iter().any(|(_, cmd)| *cmd == action) {
                    return self.action(&action);
                }
            }
        }
        if sym == XK_F4 && !ctrl && mods & 8 == 0 {
            return self.action("mic");
        }
        if sym == XK_F7 && ctrl {
            return self.action("dialogue");
        }
        if sym == XK_F7 && !ctrl {
            return self.action(if self.talk.active() {
                "silence"
            } else {
                "dialog"
            });
        }
        if sym == XK_F5 {
            return self.action(if shift {
                "debug:stop"
            } else {
                "debug:continue"
            });
        }
        if sym == XK_F10 {
            return self.action("debug:next");
        }
        if sym == XK_F11 {
            return self.action(if shift {
                "debug:stepOut"
            } else {
                "debug:stepIn"
            });
        }
        if sym == XK_F9 && !ctrl {
            return self.action(if self.talk.active() || self.focus == "chat" {
                "pauseaudio"
            } else {
                "debug:break"
            });
        }
        if sym == XK_F12 {
            return self.action(if shift {
                "lang:references"
            } else {
                "lang:definition"
            });
        }
        if sym == XK_F2 {
            return self.action("lsprename");
        }
        if sym == XK_Left && mods & 8 != 0 {
            return self.action("lang:back");
        }
        if sym == XK_space && ctrl {
            return self.action("lang:completion");
        }
        if sym == XK_F6 {
            return self.action("modal");
        }
        if sym == XK_F8 {
            return self.action(if shift { "prevresult" } else { "nextresult" });
        }
        if sym == XK_F3 {
            return self.action("next");
        }
        if ctrl {
            let act = match c {
                'j' => "focus",
                's' if shift => "saveall",
                's' => "save",
                'p' if shift => "cmd",
                'p' => "quick",
                'f' if shift => "search",
                'f' => "find",
                'n' => "new",
                'g' => "goto",
                'm' => "bookmark",
                'w' => "closecurrent",
                'b' if shift => "check",
                'b' => "toggle",
                '\x60' => "dock",
                '\\' => "split",
                '+' | '=' => "size+",
                '-' => "size-",
                _ => "",
            };
            if !act.is_empty() {
                return self.action(act);
            }
        }
        if self.focus == "chat" {
            let draft = &mut self.state.active_mut().draft;
            if enter && !shift {
                return self.action(if ctrl && self.ai.busy {
                    "adjust"
                } else {
                    "send"
                });
            }
            if enter {
                draft.push('\n')
            } else if sym == XK_BackSpace {
                draft.pop();
            } else if ctrl && c == 'c' {
                desktop.copy(draft.clone())
            } else if ctrl && c == 'x' {
                desktop.copy(std::mem::take(draft))
            } else if !ctrl {
                draft.extend(text.chars().filter(|v| !v.is_control()))
            }
            self.dirty();
            return Ok(());
        }
        if self.viewer.is_some() || self.impact.is_some() {
            return Ok(());
        }
        if ctrl {
            match c {
                'a' => {
                    let d = self.doc_mut();
                    d.go(0, false);
                    d.go(d.text.len(), true)
                }
                'c' | 'x' => {
                    if !self.doc().selected().is_empty() {
                        desktop.copy(self.doc().selected().into());
                        if c == 'x' {
                            self.doc_mut().edit("", 0)
                        }
                    }
                }
                'z' => self.doc_mut().undo(shift),
                'y' => self.doc_mut().undo(true),
                'd' => self.doc_mut().select_more(false),
                'l' if shift => self.doc_mut().select_more(true),
                _ if sym == XK_Home => self.stroke(Stroke::Move("first", shift)),
                _ if sym == XK_End => self.stroke(Stroke::Move("last", shift)),
                _ if sym == XK_Tab => self.activate((self.active + 1) % self.docs.len()),
                _ => (),
            }
        } else {
            let nav = match sym {
                XK_Left => "left",
                XK_Right => "right",
                XK_Up => "up",
                XK_Down => "down",
                XK_Home => "home",
                XK_End => "end",
                XK_Page_Up => "pgup",
                XK_Page_Down => "pgdn",
                _ => "",
            };
            if !nav.is_empty() {
                self.stroke(Stroke::Move(nav, shift))
            } else if self.state.modal != 0 && !self.insert {
                if let Some(ch) = text.chars().next() {
                    self.modal_key(ch)
                }
            } else if enter {
                let d = self.doc();
                let start = d.start(d.pos(d.cursor).0);
                let prefix = &d.text[start..d.cursor];
                let mut v = String::from("\n");
                v.extend(prefix.chars().take_while(|c| c.is_whitespace()));
                if prefix.trim_end().ends_with('{') {
                    v.push_str("    ")
                }
                self.stroke(Stroke::Edit(v, 0))
            } else if matches!(sym, XK_Tab | XK_ISO_Left_Tab) && self.doc_mut().next_stop(shift || sym == XK_ISO_Left_Tab) {
                // The caret moved to another place of the snippet.
            } else {
                let (v, direction) = match sym {
                    XK_BackSpace => (String::new(), -1),
                    XK_Delete => (String::new(), 1),
                    XK_Tab => ("    ".into(), 0),
                    _ => (
                        text.chars().filter(|v| !v.is_control()).collect::<String>(),
                        0,
                    ),
                };
                if !v.is_empty() || direction != 0 {
                    self.stroke(Stroke::Edit(v, direction));
                }
            }
        }
        self.reveal();
        self.dirty();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modal_replay_preserves_unicode_navigation_and_one_undo() -> Result<()> {
        struct Dir(PathBuf);
        impl Drop for Dir {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let tmp = Dir(std::env::temp_dir().join(format!("argus-modal-{}", unique())));
        directory(&tmp.0)?;
        atomic(&tmp.0.join("main.rs"), "țară\nmunte\n".as_bytes())?;
        let mut app = App::new(tmp.0.clone(), true, true)?;
        app.open("main.rs")?;
        app.state.modal = 1;
        app.keymap("shift+r = recent")?;
        assert_eq!(app.state.keys["shift+r"], "recent");
        assert!(app.keymap("ctrl+r = recent").is_err());
        app.modal_key('q');
        app.modal_key('i');
        app.stroke(Stroke::Move("home", false));
        app.stroke(Stroke::Edit("ăi ".into(), 0));
        app.stroke(Stroke::Move("end", false));
        app.stroke(Stroke::Edit("!".into(), 0));
        app.end_insert();
        app.modal_key('q');
        let orig = app.doc().text.clone();
        assert_eq!(orig, "ăi țară!\nmunte\n");
        app.modal_key('j');
        app.modal_key('@');
        assert_eq!(app.doc().text, "ăi țară!\năi munte!\n");
        app.modal_key('u');
        assert_eq!(app.doc().text, orig);
        app.modal_key('.');
        assert_eq!(app.doc().text, "ăi țară!\năi munte!\n");
        app.modal_key('u');
        assert_eq!(app.doc().text, orig);
        Ok(())
    }
}
