//! What a change would touch, seen before the change. The scan reads saved
//! files, separates code from comments and strings, and follows one more step:
//! the functions around each use and the places that call them.
use super::*;
use render::{label, line, pop, route};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver},
    Arc,
};
const MAX_FILE: u64 = 1_500_000;
const MAX_SITES: usize = 4000;
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Kind {
    Definition,
    Import,
    Call,
    Use,
    Text,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Definition => "definiție",
            Self::Import => "import",
            Self::Call => "apel",
            Self::Use => "folosire",
            Self::Text => "text sau comentariu",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Site {
    pub at: usize,
    pub row: usize,
    pub line: String,
    pub kind: Kind,
    pub test: bool,
    /// The function around this place, when it can be told from the text.
    pub inside: String,
}
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub file: String,
    pub sites: Vec<Site>,
}
#[derive(Default)]
pub struct Map {
    pub symbol: String,
    /// Files that name the symbol.
    pub direct: Vec<Node>,
    /// Files that only call functions built on the symbol.
    pub indirect: Vec<Node>,
    pub reasons: Vec<String>,
    pub scanned: usize,
    pub skipped: usize,
    pub partial: bool,
    pub selected: usize,
    pub scroll: usize,
    pub check: String,
}
fn ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
pub fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.chars().all(ident)
        && !name.starts_with(|c: char| c.is_ascii_digit())
}
/// The identifier around a byte position.
pub fn places(n: usize) -> String {
    if n == 1 {
        "1 loc".into()
    } else {
        format!("{n} locuri")
    }
}
fn word_at(text: &str, at: usize) -> Option<String> {
    let at = at.min(text.len());
    if !text.is_char_boundary(at) {
        return None;
    }
    let start = text[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| ident(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = text[at..]
        .char_indices()
        .find(|(_, c)| !ident(*c))
        .map_or(text.len(), |(i, _)| at + i);
    valid(&text[start..end]).then(|| text[start..end].into())
}
/// Ranges of comments and strings. The rules cover the common languages, so a
/// name in a message is reported as text and is never renamed silently.
fn quiet(text: &str, file: &str) -> Vec<std::ops::Range<usize>> {
    let ext = file.rsplit('.').next().unwrap_or("");
    let hash = matches!(
        ext,
        "py" | "sh" | "bash" | "rb" | "toml" | "yml" | "yaml" | "pl" | "r" | "cmake" | "mk" | "conf"
    ) || matches!(draw::leaf(file), "Makefile" | "Dockerfile" | "CMakeLists.txt");
    let dash = matches!(ext, "sql" | "lua" | "hs");
    let slash = !hash && !dash || ext == "sql";
    let prose = matches!(ext, "md" | "txt" | "rst" | "adoc" | "csv");
    if prose {
        return vec![0..text.len()];
    }
    let b = text.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    let close = |from: usize, end: &[u8]| {
        b[from..]
            .windows(end.len())
            .position(|w| w == end)
            .map_or(b.len(), |n| from + n + end.len())
    };
    while i < b.len() {
        let rest = &b[i..];
        let end = if slash && rest.starts_with(b"//")
            || hash && b[i] == b'#'
            || dash && rest.starts_with(b"--")
        {
            rest.iter().position(|c| *c == b'\n').map_or(b.len(), |n| i + n)
        } else if slash && rest.starts_with(b"/*") {
            close(i + 2, b"*/")
        } else if matches!(ext, "html" | "xml" | "svg" | "vue") && rest.starts_with(b"<!--") {
            close(i + 4, b"-->")
        } else if ext == "py" && (rest.starts_with(b"\"\"\"") || rest.starts_with(b"'''")) {
            close(i + 3, &rest[..3])
        } else if ext == "rs" && b[i] == b'r' && (i == 0 || !ident(b[i - 1] as char)) {
            let marks = rest[1..].iter().take_while(|c| **c == b'#').count();
            if rest.get(1 + marks) != Some(&b'"') {
                i += 1;
                continue;
            }
            let mut end = vec![b'"'];
            end.resize(marks + 1, b'#');
            close(i + 2 + marks, &end)
        } else if b[i] == b'\'' && ext == "rs" {
            // A lifetime is not a character literal.
            let after = text[i + 1..].chars().next();
            match after {
                Some('\\') => close(i + 3, b"'"),
                Some(c) if text[i + 1 + c.len_utf8()..].starts_with('\'') => i + c.len_utf8() + 2,
                _ => {
                    i += 1;
                    continue;
                }
            }
        } else if matches!(b[i], b'"' | b'\'' | b'`') {
            let mark = b[i];
            let mut j = i + 1;
            while j < b.len() && b[j] != mark {
                if b[j] == b'\\' {
                    j += 1;
                } else if b[j] == b'\n' && mark != b'`' && ext != "rs" {
                    break;
                }
                j += 1;
            }
            (j + 1).min(b.len())
        } else {
            i += 1;
            continue;
        };
        out.push(i..end.max(i + 1));
        i = end.max(i + 1);
    }
    out
}
const DEFINES: &[&str] = &[
    "fn", "struct", "enum", "trait", "type", "const", "static", "mod", "union", "class", "def",
    "function", "let", "var", "val", "interface", "func", "macro_rules!", "#define", "namespace",
    "record", "object", "fun",
];
fn definition(line: &str) -> Option<&str> {
    let mut words = line.split(|c: char| c.is_whitespace() || c == '(' || c == '<');
    while let Some(w) = words.next() {
        if matches!(w, "fn" | "def" | "function" | "func" | "fun") {
            let name = words.find(|w| !w.is_empty())?;
            let end = name.find(|c| !ident(c)).unwrap_or(name.len());
            return valid(&name[..end]).then_some(&name[..end]);
        }
    }
    None
}
/// Every whole-word occurrence of the names in one file.
pub fn scan(text: &str, file: &str, names: &BTreeSet<String>) -> Vec<(String, Site)> {
    if !names.iter().any(|n| text.contains(n.as_str())) {
        return vec![];
    }
    let quiet = quiet(text, file);
    let test_file = file.split(['/', '\\']).any(|p| {
        let p = p.to_ascii_lowercase();
        p == "tests" || p == "test" || p.contains("_test") || p.contains("test_") || p.contains(".test.")
            || p.contains(".spec.") || p.contains("tests.")
    });
    let mut out = vec![];
    let mut at = 0;
    let mut block = 0;
    let mut in_test = false;
    let mut scope: Vec<(usize, String)> = vec![];
    for (row, raw) in text.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        let body = line.trim_start();
        let indent = line.len() - body.len();
        let muted = |p: usize, block: &mut usize| {
            while quiet.get(*block).is_some_and(|r| r.end <= p) {
                *block += 1;
            }
            quiet.get(*block).is_some_and(|r| r.start <= p)
        };
        if !body.is_empty() && !muted(at + indent, &mut block) {
            if body.starts_with("#[cfg(test)]") {
                in_test = true;
            }
            if !body.starts_with(['}', ')', ']', '{']) {
                while scope.last().is_some_and(|(n, _)| *n >= indent) {
                    scope.pop();
                }
            }
            if let Some(name) = definition(body) {
                scope.push((indent, name.into()));
            }
        }
        let mut from = 0;
        while let Some(start) = line[from..].find(ident).map(|n| from + n) {
            let end = line[start..]
                .find(|c| !ident(c))
                .map_or(line.len(), |n| start + n);
            from = end;
            let word = &line[start..end];
            if !names.contains(word) {
                continue;
            }
            let before = line[..start].trim_end();
            let last = before.rsplit(char::is_whitespace).next().unwrap_or("");
            let after = line[end..].trim_start();
            let kind = if muted(at + start, &mut block) {
                Kind::Text
            } else if DEFINES.contains(&last) || last == "mut" && before.contains("let") {
                Kind::Definition
            } else if ["use ", "pub use ", "pub(crate) use ", "import ", "from ", "#include", "require", "export {"]
                .iter()
                .any(|p| body.starts_with(p))
            {
                Kind::Import
            } else if after.starts_with('(') || after.starts_with("::<") || after.starts_with("!(") {
                Kind::Call
            } else {
                Kind::Use
            };
            let inside = scope
                .iter()
                .rev()
                .find(|(_, n)| n != word || kind != Kind::Definition)
                .map(|(_, n)| n.clone())
                .unwrap_or_default();
            out.push((
                word.to_owned(),
                Site {
                    at: at + start,
                    row,
                    line: body.chars().take(180).collect(),
                    kind,
                    test: test_file || in_test,
                    inside,
                },
            ));
        }
        at += raw.len();
    }
    out
}
fn read_source(root: &Path, name: &str) -> Option<String> {
    let path = safe(root, name).ok()?;
    let meta = path.symlink_metadata().ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.iter().take(4096).any(|b| *b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}
pub fn build(root: &Path, files: &[String], symbol: &str, stop: &AtomicBool) -> Result<Map> {
    ensure!(valid(symbol), "Pune cursorul pe un nume din cod");
    let mut map = Map {
        symbol: symbol.into(),
        ..Default::default()
    };
    let names = BTreeSet::from([symbol.to_owned()]);
    let mut total = 0;
    for f in files {
        ensure!(!stop.load(Ordering::Acquire), "Analiză oprită");
        let Some(text) = read_source(root, f) else {
            map.skipped += 1;
            continue;
        };
        map.scanned += 1;
        let sites = scan(&text, f, &names).into_iter().map(|s| s.1).collect::<Vec<_>>();
        if sites.is_empty() {
            continue;
        }
        total += sites.len();
        map.direct.push(Node {
            file: f.clone(),
            sites,
        });
        if total > MAX_SITES {
            map.partial = true;
            break;
        }
    }
    ensure!(!map.direct.is_empty(), "„{symbol}” nu apare în fișierele salvate");
    // Second step: callers of the functions that contain a use of the symbol.
    let around = map
        .direct
        .iter()
        .flat_map(|n| &n.sites)
        .filter(|s| !s.test && matches!(s.kind, Kind::Call | Kind::Use))
        .map(|s| s.inside.clone())
        .filter(|n| n.len() > 3 && n != symbol && n != "main")
        .collect::<BTreeSet<_>>();
    if !around.is_empty() && !map.partial {
        let mut defined = BTreeMap::<String, usize>::new();
        let mut calls = vec![];
        for f in files {
            ensure!(!stop.load(Ordering::Acquire), "Analiză oprită");
            let Some(text) = read_source(root, f) else {
                continue;
            };
            let mut mine = vec![];
            for (name, site) in scan(&text, f, &around) {
                match site.kind {
                    Kind::Definition => *defined.entry(name).or_default() += 1,
                    Kind::Call => mine.push((name, site)),
                    _ => {}
                }
            }
            calls.push((f, mine));
        }
        for (f, mut mine) in calls {
            // A name defined in several places cannot be attributed safely.
            mine.retain(|(n, _)| defined.get(n) == Some(&1));
            if mine.is_empty() || map.direct.iter().any(|d| &d.file == f) {
                continue;
            }
            map.indirect.push(Node {
                file: f.clone(),
                sites: mine.into_iter().map(|m| m.1).collect(),
            });
        }
    }
    let weight = |n: &Node| {
        (
            !n.sites.iter().any(|s| s.kind == Kind::Definition),
            std::cmp::Reverse(n.sites.iter().filter(|s| s.kind != Kind::Text).count()),
        )
    };
    map.direct.sort_by_key(weight);
    map.indirect.sort_by_key(|n| std::cmp::Reverse(n.sites.len()));
    map.explain();
    Ok(map)
}
impl Map {
    fn all(&self) -> impl Iterator<Item = &Site> {
        self.direct.iter().flat_map(|n| &n.sites)
    }
    fn count(&self, f: impl Fn(&Site) -> bool) -> usize {
        self.all().filter(|s| f(s)).count()
    }
    fn explain(&mut self) {
        let definitions = self.count(|s| s.kind == Kind::Definition);
        let code = self.count(|s| !matches!(s.kind, Kind::Definition | Kind::Text));
        let tests = self.count(|s| s.test && s.kind != Kind::Text);
        let text = self.count(|s| s.kind == Kind::Text);
        let public = self
            .all()
            .any(|s| s.kind == Kind::Definition && (s.line.starts_with("pub ") || s.line.starts_with("export ")));
        let files = self
            .direct
            .iter()
            .filter(|n| n.sites.iter().any(|s| s.kind != Kind::Text))
            .count();
        let mut r = vec![format!("{code} folosiri în cod, în {files} fișiere")];
        if definitions == 0 {
            r.push("Nu am găsit definiția în proiect. Numele poate veni dintr-o bibliotecă.".into());
        }
        if definitions > 1 {
            r.push(format!("{definitions} definiții cu același nume. Verifică fiecare loc."));
        }
        if code > 0 && tests == 0 {
            r.push("Niciun test nu folosește direct acest nume.".into());
        } else if tests > 0 {
            r.push(format!("{tests} folosiri în teste. Ele arată repede dacă s-a stricat ceva."));
        }
        if public {
            r.push("Este public. Poate fi folosit și din afara proiectului.".into());
        }
        if text > 0 {
            r.push(format!("{text} apariții în texte sau comentarii. Nu se redenumesc automat."));
        }
        if !self.indirect.is_empty() {
            r.push(format!("{} fișiere depind indirect.", self.indirect.len()));
        }
        if self.partial {
            r.push("Prea multe apariții. Harta arată doar o parte.".into());
        }
        self.reasons = r;
    }
    pub fn report(&self) -> String {
        let mut s = format!("Hartă de impact · {}\n{}\n", self.symbol, self.reasons.join("\n"));
        for (title, nodes) in [("Direct", &self.direct), ("Indirect", &self.indirect)] {
            for n in nodes {
                s.push_str(&format!("\n{title} · {}\n", n.file));
                for v in n.sites.iter().take(40) {
                    s.push_str(&format!("  {}:{} · {} · {}\n", n.file, v.row + 1, v.kind.name(), v.line));
                }
            }
        }
        s
    }
    /// Replaces code occurrences only. The sources must match the scan.
    pub fn rename(&self, root: &Path, to: &str) -> Result<Vec<Change>> {
        ensure!(valid(to), "Nume nou invalid");
        ensure!(to != self.symbol, "Numele este același");
        ensure!(!self.partial, "Harta este incompletă. Restrânge proiectul.");
        let mut changes = vec![];
        for n in &self.direct {
            let places = n.sites.iter().filter(|s| s.kind != Kind::Text).collect::<Vec<_>>();
            if places.is_empty() {
                continue;
            }
            let before = read_source(root, &n.file).context("Un fișier nu mai poate fi citit")?;
            let mut after = String::with_capacity(before.len());
            let mut last = 0;
            for s in places {
                ensure!(
                    before.get(s.at..).is_some_and(|t| t.starts_with(&self.symbol)),
                    "{} s-a schimbat. Reface harta.",
                    n.file
                );
                after.push_str(&before[last..s.at]);
                after.push_str(to);
                last = s.at + self.symbol.len();
            }
            after.push_str(&before[last..]);
            changes.push(Change {
                path: n.file.clone(),
                before: Some(before),
                after: Some(after),
            });
        }
        ensure!(!changes.is_empty(), "Nu există folosiri în cod");
        ensure!(changes.len() <= 512, "Peste 512 de fișiere. Folosește un serviciu LSP.");
        Ok(changes)
    }
    fn node(&self, i: usize) -> Option<(&Node, bool)> {
        self.direct
            .get(i)
            .map(|n| (n, true))
            .or_else(|| self.indirect.get(i.checked_sub(self.direct.len())?).map(|n| (n, false)))
    }
    pub fn draw(&self, r: R, mouse: (f64, f64), t: f64, still: bool, hit: &mut Vec<Hit>) {
        const LIGHT: u32 = 0xf2f2f2;
        const DIM: u32 = 0x9d9d9d;
        let R(x, y, w, h) = r;
        hit.push((r, "impact".into()));
        label(x + 18., y + 31., &format!("Impact · {}", self.symbol), 17., 2, LIGHT, w - 420.);
        let mut right = x + w - 10.;
        for (name, action, wide) in [
            ("×", "viewclose", 32.),
            ("Raport", "impact:report", 76.),
            ("Verifică în copie", "impact:check", 146.),
            ("Redenumește", "impact:rename", 122.),
        ] {
            right -= wide + 6.;
            let b = R(right, y + 11., wide, 31.);
            let hot = b.has(mouse.0, mouse.1);
            b.fill(6., LIGHT, if hot { 0.23 } else { 0.11 });
            label(b.0 + 11., b.1 + 21., name, 13., 2, LIGHT, wide - 12.);
            hit.push((b, action.into()));
        }
        let mut top = y + 62.;
        for (i, reason) in self.reasons.iter().enumerate() {
            label(x + 18., top, reason, 13., if i == 0 { 2 } else { 0 }, if i == 0 { LIGHT } else { DIM }, w - 36.);
            top += 20.;
        }
        if !self.check.is_empty() {
            label(x + 18., top, &self.check, 13., 2, LIGHT, w - 36.);
            top += 20.;
        }
        let list_h = (h * 0.34).max(150.);
        let area = R(x + 10., top, w - 20., (y + h - list_h - top - 8.).max(80.));
        area.clip();
        let row = 46.;
        let fit = ((area.3 - 12.) / row).floor().max(1.) as usize;
        let col = area.2 / 3.;
        let origin = (area.0 + col * 0.42, area.1 + area.3 / 2.);
        let center = R(area.0 + 8., origin.1 - 27., col * 0.72, 54.);
        let place = |i: usize, column: f64, n: usize| {
            let shown = n.min(fit) as f64;
            let first = area.1 + (area.3 - shown * row) / 2.;
            R(area.0 + col * column + 8., first + i as f64 * row, col - 26., row - 9.)
        };
        for (nodes, column, base) in [(&self.direct, 1., 0), (&self.indirect, 2., self.direct.len())] {
            let skip = self.scroll.min(nodes.len().saturating_sub(fit));
            for (i, n) in nodes.iter().enumerate().skip(skip).take(fit) {
                let card = place(i - skip, column, nodes.len());
                let id = base + i;
                let on = self.selected == id;
                let from = if column == 1. {
                    (center.0 + center.2, center.1 + center.3 / 2.)
                } else {
                    (area.0 + col * 2. - 14., area.1 + area.3 / 2.)
                };
                let travel = (on && !still).then(|| (t * 0.5).fract());
                route(from, (card.0, card.1 + card.3 / 2.), on, travel);
                card.fill(8., LIGHT, if on { 0.17 } else if card.has(mouse.0, mouse.1) { 0.12 } else { 0.06 });
                card.edge(8., LIGHT, if on { 0.6 } else { 0.18 });
                label(card.0 + 11., card.1 + 16., draw::leaf(&n.file), 13., 2, LIGHT, card.2 - 20.);
                let code = n.sites.iter().filter(|s| s.kind != Kind::Text).count();
                let note = if n.sites.iter().any(|s| s.kind == Kind::Definition) && column == 1. {
                    format!("definiție · {}", places(code))
                } else if code == 0 {
                    "doar în text".into()
                } else if n.sites.iter().all(|s| s.test) {
                    format!("test · {}", places(code))
                } else {
                    places(code)
                };
                label(card.0 + 11., card.1 + 31., &note, 11.5, 0, DIM, card.2 - 20.);
                hit.push((card, format!("impact:node:{id}")));
            }
            if nodes.len() > fit {
                label(area.0 + col * column + 12., area.1 + 11., &format!("{}–{} din {}", skip + 1, (skip + fit).min(nodes.len()), nodes.len()), 11., 0, DIM, col - 20.);
            }
        }
        center.fill(9., LIGHT, 0.92);
        label(center.0 + 13., center.1 + 24., &self.symbol, 14., 2, 0x111111, center.2 - 22.);
        label(center.0 + 13., center.1 + 42., "schimbarea pornește aici", 11., 0, 0x4a4a4a, center.2 - 22.);
        pop();
        let base = y + h - list_h;
        line(x + 14., base, x + w - 14., base, LIGHT, 0.16, 1.);
        let Some((n, direct)) = self.node(self.selected) else {
            return;
        };
        label(x + 18., base + 24., &format!("{} · {}", n.file, if direct { "legătură directă" } else { "legătură indirectă" }), 13., 2, LIGHT, w - 36.);
        let list = R(x + 10., base + 33., w - 20., list_h - 40.);
        list.clip();
        for (i, s) in n.sites.iter().take((list.3 / 23.) as usize).enumerate() {
            let b = R(list.0, list.1 + i as f64 * 23., list.2, 22.);
            if b.has(mouse.0, mouse.1) {
                b.fill(4., LIGHT, 0.1);
            }
            label(b.0 + 9., b.1 + 16., &(s.row + 1).to_string(), 12., 1, DIM, 46.);
            label(b.0 + 60., b.1 + 16., s.kind.name(), 12., 2, if s.kind == Kind::Text { DIM } else { LIGHT }, 130.);
            label(b.0 + 200., b.1 + 16., &s.line, 12.5, 1, 0xd6d6d6, b.2 - 212.);
            hit.push((b, format!("impact:go:{}:{i}", self.selected)));
        }
        pop();
    }
}
pub enum Done {
    Map(Box<Map>),
    Check(Box<jobs::Receipt>),
}
pub struct Work {
    rx: Receiver<Result<Done>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Work {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl App {
    fn impact_spawn(&mut self, job: impl FnOnce(&AtomicBool) -> Result<Done> + Send + 'static) -> Result<()> {
        ensure!(self.impact_work.is_none(), "Analiza este deja în curs");
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new()
            .name("argus-impact".into())
            .stack_size(12 * 1024 * 1024)
            .spawn(move || {
                let _ = tx.send(job(&flag));
            })?;
        self.impact_work = Some(Work { rx, stop });
        Ok(())
    }
    pub(crate) fn impact_start(&mut self, symbol: &str) -> Result<()> {
        ensure!(valid(symbol), "Pune cursorul pe un nume din cod");
        ensure!(
            !self.docs.iter().any(|d| d.dirty()),
            "Salvează fișierele. Harta citește versiunile de pe disc."
        );
        let (root, files, symbol) = (self.root.clone(), self.files.clone(), symbol.to_owned());
        self.notice = format!("Caut ce depinde de {symbol}");
        self.impact_spawn(move |stop| Ok(Done::Map(Box::new(build(&root, &files, &symbol, stop)?))))
    }
    pub(crate) fn impact_poll(&mut self) -> Result<bool> {
        let Some(work) = &self.impact_work else {
            return Ok(false);
        };
        let msg = match work.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return Ok(false),
            m => m,
        };
        self.impact_work = None;
        match msg.context("Analiză întreruptă")?? {
            Done::Map(map) => {
                self.notice = format!("{} · {}", map.symbol, map.reasons[0]);
                self.viewer = None;
                self.impact = Some(*map);
                self.team.visible = false;
                self.focus = "editor".into();
            }
            Done::Check(r) => {
                let text = if r.ok {
                    "Copia cu numele nou trece verificarea. Poți aplica diferența.".to_owned()
                } else {
                    "Copia cu numele nou nu trece verificarea. Vezi raportul de jos.".to_owned()
                };
                self.report(&format!("{text}\n{}", r.report));
                self.show_dock = true;
                if let Some(m) = &mut self.impact {
                    m.check = text;
                }
            }
        }
        Ok(true)
    }
    pub(crate) fn impact_action(&mut self, arg: &str) -> Result<()> {
        let (key, value) = arg.split_once(':').unwrap_or((arg, ""));
        if key == "find" && !value.is_empty() {
            return self.impact_start(value);
        }
        if key == "start" {
            let word = word_at(&self.doc().text, self.doc().cursor);
            return match word {
                Some(w) => self.impact_start(&w),
                None => {
                    self.ask("impact:find", "Numele funcției, tipului sau variabilei", "");
                    Ok(())
                }
            };
        }
        let Some(map) = &mut self.impact else {
            if key.is_empty() {
                return Ok(());
            }
            bail!("Pornește întâi harta de impact")
        };
        match key {
            "" => self.focus = "editor".into(),
            "node" => map.selected = value.parse()?,
            "up" => map.scroll = map.scroll.saturating_sub(1),
            "down" => map.scroll = (map.scroll + 1).min(map.direct.len().max(map.indirect.len())),
            "report" => {
                let text = map.report();
                self.report(&text);
                self.show_dock = true;
            }
            "go" => {
                let (n, s) = value.split_once(':').context("Loc necunoscut")?;
                let (node, _) = map.node(n.parse()?).context("Fișier necunoscut")?;
                let row = node.sites.get(s.parse::<usize>()?).context("Loc necunoscut")?.row;
                let file = node.file.clone();
                self.open(&file)?;
                let at = self.doc().rows.get(row).copied().unwrap_or(0);
                self.doc_mut().go(at, false);
                self.reveal();
            }
            "rename" | "check" => {
                let name = map.symbol.clone();
                self.ask(
                    &format!("impact:{key}"),
                    if key == "rename" {
                        "Nume nou · vezi diferența înainte de aplicare"
                    } else {
                        "Nume nou · rulează Cargo check și testele într-o copie izolată"
                    },
                    &name,
                );
            }
            _ => bail!("Acțiune necunoscută pentru hartă"),
        }
        Ok(())
    }
    pub(crate) fn impact_submit(&mut self, arg: &str, text: &str) -> Result<()> {
        if arg == "find" {
            return self.impact_start(text);
        }
        let map = self.impact.as_ref().context("Harta a fost închisă")?;
        let changes = map.rename(&self.root, text)?;
        let title = format!("Refactorizare · {} → {text}", map.symbol);
        if arg == "check" {
            ensure!(self.root.join("Cargo.toml").is_file(), "Verificarea în copie are nevoie de un proiect Cargo");
            let (root, store) = (self.root.clone(), self.home.join("impact"));
            directory(&store)?;
            let eco = self.pace.eco;
            self.notice = "Verific redenumirea într-o copie izolată".into();
            return self.impact_spawn(move |stop| {
                Ok(Done::Check(Box::new(jobs::verify_wave(
                    &root, &store, title, changes, stop, eco, false, true,
                )?)))
            });
        }
        self.pending = Some(Pending {
            title,
            changes,
            top: 0,
        });
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn code_text_and_scopes_are_separated() {
        let text = "/// aria veche\npub fn aria(a: u32) -> u32 { a }\nfn total<'a>(x: &'a str) -> u32 {\n    // aria în comentariu\n    println!(\"aria {}\", 'a');\n    aria(2) + subaria\n}\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() { assert_eq!(super::aria(1), 1); }\n}\n";
        let found = scan(text, "src/a.rs", &BTreeSet::from(["aria".into()]));
        let kinds = found.iter().map(|(_, s)| (s.row, s.kind)).collect::<Vec<_>>();
        assert_eq!(
            kinds,
            [
                (0, Kind::Text),
                (1, Kind::Definition),
                (3, Kind::Text),
                (4, Kind::Text),
                (5, Kind::Call),
                (10, Kind::Call)
            ]
        );
        assert_eq!(found[4].1.inside, "total");
        assert!(found[5].1.test && !found[4].1.test);
        let py = scan(
            "\"\"\"calc\"\"\"\ndef calc(x):  # calc\n    return x\n\nprint(calc(1), 'calc')\n",
            "m.py",
            &BTreeSet::from(["calc".into()]),
        );
        let kinds = py.iter().map(|(_, s)| s.kind).collect::<Vec<_>>();
        assert_eq!(kinds, [Kind::Text, Kind::Definition, Kind::Text, Kind::Call, Kind::Text]);
        assert_eq!(word_at("let număr = 1;", 6), Some("număr".into()));
        assert_eq!(word_at("a + b", 2), None);
    }
    #[test]
    fn map_follows_callers_and_renames_code_only() -> Result<()> {
        let root = std::env::temp_dir().join(format!("argus-impact-{}", unique()));
        directory(&root)?;
        directory(&root.join("src"))?;
        for (f, t) in [
            ("src/aria.rs", "pub fn aria(a: u32) -> u32 { a * a }\n"),
            ("src/plan.rs", "use crate::aria::aria;\npub fn planul(x: u32) -> u32 {\n    aria(x) // aria\n}\n"),
            ("src/main.rs", "mod aria;\nmod plan;\nfn main() {\n    println!(\"{}\", plan::planul(3));\n}\n"),
            ("src/alt.rs", "pub fn altul() {}\n"),
        ] {
            atomic(&root.join(f), t.as_bytes())?;
        }
        let files = list(&root);
        let go = AtomicBool::new(false);
        let map = build(&root, &files, "aria", &go)?;
        assert_eq!(map.direct[0].file, "src/aria.rs");
        assert!(map.direct.iter().any(|n| n.file == "src/plan.rs"));
        assert!(!map.report().contains("alt.rs"));
        assert!(map.reasons.iter().any(|r| r.contains("Niciun test")));
        let map = build(&root, &files, "planul", &go)?;
        let changes = map.rename(&root, "proiectul")?;
        assert_eq!(changes.len(), 2);
        let plan = changes.iter().find(|c| c.path == "src/plan.rs").unwrap();
        assert!(plan.after.as_ref().unwrap().contains("fn proiectul"));
        // The caller of the enclosing function is found without naming the symbol.
        atomic(&root.join("src/aria.rs"), b"pub fn arie_simpla(a: u32) -> u32 { a }\n")?;
        atomic(&root.join("src/plan.rs"), b"pub fn planul(x: u32) -> u32 {\n    crate::aria::arie_simpla(x)\n}\n")?;
        let map = build(&root, &files, "arie_simpla", &go)?;
        assert_eq!(map.indirect.len(), 1);
        assert_eq!(map.indirect[0].file, "src/main.rs");
        assert!(changes[0].before != Some(read(&root.join(&changes[0].path))?) || changes[1].before != Some(read(&root.join(&changes[1].path))?));
        assert!(map.rename(&root, "1x").is_err());
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
