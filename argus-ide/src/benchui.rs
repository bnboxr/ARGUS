use super::*;
use std::sync::{atomic::AtomicBool, Arc};
use window::{label, line, pop, width};
use x11_dl::keysym::*;
/// Cells of one terminal, from where the button went down.
struct Marked {
    term: usize,
    from: (u16, u16),
    to: (u16, u16),
    held: bool,
}
impl Marked {
    fn span(&self) -> ((u16, u16), (u16, u16)) {
        (self.from.min(self.to), self.from.max(self.to))
    }
}
#[derive(Default)]
pub struct Tools {
    pub quickfix: Option<usize>,
    pub hunk: Option<(String, String, bool)>,
    pub deferred: Vec<Vec<Change>>,
    pub batch: Vec<Change>,
    pub terms: Vec<terminal::Terminal>,
    pub idx: usize,
    /// Terminals shown beside each other, with their places.
    pub panes: Vec<usize>,
    areas: Vec<(usize, R)>,
    marked: Option<Marked>,
    serial: u64,
    pub cancel: Arc<AtomicBool>,
}
impl Tools {
    pub fn poll(&mut self) -> bool {
        let mut rev = 0u64;
        for t in &mut self.terms {
            if t.alive {
                t.poll()
            }
            rev = rev.wrapping_mul(31).wrapping_add(t.revision());
        }
        let changed = self.serial != rev;
        self.serial = rev;
        changed
    }
    /// The active terminal is always visible.
    pub fn arrange(&mut self) {
        let n = self.terms.len();
        self.panes.retain(|i| *i < n);
        if !self.panes.contains(&self.idx) {
            match self.panes.first_mut() {
                Some(first) => *first = self.idx,
                None => self.panes.push(self.idx),
            }
        }
    }
    pub fn split(&mut self) {
        // The last one opened stands beside those already shown.
        self.panes.retain(|i| *i != self.idx);
        if self.panes.len() >= 4 {
            self.panes.remove(0);
        }
        self.panes.push(self.idx);
    }
    pub fn alone(&mut self) {
        self.panes = vec![self.idx];
    }
    pub fn close(&mut self) {
        let gone = self.idx;
        self.terms.remove(gone);
        self.marked = None;
        self.panes.retain(|i| *i != gone);
        self.panes.iter_mut().filter(|i| **i > gone).for_each(|i| *i -= 1);
        self.idx = self.panes.last().copied().unwrap_or(gone.saturating_sub(1));
    }
    fn cell(r: R, x: f64, y: f64) -> (u16, u16) {
        let at = |v: f64, size: f64, end: f64| (v.clamp(0., (end - 1.).max(0.)) / size) as u16;
        (at(y - r.1, 17., r.3), at(x - r.0, width("M", 13., 1), r.2))
    }
    pub fn motion(&mut self, x: f64, y: f64, down: bool) -> bool {
        let Some(m) = self.marked.as_mut().filter(|m| m.held && down) else { return false };
        if let Some((_, r)) = self.areas.iter().find(|a| a.0 == m.term) {
            m.to = Self::cell(*r, x, y);
        }
        true
    }
    pub fn release(&mut self) {
        if let Some(m) = &mut self.marked {
            m.held = false;
            if m.from == m.to {
                self.marked = None;
            }
        }
    }
    fn marked_text(&self) -> Option<String> {
        let m = self.marked.as_ref()?;
        let ((a, b), (c, d)) = m.span();
        let t = self.terms.get(m.term)?;
        let text = t.parser.lock().unwrap().screen().contents_between(a, b, c, d + 1);
        Some(text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n"))
    }
    pub fn draw_terminal(&mut self, r: R) {
        self.arrange();
        self.areas.clear();
        let n = self.panes.len() as f64;
        let w = (r.2 - (n - 1.) * 8.) / n;
        for (k, i) in self.panes.clone().into_iter().enumerate() {
            let area = R(r.0 + k as f64 * (w + 8.), r.1, w, r.3);
            self.draw_pane(i, area);
            if n > 1. && i == self.idx {
                line(area.0, area.1, area.0 + area.2, area.1, 0xffffff, 1., 0.55);
            }
        }
    }
    fn draw_pane(&mut self, i: usize, r: R) {
        self.areas.push((i, r));
        let marked = self.marked.as_ref().filter(|m| m.term == i && m.from != m.to).map(Marked::span);
        let Some(t) = self.terms.get_mut(i) else {
            return;
        };
        let cw = width("M", 13., 1);
        t.resize((r.3 / 17.) as u16, (r.2 / cw) as u16);
        r.clip();
        r.fill(2., 0x060606, 1.);
        let num = |n: &serde_json::Value| n.as_u64().unwrap_or_default();
        let rgb =
            |v: &serde_json::Value| (num(&v[0]) * 65536 + num(&v[1]) * 256 + num(&v[2])) as u32;
        let view = t.viewport();
        if let Some(runs) = view["runs"].as_array() {
            for run in runs {
                let x = r.0 + cw * num(&run["column"]) as f64;
                let y = r.1 + 17. * num(&run["row"]) as f64;
                let w = cw * num(&run["columns"]) as f64;
                let fg = rgb(&run["fg"]);
                R(x, y, w, 17.).fill(0., rgb(&run["bg"]), 1.);
                label(
                    x,
                    y + 13.,
                    run["text"].as_str().unwrap_or(""),
                    13.,
                    if run["bold"] == true { 3 } else { 1 },
                    fg,
                    w,
                );
                if run["underline"] == true {
                    line(x, y + 15., x + w, y + 15., fg, 1., 1.)
                }
            }
        }
        if let Some(((a, b), (c, d))) = marked {
            for row in a..=c {
                let from = if row == a { b } else { 0 } as f64 * cw;
                let to = if row == c { (d + 1) as f64 * cw } else { r.2 };
                R(r.0 + from, r.1 + row as f64 * 17., to - from, 17.).fill(0., 0x7aa2c4, 0.35);
            }
        }
        if let Some(error) = &t.error {
            label(r.0 + 8., r.1 + r.3 - 7., error, 13., 1, 0xc1c1c1, r.2 - 15.)
        }
        pop()
    }
    pub fn pointer(&mut self, x: f64, y: f64, b: u32, mods: u32) -> Result<bool> {
        let Some((i, r)) = self.areas.iter().copied().find(|(_, r)| r.has(x, y)) else { return Ok(true) };
        let Some(t) = self.terms.get_mut(i) else {
            return Ok(false);
        };
        self.idx = i;
        let (row, col) = Self::cell(r, x, y);
        let m = (u8::from(mods & 1 != 0) * 4)
            | (u8::from(mods & 8 != 0) * 8)
            | (u8::from(mods & 4 != 0) * 16);
        if b == 4 || b == 5 {
            if !t.mouse_event(
                row,
                col,
                if b == 4 { "wheel_up" } else { "wheel_down" },
                0,
                m,
            )? {
                t.scroll(if b == 4 { 3 } else { -3 })
            }
            self.marked = None;
        } else if b == 1 {
            // Programs that follow the mouse get it. Shift selects anyway.
            self.marked = None;
            if mods & 1 != 0 || !t.click(row, col)? {
                self.marked = Some(Marked { term: i, from: (row, col), to: (row, col), held: true });
            }
        } else if (2..4).contains(&b) {
            let v = (b - 1) as u8;
            t.mouse_event(row, col, "down", v, m)?;
            t.mouse_event(row, col, "up", v, m)?;
        }
        Ok(true)
    }
    #[allow(non_upper_case_globals)]
    pub fn terminal_key(
        &mut self,
        desktop: &mut Desktop,
        sym: u32,
        text: &str,
        mods: u32,
    ) -> Result<()> {
        let t = self.terms.get_mut(self.idx).context("Terminal închis")?;
        let c = char::from_u32(sym).unwrap_or_default().to_ascii_uppercase();
        let ctrl = mods & 4 != 0;
        let shift = mods & 1 != 0;
        if shift && ctrl {
            if c == 'O' {
                ensure!(
                    t.clipboard_offer_pending(),
                    "Terminalul nu a propus conținut"
                );
                if let Some(text) = t.take_clipboard_offer() {
                    desktop.copy(text)
                }
                return Ok(());
            }
            if c == 'V' {
                desktop.paste();
                return Ok(());
            }
            if c == 'C' {
                let all = t.parser.lock().unwrap().screen().contents();
                desktop.copy(self.marked_text().unwrap_or(all));
                return Ok(());
            }
        }
        let code = match sym {
            XK_Left => "LEFT",
            XK_Right => "RIGHT",
            XK_Up => "UP",
            XK_Down => "DOWN",
            XK_Return | XK_KP_Enter => "ENTER",
            XK_Home => "HOME",
            XK_End => "END",
            XK_Page_Up => "PAGEUP",
            XK_Page_Down => "PAGEDOWN",
            XK_Tab => "TAB",
            XK_BackSpace => "BACKSPACE",
            XK_Delete => "DELETE",
            XK_Escape => "ESC",
            _ => "",
        };
        self.marked = None;
        t.clear_scrollback();
        if !code.is_empty() {
            t.key(code)
        } else if (XK_F1..=XK_F12).contains(&sym) {
            t.key(&format!("F{}", sym - XK_F1 + 1))
        } else if ctrl && c.is_ascii_alphabetic() {
            t.key(&format!("CTRL:{c}"))
        } else if !text.is_empty() && !text.contains('\0') {
            t.input(text.as_bytes())
        } else {
            Ok(())
        }
    }
}
impl App {
    pub fn refactor(&mut self, kind: &str, input: &str) -> Result<()> {
        use document_find::Action;
        let (query, replacement, mode) = if let Some((a, b)) = input.split_once("=>") {
            (a.trim(), b.trim(), Action::ReplaceAll)
        } else {
            (input, "", Action::Next)
        };
        let d = self.doc();
        let res = if kind == "ast" {
            rust_find::run(&d.text, query, replacement, d.cursor, false, mode)?
        } else {
            document_find::Query {
                pattern: query,
                replacement,
                regular: true,
                case_sensitive: true,
            }
            .run(&d.text, d.cursor, false, mode, || false)?
        };
        ensure!(res.count > 0, "Nicio potrivire");
        if let Some(body) = res.text {
            ensure!(!d.dirty(), "Salvează documentul înainte de aprobare");
            let mut change = d.change();
            change.after = Some(if d.crlf {
                body.replace('\n', "\r\n")
            } else {
                body
            });
            self.pending = Some(Pending {
                title: format!("{} înlocuiri în document", res.replaced),
                changes: vec![change],
                top: 0,
            });
        } else if let Some(range) = res.selection {
            let d = self.doc_mut();
            d.folds.clear();
            d.go(range.start, false);
            d.go(range.end, true);
            self.reveal();
            self.notice = format!(
                "Potrivirea {} din {}",
                res.index.unwrap_or(0) + 1,
                res.count
            );
        }
        Ok(())
    }
    pub fn tests_list(&mut self) -> Result<()> {
        let mut hits = vec![];
        let mut skipped = 0;
        for name in self.files.iter().filter(|n| n.ends_with(".rs")) {
            let source = if let Some(d) = self.docs.iter().find(|d| &d.name == name) {
                d.text.clone()
            } else if let Ok(t) = read(&safe(&self.root, name)?) {
                t
            } else {
                skipped += 1;
                continue;
            };
            if let Ok(list) = rust_find::tests_in_file(&source) {
                for (test, row) in list {
                    hits.push((name.clone(), row.saturating_sub(1), test))
                }
            } else {
                skipped += 1;
            }
        }
        self.notice = format!(
            "{} teste în surse · {} fișiere omise · fără execuție",
            hits.len(),
            skipped
        );
        self.matches = hits;
        self.console = "matches".into();
        self.console_scroll = 0;
        self.show_dock = true;
        Ok(())
    }
    pub fn dataset(&mut self, rel: &str) -> Result<()> {
        self.start_job("dataset", rel, None)
    }
    pub fn inbox(&mut self, license: &str) -> Result<()> {
        let file = history(&self.home)
            .into_iter()
            .next()
            .context("Jurnal gol")?;
        let batch: Batch = serde_json::from_slice(&fs::read(file)?)?;
        ensure!(batch.status == "saved", "Lot nefinalizat");
        let mut out = String::new();
        for (i, c) in batch.files.iter().enumerate() {
            let Some(after) = &c.after else { continue };
            ensure!(
                disk(&safe(&self.root, &c.path)?)? == c.after,
                "Sursa a fost modificată după salvare"
            );
            let item = serde_json::json!({"repository":sha(self.root.as_os_str().as_encoded_bytes()),"license":license,"source":c.path,"batch":batch.id,"timestamp":batch.when,"prompt":format!("{}\n{}\n{}",batch.reason,c.path,c.before.as_deref().unwrap_or_default()),"completion":after,"sha256":sha(after)});
            forge_dataset::validate(&item, i + 1)?;
            out.push_str(&serde_json::to_string(&item)?);
            out.push('\n')
        }
        ensure!(
            !out.is_empty() && out.len() <= 5_000_000,
            "Propunere vidă sau prea mare"
        );
        let name = format!("ARGUS-inbox-{}.jsonl", batch.id);
        self.pending = Some(Pending {
            title: "Propunere de date · revizuiește înainte de a salva în proiect".into(),
            changes: vec![Change {
                path: name,
                before: None,
                after: Some(out),
            }],
            top: 0,
        });
        Ok(())
    }
}
#[cfg(test)]
mod terminal_tests {
    use super::*;
    #[test]
    fn panes_follow_opening_closing_and_selection() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-panouri-{}", unique()));
        fs::create_dir_all(&dir)?;
        let mut t = Tools::default();
        for i in 0..3 {
            t.terms.push(terminal::Terminal::spawn(&dir)?);
            t.idx = i;
            t.split();
        }
        assert_eq!(t.panes, [0, 1, 2]);
        t.idx = 1;
        t.close();
        assert_eq!((t.panes.clone(), t.idx, t.terms.len()), (vec![0, 1], 1, 2));
        t.alone();
        t.idx = 0;
        t.arrange();
        assert_eq!(t.panes, [0]);
        t.terms[0].parser.lock().unwrap().process(b"\x1b[2J\x1b[Hunu doi\r\ntrei patru");
        t.marked = Some(Marked { term: 0, from: (1, 3), to: (0, 4), held: false });
        assert_eq!(t.marked_text().as_deref(), Some("doi\ntrei"));
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
