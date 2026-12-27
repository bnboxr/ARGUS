use super::*;
use window::{label, line, pop, width};
const INK: u32 = 0xededed;
const DIM: u32 = 0xafafaf;
const FAINT: u32 = 0x838383;
const WHITE: u32 = 0xffffff;
const SECONDARY: u32 = 0xdcdcdc;
const SILVER: u32 = 0xd1d1d1;
const SUBTLE: u32 = 0xbebebe;
const BORDER: u32 = 0x969696;
const DARK: u32 = 0x101010;
const BAD: u32 = 0xf4f4f4;
pub fn leaf(s: &str) -> &str {
    s.rsplit('/').next().unwrap_or(s)
}
fn ext(s: &str) -> (&'static str, u32) {
    match s.rsplit('.').next().unwrap_or("") {
        "rs" => ("rs", WHITE),
        "cpp" | "cc" | "c" => ("C+", SILVER),
        "h" | "hpp" => ("h", SUBTLE),
        "md" => ("M", SILVER),
        "json" | "toml" | "lock" => ("{}", SECONDARY),
        "png" | "jpg" | "jpeg" => ("▧", SUBTLE),
        _ => ("≡", DIM),
    }
}
fn rule(x: f64, y: f64, w: f64) {
    line(x, y, x + w, y, BORDER, 0.18, 1.)
}
fn txt(r: R, s: &str, size: f64, style: i32, col: u32) {
    let pad = ((r.2 - width(s, size, style)) * 0.5).max(0.);
    label(
        r.0 + pad,
        r.1 + r.3 * 0.5 + size * 0.35,
        s,
        size,
        style,
        col,
        r.2 - pad,
    )
}
pub(crate) fn wrap(s: &str, n: usize) -> Vec<String> {
    let mut out = vec![];
    for l in s.lines() {
        let mut line = String::new();
        let mut count = 0;
        for word in l.split_inclusive(' ') {
            if count > 0 && count + word.chars().count() > n {
                out.push(std::mem::take(&mut line));
                count = 0
            }
            for c in word.chars() {
                if count == n {
                    out.push(std::mem::take(&mut line));
                    count = 0
                }
                line.push(c);
                count += 1;
            }
        }
        out.push(line)
    }
    out
}
// Traverse from the newest message until the viewport and scroll offset are covered.
// Historical entries remain available without rewrapping them on every animation frame.
fn conversation<'a>(
    messages: impl DoubleEndedIterator<Item = (&'a str, &'a str)>,
    width: usize,
    needed: usize,
) -> Vec<(String, u32)> {
    let mut reversed = Vec::new();
    for (role, text) in messages.rev() {
        if reversed.len() >= needed {
            break;
        }
        if !reversed.is_empty() {
            reversed.push((String::new(), DIM))
        }
        reversed.extend(wrap(text, width).into_iter().rev().map(|s| (s, INK)));
        reversed.push((
            role.to_owned(),
            if role.starts_with("Tu") {
                WHITE
            } else {
                SILVER
            },
        ));
    }
    reversed.reverse();
    reversed
}
fn code(x: f64, y: f64, s: &str, font: f64, cw: f64, limit: f64, marks: &[language::Mark], skipped: usize) {
    static TOKENS: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = TOKENS.get_or_init(|| {
        regex::Regex::new(
            r#"//.*|/\*.*?\*/|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])'|[a-zA-Z_]\w*!?|\d[\d_.]*|[^\s]"#,
        )
        .unwrap()
    });
    let mut last = 0;
    let mut pos = x;
    let mut column = skipped as u32;
    for m in re.find_iter(s) {
        let gap = s[last..m.start()].chars().count();
        column += gap as u32;
        pos += cw * gap as f64;
        if pos > x + limit {
            break;
        }
        let z = m.as_str();
        let after = &s[m.end()..];
        let col = match z {
            "use" | "let" | "pub" | "mod" | "fn" | "async" | "mut" | "if" | "else" | "as"
            | "static" | "const" | "in" | "self" | "for" | "while" | "loop" | "return"
            | "match" | "impl" | "trait" | "enum" | "struct" | "bool" | "true" | "false"
            | "unsafe" | "move" | "extern" | "class" | "switch" | "case" | "using"
            | "namespace" | "auto" | "int" | "void" | "double" | "float" | "char" | "unsigned"
            | "break" | "continue" | "include" | "from" | "where" | "ref" | "dyn" | "super"
            | "crate" => SUBTLE,
            _ if z.starts_with("//") || z.starts_with("/*") => 0x959595,
            _ if z.starts_with(['"', '\'']) => 0xcacaca,
            _ if z.as_bytes()[0].is_ascii_digit() => WHITE,
            _ if after.starts_with('(') || z.ends_with('!') => SECONDARY,
            _ if z.as_bytes()[0].is_ascii_uppercase()
                || matches!(
                    z,
                    "u32" | "u8" | "i32" | "f32" | "f64" | "usize" | "str" | "u64" | "u16"
                ) =>
            {
                0xf8f8f8
            }
            _ if z.len() == 1 && !z.as_bytes()[0].is_ascii_alphanumeric() => 0xa3a3a3,
            _ => INK,
        };
        // The service knows what a name is. Without it, the shape decides.
        let col = match marks.binary_search_by_key(&column, |m| m.0) {
            Ok(i) => marks[i].2,
            Err(_) => col,
        };
        label(pos, y, z, font, 1, col, limit + x - pos);
        let long = z.chars().count();
        column += long as u32;
        pos += cw * long as f64;
        last = m.end();
    }
}
fn icon(r: R, id: &str, c: u32) {
    let x = r.0 + r.2 * 0.5;
    let y = r.1 + r.3 * 0.5;
    let l = |a: f64, b: f64, e: f64, f: f64| line(x + a, y + b, x + e, y + f, c, 1., 1.65);
    let boxx = |a: f64, b: f64, w: f64, h: f64, k: f64| R(x + a, y + b, w, h).edge(k, c, 1.);
    match id {
        "mic" => {
            boxx(-3., -9., 6., 11., 3.);
            l(-6.5, -2., -6., 2.);
            l(-6., 2., -3., 5.);
            l(-3., 5., 3., 5.);
            l(3., 5., 6., 2.);
            l(6., 2., 6.5, -2.);
            l(0., 5., 0., 9.);
            l(-3., 9., 3., 9.);
        }
        "wave" => {
            for (i, h) in [2., 5., 9., 4., 6., 2.].iter().enumerate() {
                let xx = i as f64 * 3.6 - 9.;
                l(xx, -h, xx, *h)
            }
        }
        "speaker" | "silent" => {
            l(-8., -3., -5., -3.);
            l(-8., 3., -5., 3.);
            l(-8., -3., -8., 3.);
            l(-5., -3., 0., -7.);
            l(-5., 3., 0., 7.);
            l(0., -7., 0., 7.);
            if id == "speaker" {
                l(3., -3., 4.5, 0.);
                l(4.5, 0., 3., 3.);
                l(6., -6., 9., 0.);
                l(9., 0., 6., 6.);
            } else {
                l(4., -2., 9., 3.);
                l(4., 3., 9., -2.);
            }
        }
        "files" => {
            boxx(-5., -6., 13., 16., 2.);
            l(-9., 5., -9., -10.);
            l(-9., -10., 4., -10.);
            l(-2., -1., 5., -1.);
            l(-2., 3., 5., 3.)
        }
        "search" => {
            boxx(-9., -9., 14., 14., 7.);
            l(3., 3., 9., 9.)
        }
        "git" => {
            for (a, b) in [(-6., -7.), (-6., 7.), (6., -6.)] {
                boxx(a - 2.5, b - 2.5, 5., 5., 2.5)
            }
            l(-6., -4., -6., 4.);
            l(-6., 3., 6., 0.);
            l(6., 0., 6., -3.)
        }
        "plan" => {
            boxx(-9., -9., 18., 18., 4.);
            l(-5., 0., -1., 4.);
            l(-1., 4., 6., -4.)
        }
        "notes" => {
            boxx(-9., -8., 18., 16., 2.);
            l(-4., -8., -4., 8.);
            l(-1., -3., 6., -3.);
            l(-1., 1., 5., 1.)
        }
        "history" => {
            boxx(-9., -9., 18., 18., 9.);
            l(0., -6., 0., 0.);
            l(0., 0., 5., 3.)
        }
        "model" => {
            boxx(-7., -7., 14., 14., 3.);
            boxx(-3., -3., 6., 6., 1.);
            for k in [-4., 4.] {
                l(k, -10., k, -7.);
                l(k, 7., k, 10.);
                l(-10., k, -7., k);
                l(7., k, 10., k)
            }
        }
        _ => {
            for k in [-6., 0., 6.] {
                let p = if k == 0. { 4. } else { -3. };
                l(-9., k, p - 2., k);
                l(p + 2., k, 9., k);
                boxx(p - 2., k - 2., 4., 4., 2.)
            }
        }
    }
}
impl App {
    pub(crate) fn button(&mut self, r: R, text: &str, action: &str, kind: i32) {
        let hover = r.has(self.mx, self.my);
        if kind == 2 {
            r.fill(6., WHITE, if hover { 1. } else { 0.925 });
            r.edge(6., WHITE, 0.72);
        } else if kind == 1 {
            r.fill(6., WHITE, if hover { 0.23 } else { 0.125 });
            r.edge(6., WHITE, if hover { 0.52 } else { 0.25 });
            line(
                r.0 + 7.,
                r.1 + 1.,
                r.0 + r.2 - 7.,
                r.1 + 1.,
                WHITE,
                0.17,
                0.9,
            );
        } else if hover || kind == 3 {
            r.fill(6., BORDER, if hover { 0.19 } else { 0.09 })
        }
        txt(
            r,
            text,
            13.,
            if kind > 0 { 2 } else { 0 },
            match kind {
                2 => 0x111111,
                1 => WHITE,
                _ if hover => 0xffffff,
                _ => INK,
            },
        );
        self.hit.push((r, action.into()));
    }
    pub fn draw(&mut self, w: f64, h: f64, t: f64, gpu: bool) {
        crate::render::effects(self.state.illumination.min(2) as u8);
        self.hit.clear();
        self.areas.clear();
        if self.team.visible {
            self.team_panel(w, h, t);
            if self.pending.is_some() || self.query.is_some() {
                self.overlay(w, h)
            }
            return;
        }
        if self.dialogue && self.query.is_none() && self.pending.is_none() {
            self.full_conversation(w, h, t);
            return;
        }
        if self.brand {
            R(0., 0., w, h).fill(0., 0x040404, 1.);
            let ww = w.min(h * 1.52).min(1220.).round() as usize;
            let hh = (ww as f64 * 0.64).round() as usize;
            let pixels = self.field.responding(
                ww,
                hh,
                t as f32 - argus_particles::ASSEMBLY,
                View::Lockup,
                self.talk.signal(self.state.reduced),
            );
            R(
                (w - ww as f64) * 0.5,
                (h - hh as f64) * 0.5,
                ww as f64,
                hh as f64,
            )
            .rgba(&pixels, ww, hh);
            if self.render {
                return;
            }
            txt(
                R(0., h - 62., w, 30.),
                "ESC   /   Înapoi în editor",
                13.,
                1,
                DIM,
            );
            return;
        }
        let rail = 57.;
        let sidebar = (w * 0.153).clamp(199., 274.);
        let aside = if self.state.show_assistant {
            (w * 0.247).clamp(298., 448.)
        } else {
            0.
        };
        let left = if self.show_side {
            rail + sidebar + 24.
        } else {
            rail + 16.
        };
        let right = if aside > 0. { w - aside - 16. } else { w - 8. };
        let top = 69.;
        let bottom = h - 34.;
        let main_h = bottom - top;
        R(8., 8., w - 16., 53.).panel(12., 6);
        let logo = R(18., 13., 51., 40.);
        logo.rgba(&self.icon, 102, 80);
        label(75., 41., "ARGUS", 19., 2, INK, 98.);
        self.hit.push((R(10., 10., 149., 49.), "brand".into()));
        line(167., 22., 167., 47., BORDER, 0.28, 1.);
        self.button(R(180., 18., 76., 33.), "Salvează", "save", 0);
        self.button(R(261., 18., 96., 33.), "▷  Build", "build", 1);
        self.button(R(365., 18., 87., 33.), "Comenzi", "cmd", 0);
        let barw = (w * 0.32).max(300.).min(w - 812.);
        let bx = ((w - barw) * 0.5).max(471.);
        let b = R(bx, 17., barw, 35.);
        b.fill(8., DARK, 0.65);
        b.edge(
            8.,
            BORDER,
            if b.has(self.mx, self.my) { 0.52 } else { 0.26 },
        );
        icon(R(bx + 7., 17., 34., 35.), "search", DIM);
        label(
            bx + 49.,
            39.,
            "Caută un fișier din proiect",
            13.,
            0,
            DIM,
            barw - 120.,
        );
        txt(R(bx + barw - 69., 19., 60., 31.), "Ctrl P", 12., 1, DIM);
        self.hit.push((b, "quick".into()));
        let available = !self.ai.active.is_empty();
        let status = if self.ai.busy {
            &self.ai.status
        } else if available {
            &self.ai.active
        } else if self.auto {
            "Pornire automată"
        } else {
            "Model local"
        };
        let sx = (w - 324.).max(bx + barw + 12.);
        R(sx, 31., 7., 7.).fill(3.5, if available { SECONDARY } else { WHITE }, 0.95);
        label(sx + 15., 39., status, 13., 0, DIM, w - sx - 158.);
        self.hit
            .push((R(sx, 15., w - sx - 140., 39.), "side:model".into()));
        self.button(
            R(w - 135., 18., 112., 33.),
            "Asistent   ◫",
            "assistant",
            if aside > 0. { 3 } else { 0 },
        );
        R(8., top, rail, main_h).panel(11., 0);
        for (i, key) in [
            "files", "search", "git", "plan", "notes", "history", "model", "settings",
        ]
        .iter()
        .enumerate()
        {
            let y = if i == 7 {
                bottom - 55.
            } else {
                top + 10. + i as f64 * 51.
            };
            let r = R(14., y, rail - 12., 43.);
            let active = self.show_side && self.pane == *key;
            if active {
                r.fill(9., WHITE, 0.13);
                R(8., y + 11., 3., 21.).fill(1., WHITE, 1.)
            } else if r.has(self.mx, self.my) {
                r.fill(8., BORDER, 0.14)
            }
            icon(r, key, if active { WHITE } else { DIM });
            self.hit.push((r, format!("side:{key}")));
        }
        if self.show_side {
            self.sidebar(R(rail + 16., top, sidebar, main_h))
        }
        let dock = if self.show_dock {
            if matches!(self.console.as_str(), "resources" | "forgeplot") {
                (h * 0.25).clamp(166., 216.)
            } else if self.console == "pty" {
                (h * 0.39).clamp(230., 520.)
            } else {
                (h * 0.185).clamp(121., 224.)
            }
        } else {
            0.
        };
        let center = R(
            left,
            top,
            right - left,
            main_h - if dock > 0. { dock + 8. } else { 0. },
        );
        if self.preview.visible && center.2 > 620. {
            let half = (center.2 - 8.) / 2.;
            self.editor_panel(R(center.0, center.1, half, center.3), t);
            self.preview_panel(R(center.0 + half + 8., center.1, half, center.3));
        } else {
            self.editor_panel(center, t);
        }
        if dock > 0. {
            self.dock(R(left, bottom - dock, right - left, dock))
        }
        if aside > 0. {
            self.chat(R(w - aside - 8., top, aside, main_h), t)
        }
        let d = self.doc();
        let (row, col) = d.pos(d.cursor);
        let status = format!(
            "Ln {}   Col {}     {}     UTF-8     {}     {}",
            row + 1,
            col + 1,
            if d.crlf { "CRLF" } else { "LF" },
            if gpu { "GLX" } else { "CPU" },
            if self.state.modal == 0 {
                "EDIT"
            } else if self.recording {
                "REC"
            } else if self.insert {
                "INSERT"
            } else {
                "NORMAL"
            }
        );
        self.button(R(12., h - 31., 96., 27.), "▤  Panou", "dock", 0);
        label(
            121.,
            h - 13.,
            if self.notice.is_empty() {
                "Ctrl+Shift+P   Comenzi"
            } else {
                &self.notice
            },
            12.,
            0,
            DIM,
            w - 585.,
        );
        let stw = width(&status, 12., 1);
        label(w - stw - 21., h - 13., &status, 12., 1, DIM, stw + 5.);
        if self.pending.is_some() || self.query.is_some() {
            self.overlay(w, h)
        } else if self.merge.is_some() {
            self.draw_merge(w, h)
        }
    }

    fn full_conversation(&mut self, w: f64, h: f64, t: f64) {
        use crate::voice::Phase;
        R(0., 0., w, h).fill(0., 0x040404, 1.);
        let gutter = (w * 0.049).round();
        let split = w * 0.52;
        let px = split + gutter * 0.72;
        let right = w - px - gutter;
        let live = self.talk.active();
        let hearing = self.talk.phase == Phase::Hearing;
        let reading = self.talk.phase == Phase::Speaking;
        let col = if reading { SILVER } else { WHITE };
        let paused = self.talk.paused();
        self.button(R(gutter, 27., 112., 36.), "‹   Editor", "dialogue", 3);
        label(gutter + 135., 51., "ARGUS", 17., 2, INK, 100.);
        label(gutter + 218., 51., "/   Dialog vocal", 15., 0, DIM, 230.);
        let tag = if self.render {
            "DEMONSTRAȚIE  ·  VOCI SINTETICE"
        } else if hearing {
            "MICROFON ACTIV"
        } else if self.talk.listening() {
            "MICROFON ÎN AȘTEPTARE"
        } else {
            "MICROFON OPRIT"
        };
        let tw = width(tag, 13., 1);
        R(w - gutter - tw - 20., 41., 8., 8.).fill(4., if hearing { WHITE } else { FAINT }, 1.);
        label(
            w - gutter - tw,
            50.,
            tag,
            13.,
            1,
            if hearing { WHITE } else { DIM },
            tw + 2.,
        );
        rule(gutter, 87., w - 2. * gutter);
        let stage_h = h - 202.;
        let mw = (split - gutter * 1.55).min(stage_h * 0.91);
        let mh = mw * 0.776;
        let cx = (split + gutter * 0.60) * 0.5;
        let origin = 93. + (stage_h - mh - 95.) * 0.5;
        let supersample = if self.pace.eco { 0.72 } else { 1.25 };
        let (ww, hh) = ((mw * supersample) as usize, (mh * supersample) as usize);
        if self.person() {
            self.draw_person(R(cx - mw * 0.5, origin - 20., mw, mh + 20.), t, false);
        } else {
            let pixels = self.field.responding(
                ww,
                hh,
                t as f32 - argus_particles::ASSEMBLY,
                View::Mark,
                self.talk.signal(self.state.reduced),
            );
            R(cx - mw * 0.5, origin, mw, mh).rgba(&pixels, ww, hh);
        }
        let baseline = origin + mh + 25.;
        for (i, v) in self.talk.history.iter().enumerate() {
            let x = cx + (i as f64 - 10.5) * 7.;
            let a = if self.state.reduced || paused || !live {
                1.
            } else {
                1. + (v * 21.) as f64
            };
            line(
                x,
                baseline - a,
                x,
                baseline + a,
                col,
                0.42 + *v as f64 * 0.57,
                3.2,
            );
        }
        let status = if paused {
            "Redare în pauză"
        } else if self.talk.status.is_empty() {
            "Alege microfonul sau dialogul"
        } else {
            self.talk.status.as_str()
        };
        txt(
            R(gutter, baseline + 30., split - gutter * 1.4, 38.),
            status,
            20.,
            2,
            if live { col } else { DIM },
        );
        line(split, 128., split, h - 156., BORDER, 0.2, 1.);
        let font = (w * 0.0145).clamp(16., 24.);
        let step = font * 1.52;
        let n = ((right - 14.) / width("M", font, 1)).max(8.) as usize;
        let answer = String::from_utf8_lossy(&self.stream);
        let streaming = self.job_session == self.state.current && !answer.is_empty();
        let ch = self.state.active();
        label(px, 155., "TRANSCRIERE", 14., 2, DIM, right * 0.47);
        label(
            px + right * 0.49,
            155.,
            &ch.title,
            14.,
            1,
            FAINT,
            right * 0.51,
        );
        rule(px, 179., right);
        let lines = conversation(
            ch.log
                .iter()
                .filter(|(r, _)| r != "Context")
                .map(|(r, t)| (r.as_str(), t.as_str()))
                .chain(streaming.then_some(("ARGUS", answer.as_ref())))
                .chain(
                    (!self.talk.partial.is_empty())
                        .then_some(("Tu · în curs", self.talk.partial.as_str())),
                ),
            n,
            self.chat_scroll.saturating_add((h / step) as usize + 1),
        );
        let region = R(px, 203., right, (h - 362.).max(40.));
        self.hit.push((region, "chatarea".into()));
        let count = (region.3 / step) as usize;
        self.chat_scroll = self.chat_scroll.min(lines.len().saturating_sub(count));
        region.clip();
        if lines.is_empty() {
            label(
                px,
                region.1 + 28.,
                "Replicile vor apărea aici.",
                18.,
                0,
                DIM,
                right,
            );
        }
        for (i, (s, c)) in lines
            .iter()
            .skip(lines.len().saturating_sub(count + self.chat_scroll))
            .take(count)
            .enumerate()
        {
            let yy = region.1 + font + step * i as f64;
            if *c == WHITE || *c == SILVER {
                R(px, yy - 12., 8., 8.).fill(4., *c, 0.96);
                label(px + 19., yy, s, 17., 2, *c, right - 20.);
            } else {
                label(px, yy, s, font, 1, *c, right);
            }
        }
        pop();
        rule(gutter, h - 118., w - 2. * gutter);
        let bw = ((w - 2. * gutter - 36.) / 4.).min(207.);
        let left = (w - bw * 4. - 36.) * 0.5;
        let buttons = [
            (
                if hearing {
                    "Trimite replica"
                } else if reading {
                    "Întrerupe"
                } else {
                    "Microfon"
                },
                "mic",
            ),
            (
                if live {
                    "Oprește vocea"
                } else {
                    "Dialog continuu"
                },
                if live { "silence" } else { "dialog" },
            ),
            (
                if paused {
                    "Continuă"
                } else if reading {
                    "Pauză"
                } else {
                    "Reascultă"
                },
                if reading { "pauseaudio" } else { "replay" },
            ),
            ("Înapoi la chat", "dialogue"),
        ];
        for (i, (name, cmd)) in buttons.into_iter().enumerate() {
            self.button(
                R(left + i as f64 * (bw + 12.), h - 87., bw, 45.),
                name,
                cmd,
                if i == 0 { 1 } else { 3 },
            );
        }
    }

    fn sidebar(&mut self, r: R) {
        let R(x, y, w, h) = r;
        r.panel(10., 0);
        let mut rows: Vec<(String, String, usize, String, u32)> = vec![];
        let shown = ((h - 94.) / 27.).floor() as usize;
        let mut tree = false;
        let mut plain =
            |name: &str, cmd: &str| rows.push((name.into(), cmd.into(), 0, String::new(), DIM));
        let (title, action) = match self.pane.as_str() {
            "search" => {
                plain("Caută în proiect", "search");
                plain("Caută în fișier", "find");
                plain("Înlocuire în proiect", "replace");
                plain("Caută în index", "retrieve");
                plain("Sari la linia…", "goto");
                plain("Inserează semn de carte", "bookmark");
                for (i, (file, row)) in self.state.bookmarks.iter().enumerate() {
                    plain(
                        &format!("{} · {}", leaf(file), row + 1),
                        &format!("mark:{i}"),
                    )
                }
                ("CĂUTARE", "search")
            }
            "git" => {
                plain(&self.branch, "gitrefresh");
                plain("Actualizează starea", "gitrefresh");
                plain("Diff · director", "changes");
                plain("Diff · index", "cached");
                plain("Aplică fragmentul", "confirmhunk");
                plain("Commit din index", "gitcommit");
                plain("Revino la indexul anterior", "undoindex");
                plain("Ramură nouă", "gitbranch");
                plain("Schimbă ramura", "gitdo:branches");
                plain("Server: adu, trimite, istoric", "remote");
                plain("Rezolvă în trei coloane", "merge:open");
                for (i, (s, bits)) in self.git.iter().enumerate() {
                    plain(
                        &format!("{} {}", git::badge(*bits), s),
                        &format!("gititem:{i}"),
                    )
                }
                ("CONTROL VERSIUNI", "gitrefresh")
            }
            "plan" => {
                plain("+    Pas nou", "step");
                plain("Cereri locale", "jobs");
                plain("◷    Termen în minute", "due");
                plain("↻    Pas recurent", "repeat");
                for (i, s) in self.state.steps.iter().enumerate() {
                    plain(
                        &format!(
                            "{}  {}{}",
                            if s.done { "☑" } else { "□" },
                            s.title,
                            if s.due > 0 { "  ◷" } else { "" }
                        ),
                        &format!("stepitem:{i}"),
                    )
                }
                ("PLAN", "step")
            }
            "notes" => {
                plain("+    Reține ceva", "memory:add");
                plain(
                    &format!("Memoria proiectului · {}", self.state.memory.list.len()),
                    "memory",
                );
                plain("+    Decizie de proiect", "note");
                plain("Generează Wiki.md", "wiki");
                plain("Artefacte", "side:artifacts");
                plain("Exportă predarea", "handoff");
                plain("Stadiu ARGUS · 243", "status:243");
                plain("Stadiu ARGUS · 361", "status:361");
                for (i, s) in self.state.decisions.iter().enumerate() {
                    plain(
                        &format!("{}   v{}", s.name, s.versions.len()),
                        &format!("decision:{i}"),
                    )
                }
                ("MEMORIE", "note")
            }
            "history" => {
                plain("Actualizează istoricul", "history");
                plain("Activitate", "events");
                for (i, l) in self.summary.lines().enumerate() {
                    plain(l, &format!("revert:{i}"))
                }
                ("REVENIRE", "history")
            }
            "model" => {
                plain(&self.ai.status, "metrics");
                plain(&self.ai.active, "metrics");
                plain("Măsoară resursele", "inspect9");
                plain("Monitor sistem", "resources");
                plain("Alege automat după resurse", "auto");
                plain("Încarcă fișier GGUF", "import");
                plain("Eliberează RAM", "unload9");
                plain("Reîncarcă local", "resume9");
                plain("Pregătește candidat", "candidate");
                plain("Evaluare locală", "eval");
                plain("Compară A/B", "compare");
                plain("Activează candidat", "promote");
                plain("Revino la modelul anterior", "previous");
                plain("Oprește operația", "stop");
                plain("Prompt master automat", "master");
                plain("Performanță locală", "metrics");
                plain("Preferințe de răspuns", "profile");
                ("MODELE", "import")
            }
            "artifacts" => {
                plain("+   Deschide document", "viewer");
                plain("Sarcini și jurnale", "jobs8");
                plain("Verificări CI locale", "ci");
                plain("Propune lot pentru Forge", "inbox");
                for f in self.files.iter().filter(|n| {
                    matches!(
                        n.rsplit('.').next(),
                        Some(
                            "md" | "pdf"
                                | "csv"
                                | "tsv"
                                | "png"
                                | "jpg"
                                | "jpeg"
                                | "jsonl"
                                | "ipynb"
                        )
                    )
                }) {
                    plain(&format!("{}  {}", ext(f).0, leaf(f)), &format!("file:{f}"))
                }
                ("ARTEFACTE", "viewer")
            }
            "settings" => {
                plain(
                    &format!("Text mai mare  ·  {} px", self.state.font),
                    "size+",
                );
                plain("Text mai mic", "size-");
                plain(
                    if self.state.reduced {
                        "Activează animațiile"
                    } else {
                        "Redu mișcarea"
                    },
                    "reduce",
                );
                plain(
                    if self.state.letter {
                        "Chip  ·  litera A"
                    } else {
                        "Chip  ·  persoană"
                    },
                    "person",
                );
                plain(
                    &format!("Voce  ·  {}", crate::voice::voice_label(&self.state.voice)),
                    "voices",
                );
                plain(
                    if self.state.wake {
                        "Oprește „Hey ARGUS”"
                    } else {
                        "Activează „Hey ARGUS”"
                    },
                    "wake",
                );
                plain(
                    if self.state.no_interrupt {
                        "Activează întreruperea prin voce"
                    } else {
                        "Oprește întreruperea vocii"
                    },
                    "barge",
                );
                plain(
                    if self.state.full_prompt {
                        "Prompt ARGUS  ·  integral"
                    } else {
                        "Prompt ARGUS  ·  adaptat"
                    },
                    "fullprompt",
                );
                plain(
                    if self.state.think {
                        "Gândire extinsă  ·  pornită"
                    } else {
                        "Gândire extinsă  ·  oprită"
                    },
                    "think",
                );
                plain(
                    if self.state.no_model {
                        "Activează pornirea IA"
                    } else {
                        "Dezactivează pornirea IA"
                    },
                    "automodel",
                );
                plain(
                    ["Lumină · Discretă", "Lumină · Contur", "Lumină · Fluidă"]
                        [self.state.illumination.min(2)],
                    "lighting",
                );
                plain("Profil și fluiditate", "pace9");
                plain("Editare modală   F6", "modal");
                plain("Comenzi și taste", "cmd");
                plain("Sigla din particule", "brand");
                ("PREFERINȚE", "cmd")
            }
            _ => {
                tree = true;
                if self.tree_cache.is_empty() {
                    plain(
                        &format!(
                            "⌄   {}",
                            self.root.file_name().unwrap_or_default().to_string_lossy()
                        ),
                        "refresh",
                    );
                    let mut dirs = BTreeSet::new();
                    'files: for f in &self.files {
                        let bits = f.split('/').collect::<Vec<_>>();
                        for i in 0..bits.len() - 1 {
                            let d = bits[..=i].join("/");
                            let folded = self.folded.contains(&d);
                            if dirs.insert(d.clone()) {
                                rows.push((
                                    bits[i].into(),
                                    format!("dir:{d}"),
                                    i,
                                    if folded { "›".into() } else { "⌄".into() },
                                    SILVER,
                                ))
                            }
                            if folded {
                                continue 'files;
                            }
                        }
                        let (tag, c) = ext(f);
                        rows.push((
                            leaf(f).to_owned(),
                            format!("file:{f}"),
                            bits.len() - 1,
                            tag.into(),
                            c,
                        ));
                    }
                    self.tree_cache = std::mem::take(&mut rows);
                }
                ("EXPLORATOR", "new")
            }
        };
        label(x + 17., y + 29., title, 12., 2, INK, w - 61.);
        self.button(
            R(x + w - 42., y + 8., 31., 30.),
            if self.pane == "files" { "+" } else { "…" },
            action,
            0,
        );
        rule(x + 10., y + 45., w - 20.);
        let entries = if tree { &self.tree_cache } else { &rows };
        self.side_scroll = self.side_scroll.min(entries.len().saturating_sub(shown));
        for (i, (s, cmd, depth, tag, tint)) in entries
            .iter()
            .skip(self.side_scroll)
            .take(shown)
            .cloned()
            .enumerate()
        {
            let yy = y + 52. + i as f64 * 27.;
            let b = R(x + 7., yy, w - 14., 26.);
            let active = cmd.strip_prefix("file:") == Some(self.doc().name.as_str());
            if active {
                b.fill(5., WHITE, 0.12);
                R(b.0, yy + 4., 2., 18.).fill(1., WHITE, 1.)
            } else if b.has(self.mx, self.my) {
                b.fill(5., BORDER, 0.12)
            }
            let px = x + 17. + depth.min(6) as f64 * 14.;
            if depth > 0 {
                line(px - 7., yy, px - 7., yy + 27., BORDER, 0.18, 1.)
            }
            if !tag.is_empty() {
                txt(
                    R(px, yy, 21., 26.),
                    &tag,
                    if tag.len() > 1 { 11. } else { 15. },
                    3,
                    tint,
                )
            }
            let nx = px + if tag.is_empty() { 0. } else { 28. };
            label(
                nx,
                yy + 18.,
                &s,
                13.,
                if cmd.starts_with("dir:") || cmd == "refresh" {
                    2
                } else {
                    0
                },
                if active {
                    WHITE
                } else if depth == 0 || cmd.starts_with("dir:") {
                    INK
                } else {
                    0xcccccc
                },
                x + w - nx - 14.,
            );
            self.hit.push((b, cmd));
        }
        rule(x + 10., y + h - 39., w - 20.);
        label(
            x + 15.,
            y + h - 15.,
            &counted(self.files.len(), "fișier", "fișiere"),
            12.,
            0,
            DIM,
            w - 73.,
        );
        self.button(R(x + w - 50., y + h - 35., 41., 29.), "↻", "refresh", 0);
    }
    fn editor_panel(&mut self, r: R, t: f64) {
        let R(x, y, w, h) = r;
        r.panel(11., 4);
        if let Some(view) = &self.viewer {
            view.draw(r, &mut self.hit);
            return;
        }
        if let Some(map) = &self.impact {
            map.draw(r, (self.mx, self.my), t, self.state.reduced, &mut self.hit);
            return;
        }
        let nt = (((w - 68.) / 147.) as usize).max(1);
        let first = self.active.saturating_sub(nt - 1);
        let tw = ((w - 66.) / nt as f64).min(186.);
        for (i, d) in self.docs.iter().enumerate().skip(first).take(nt) {
            let left = x + 5. + (i - first) as f64 * tw;
            let tab = R(left, y + 4., tw - 2., 39.);
            let current = i == self.active;
            if current {
                tab.fill(6., BORDER, 0.11);
                R(left + 5., y + 42., tw - 10., 2.).fill(1., WHITE, 1.)
            } else if tab.has(self.mx, self.my) {
                tab.fill(6., BORDER, 0.07)
            }
            let (tag, c) = ext(&d.name);
            label(left + 11., y + 29., tag, 12., 3, c, 25.);
            label(
                left + 37.,
                y + 29.,
                leaf(&d.name),
                13.,
                0,
                if current { INK } else { DIM },
                tw - 68.,
            );
            self.hit.push((tab, format!("tab:{i}")));
            let close = R(left + tw - 29., y + 11., 23., 26.);
            txt(
                close,
                if d.dirty() { "●" } else { "×" },
                14.,
                0,
                if d.dirty() || close.has(self.mx, self.my) {
                    WHITE
                } else {
                    FAINT
                },
            );
            self.hit.push((close, format!("close:{i}")));
        }
        self.button(
            R(x + w - 51., y + 7., 39., 31.),
            "◫",
            "split",
            if self.right.is_some() { 1 } else { 0 },
        );
        rule(x + 1., y + 45., w - 2.);
        let n = &self.doc().name;
        label(
            x + 18.,
            y + 67.,
            &format!(
                "{}    ›    {}",
                self.root.file_name().unwrap_or_default().to_string_lossy(),
                n.replace('/', "    ›    ")
            ),
            12.,
            0,
            DIM,
            w - 42.,
        );
        let body = R(x + 2., y + 78., w - 4., h - 87.);
        if let Some(other) = self
            .right
            .filter(|&o| o != self.active && o < self.docs.len())
        {
            let half = (body.2 * 0.5).floor();
            let (first, second) = if self.active < other {
                (self.active, other)
            } else {
                (other, self.active)
            };
            self.source(R(body.0, body.1, half, body.3), first, t);
            self.source(R(body.0 + half, body.1, half, body.3), second, t);
            line(
                body.0 + half,
                body.1,
                body.0 + half,
                body.1 + body.3,
                BORDER,
                0.45,
                1.,
            );
        } else if let Some((other, right)) = self.twin {
            let half = (body.2 * 0.5).floor();
            let last = self.doc().rows.len() - 1;
            for side in [false, true] {
                let mine = self.doc().top;
                if side != right {
                    self.doc_mut().top = other.min(last);
                }
                self.source(R(body.0 + if side { half } else { 0. }, body.1, half, body.3), self.active, t);
                self.doc_mut().top = mine;
            }
            line(body.0 + half, body.1, body.0 + half, body.1 + body.3, BORDER, 0.45, 1.);
        } else {
            self.source(body, self.active, t)
        }
    }
    fn source(&mut self, r: R, id: usize, t: f64) {
        let R(x, y, w, h) = r;
        let d = &self.docs[id];
        let font = self.state.font as f64;
        let lh = (font * 1.53).round();
        let cw = width("M", font, 1).max(1.);
        let nums = (d.rows.len().to_string().len().max(3) as f64 * cw + 40.).round();
        self.logfont = cw;
        self.view_cols = ((w - nums - 18.) / cw) as usize;
        self.view_rows = (h / lh) as usize;
        let tx = x + nums;
        self.areas.push((R(tx, y, w - nums, h), id));
        self.hit.push((r, format!("source:{id}")));
        r.clip();
        let (cr, cc) = d.pos(d.cursor);
        let (a, b) = d.selection();
        let folded = (!d.folds.is_empty()).then(|| d.visible());
        let count = folded.as_ref().map_or(d.rows.len(), Vec::len);
        let start = folded
            .as_ref()
            .map_or(d.top, |rows| rows.partition_point(|p| *p < d.top));
        for (i, index) in (start..count).take(self.view_rows + 1).enumerate() {
            let row = folded.as_ref().map_or(index, |rows| rows[index]);
            let yy = y + lh * i as f64;
            let base = yy + (lh + font * 0.72) * 0.5;
            if cr == row && id == self.active {
                R(x + 3., yy, w - 10., lh).fill(3., SILVER, 0.079);
                R(x + 1., yy + 2., 2., lh - 4.).fill(1., WHITE, 0.86)
            }
            if self
                .state
                .bookmarks
                .iter()
                .any(|(f, n)| f == &d.name && *n == row)
            {
                R(x + 6., yy + lh * 0.5 - 3., 6., 6.).fill(3., SECONDARY, 1.)
            }
            if let Some(condition) = self
                .state
                .breaks
                .get(&d.name)
                .and_then(|b| b.get(&(row + 1)))
            {
                let mark = R(x + 14., yy + lh * 0.5 - 4., 8., 8.);
                mark.edge(4., WHITE, 1.);
                if condition.is_empty() {
                    mark.fill(4., WHITE, 0.93)
                } else {
                    mark.fill(4., DARK, 1.);
                    mark.edge(4., WHITE, 1.);
                }
            }
            let n = format!("{}", row + 1);
            label(
                tx - 31. - width(&n, font - 2., 1),
                base,
                &n,
                font - 2.,
                1,
                if row == cr { WHITE } else { FAINT },
                nums,
            );
            let raw = d.line(row);
            let fold = d.folds.contains(&row);
            if fold || d.foldable(row) {
                let caret = R(tx - 28., yy, 20., lh);
                txt(
                    caret,
                    if fold { "›" } else { "⌄" },
                    14.,
                    0,
                    if fold { WHITE } else { FAINT },
                );
                self.hit.push((caret, format!("fold:{id}:{row}")));
            }
            R(tx - 1., yy, w - nums - 9., lh).clip();
            let begin = d.start(row);
            let end = d.end(row);
            let xpos = |c: usize| tx + (c as f64 - d.horizontal as f64) * cw;
            for (l, u) in std::iter::once(&(a, b)).chain(d.extra.iter()) {
                if *l != *u && *l <= end && *u > begin {
                    let x0 = xpos(d.text[begin..(*l).max(begin)].chars().count());
                    let x1 =
                        xpos(d.text[begin..(*u).min(end)].chars().count() + usize::from(*u > end));
                    R(x0, yy, x1 - x0, lh).fill(1., SILVER, 0.29);
                }
            }
            let mut s = raw
                .chars()
                .skip(d.horizontal)
                .take(self.view_cols + 4)
                .map(|c| if c == '\t' { ' ' } else { c })
                .collect::<String>();
            if fold {
                s.push_str(if raw.trim_end().ends_with('{') { "  … }" } else { "  …" })
            }
            code(tx, base, &s, font, cw, w - nums, self.lang.marks(&d.name, raw), d.horizontal);
            if row == cr
                && self.focus == "editor"
                && id == self.active
                && (t % 1.12 < 0.72 || self.render || self.state.reduced)
            {
                R(
                    xpos(cc),
                    yy + 2.,
                    if self.state.modal != 0 && !self.insert {
                        cw
                    } else {
                        2.
                    },
                    lh - 4.,
                )
                .fill(0., WHITE, 0.94);
            }
            pop();
        }
        if count > self.view_rows {
            let size = (h * self.view_rows as f64 / count as f64).max(21.);
            R(
                x + w - 7.,
                y + (h - size) * start.min(count - self.view_rows) as f64
                    / (count - self.view_rows) as f64,
                3.,
                size,
            )
            .fill(1.5, BORDER, 0.65)
        }
        pop();
    }

    fn resource_chart(&self, R(x, y, w, h): R) {
        let s = &self.resources.snapshot;
        let pct = |p: Option<f64>| p.map_or_else(|| "—".into(), |x| format!("{x:.0}%"));
        let mem = |n: Option<u64>| {
            n.map_or_else(
                || "—".into(),
                |x| format!("{:.1} GiB", x as f64 / 1073741824.),
            )
        };
        let rate =
            |n: Option<f64>| n.map_or_else(|| "—".into(), |x| format!("{:.1} KiB/s", x / 1024.));
        let cols = if w >= 600. { 4 } else { 3 };
        let cw = (w - 20.) / cols as f64;
        for (i, (key, val, history)) in [
            ("CPU", pct(s.cpu_percent), &s.cpu_history),
            ("RAM", mem(s.memory_used_bytes), &s.memory_history),
            ("GPU", pct(s.gpu_percent), &s.gpu_history),
            ("VRAM", mem(s.gpu_memory_used_bytes), &s.gpu_memory_history),
        ]
        .into_iter()
        .take(cols)
        .enumerate()
        {
            let l = x + 15. + i as f64 * cw;
            label(l, y + 63., key, 11., 2, DIM, 38.);
            label(l + 42., y + 63., &val, 13., 1, INK, cw - 50.);
            let bottom = y + h - 55.;
            let span = (bottom - y - 75.).max(1.);
            let dx = (cw - 15.) / 59.;
            for k in 0..3 {
                let b = bottom - k as f64 * span / 2.;
                line(l, b, l + cw - 15., b, BORDER, 0.19, 1.);
            }
            if history.iter().all(|(_, v)| v.is_none()) {
                label(
                    l,
                    bottom - span / 2. + 4.,
                    "Fără date",
                    11.,
                    0,
                    FAINT,
                    cw - 12.,
                );
            }
            let mut last = None;
            for (j, (_, v)) in history.iter().enumerate() {
                let xx = l + (60 - history.len() + j) as f64 * dx;
                if let Some(p) = v {
                    let yy = bottom - p * span / 100.;
                    if let Some((px, py)) = last {
                        line(px, py, xx, yy, WHITE, 0.85, 1.5);
                    }
                    if j + 1 == history.len() {
                        R(xx - 2., yy - 2., 4., 4.).fill(2., WHITE, 1.);
                    }
                    last = Some((xx, yy));
                } else {
                    last = None;
                }
            }
        }
        label(
            x + 15.,
            y + h - 30.,
            &format!(
                "RAM total   {}     ·     Disc liber   {}     ·     {} fire AI",
                mem(s.memory_total_bytes),
                mem(s.disk_available_bytes),
                hardware::workers()
            ),
            12.,
            0,
            SECONDARY,
            w - 25.,
        );
        label(
            x + 15.,
            y + h - 11.,
            &format!(
                "{}     ↓ {}     ↑ {}     ·     {}/60 probe",
                s.network_interface.as_deref().unwrap_or("Rețea"),
                rate(s.network_rx_bps),
                rate(s.network_tx_bps),
                s.cpu_history.len()
            ),
            12.,
            0,
            DIM,
            w - 25.,
        );
    }
    fn dock(&mut self, r: R) {
        let R(x, y, w, h) = r;
        r.panel(10., 0);
        self.hit.push((r, "dockarea".into()));
        self.button(
            R(x + 11., y + 6., 75., 29.),
            "Ieșire",
            "output",
            if self.console == "output" { 1 } else { 0 },
        );
        self.button(
            R(x + 96., y + 6., 124., 29.),
            &format!("Rezultate   {}", self.matches.len()),
            "matches",
            if self.console == "matches" { 1 } else { 0 },
        );
        self.button(R(x + 232., y + 6., 90., 29.), "Probleme", "problems", 0);
        self.button(R(x + w - 123., y + 6., 76., 29.), "Curăță", "clear", 0);
        self.button(R(x + w - 45., y + 6., 34., 29.), "×", "dock", 0);
        rule(x + 12., y + 40., w - 24.);
        if w > 524. {
            self.button(
                R(x + 324., y + 6., 85., 29.),
                "Terminal",
                "pty",
                if self.console == "pty" { 1 } else { 0 },
            );
        }
        if w > 628. && self.console != "pty" {
            self.button(
                R(x + 417., y + 6., 87., 29.),
                "Monitor",
                "resources",
                if self.console == "resources" { 1 } else { 0 },
            );
        }
        if self.console == "forgeplot" {
            if let Some(watch) = &self.watch {
                watch.draw(r);
            }
            return;
        }
        if self.console == "resources" {
            self.resource_chart(r);
            return;
        }
        if self.console == "pty" {
            if w > 610. {
                self.button(
                    R(x + 420., y + 6., 67., 29.),
                    &format!("#{}  ⌄", self.work.idx + 1),
                    "ptylist",
                    3,
                );
            }
            let last = self.shell_line();
            if w > 760. && !last.is_empty() {
                let place = R(x + 500., y + 6., w - 636., 29.);
                label(place.0, y + 25., &last, 12., 1, DIM, place.2);
                self.hit.push((place, "shell:list".into()));
            }
            let area = R(x + 10., y + 44., w - 20., h - 55.);
            self.work.draw_terminal(area);
            self.hit.push((area, "pty".into()));
            return;
        }
        let count = ((h - 46.) / 20.) as usize;
        if self.console == "output" {
            self.console_scroll = self
                .console_scroll
                .min(self.output.len().saturating_sub(count));
            let first = self
                .output
                .len()
                .saturating_sub(count + self.console_scroll);
            for (i, s) in self.output.iter().skip(first).take(count).enumerate() {
                let yy = y + 61. + i as f64 * 20.;
                label(x + 18., yy, "›", 14., 3, SECONDARY, 17.);
                label(
                    x + 36.,
                    yy,
                    s,
                    13.,
                    1,
                    if s.contains("error") {
                        BAD
                    } else if i == 0 {
                        INK
                    } else {
                        DIM
                    },
                    w - 51.,
                );
            }
        } else {
            self.console_scroll = self
                .console_scroll
                .min(self.matches.len().saturating_sub(count));
            for (i, (file, row, s)) in self
                .matches
                .iter()
                .enumerate()
                .skip(self.console_scroll)
                .take(count)
            {
                let yy = y + 61. + (i - self.console_scroll) as f64 * 20.;
                let rr = R(x + 9., yy - 15., w - 18., 20.);
                if rr.has(self.mx, self.my) {
                    rr.fill(4., BORDER, 0.12)
                }
                label(
                    x + 18.,
                    yy,
                    &format!("{} · {}", leaf(file), row + 1),
                    12.,
                    1,
                    SILVER,
                    185.,
                );
                label(x + 212., yy, s.trim(), 13., 1, INK, w - 230.);
                self.hit.push((rr, format!("match:{i}")));
            }
        }
    }
    fn chat(&mut self, r: R, t: f64) {
        let R(x, y, w, h) = r;
        r.glass(11., 0, 0);
        self.hit.push((r, "chatarea".into()));
        label(x + 16., y + 29., "CHAT", 12., 2, INK, 45.);
        self.button(
            R(x + 63., y + 8., 78., 30.),
            if self.team.running {
                "● Echipă"
            } else {
                "Echipă"
            },
            "team:show",
            1,
        );
        let title = self.state.active().title.clone();
        self.button(
            R(x + 146., y + 8., w - 200., 30.),
            &format!("{title}  ⌄"),
            "sessions",
            0,
        );
        self.button(R(x + w - 47., y + 8., 35., 30.), "+", "newchat", 3);
        rule(x + 11., y + 45., w - 22.);
        let modes = R(x + 11., y + 56., w - 22., 37.);
        modes.fill(8., WHITE, 0.025);
        modes.edge(8., WHITE, 0.164);
        let bw = (w - 32.) / 6.;
        for (i, s) in ["Ask", "Edit", "Review", "Plan", "Lot", "Agent"]
            .iter()
            .enumerate()
        {
            self.button(
                R(x + 13. + (bw + 1.) * i as f64, y + 58., bw, 33.),
                s,
                &format!("mode:{i}"),
                if self.mode == i { 1 } else { 0 },
            )
        }
        let msg = R(x + 14., y + h - 157., w - 28., 141.);
        let extra = self.state.chats.len() > 1;
        if extra {
            let first = self.state.current.saturating_sub(2);
            let width = (w - 32.) / 3.;
            for i in first..(first + 3).min(self.state.chats.len()) {
                let chat = &self.state.chats[i];
                let label = format!(
                    "{}{}",
                    if chat.queue.iter().any(|j| j.status == "în curs") {
                        "● "
                    } else {
                        ""
                    },
                    chat.title.chars().take(11).collect::<String>()
                );
                self.button(
                    R(
                        x + 12. + (width + 3.) * (i - first) as f64,
                        y + 99.,
                        width,
                        28.,
                    ),
                    &label,
                    &format!("chat:{i}"),
                    if self.state.current == i { 3 } else { 0 },
                )
            }
        }
        let offset = if extra { 34. } else { 0. };
        use crate::voice::Phase;
        let area = R(
            x + 15.,
            y + 102. + offset,
            w - 30.,
            (h - 294. - offset).max(85.),
        );
        let streaming = !self.stream.is_empty() && self.job_session == self.state.current;
        let empty = self.state.active().log.is_empty()
            && !streaming
            && self.talk.partial.is_empty()
            && !self.talk.active();
        let phase = self.talk.phase;
        let live = matches!(phase, Phase::Hearing | Phase::Speaking);
        let shade = if phase == Phase::Speaking {
            SILVER
        } else {
            WHITE
        };
        let space = if empty {
            (area.3 - 101.).clamp(28., 245.)
        } else {
            (area.3 * 0.36).min(area.3 - 158.).clamp(0., 190.)
        };
        let top = area.1
            + if empty {
                ((area.3 - space - 112.) * 0.42).max(0.)
            } else {
                0.
            };
        if space > 25. {
            let mw = (space * 1.29).min(w - 46.);
            let mh = mw / 1.29;
            let logo = R(
                (x + (w - mw) * 0.5).round(),
                (top + (space - mh) * 0.5).round(),
                mw,
                mh,
            );
            let supersample = if self.pace.eco { 0.88 } else { 1.6 };
            let (ww, hh) = ((mw * supersample) as usize, (mh * supersample) as usize);
            if self.person() {
                self.draw_person(logo, t, true);
            } else {
                let data = self.field.responding(
                    ww,
                    hh,
                    t as f32 - argus_particles::ASSEMBLY,
                    View::Mark,
                    self.talk.signal(self.state.reduced),
                );
                logo.rgba(&data, ww, hh);
            }
            self.hit.push((logo, "dialogue".into()));
        }
        let mut baseline = top + space;
        if empty && area.3 > 250. {
            txt(R(x, baseline, w, 30.), "ARGUS", 20., 2, INK);
            baseline += 32.;
        }
        if !empty && area.3 > 200. {
            if live {
                let bx = x + w * 0.5 - 42.;
                for (i, p) in self.talk.history.iter().enumerate() {
                    let amp = if self.state.reduced || self.talk.paused() {
                        1.
                    } else {
                        1. + (9. * (*p as f64))
                    };
                    let tx = bx + i as f64 * 4.;
                    line(
                        tx,
                        baseline + 10. - amp,
                        tx,
                        baseline + 10. + amp,
                        shade,
                        0.45 + *p as f64 * 0.5,
                        2.,
                    );
                }
            }
            baseline += 21.;
        }
        let status = if self.talk.paused() {
            "Pauză · F9 pentru continuare"
        } else if !self.talk.status.is_empty() {
            self.talk.status.as_str()
        } else if self.talk.listening() && self.state.wake {
            "Microfon deschis · spune „Hey ARGUS”"
        } else if empty {
            [
                "Întreabă despre codul deschis",
                "Propune o modificare de fișier",
                "Verifică selecția sau fișierul",
                "Planifică folosind indexul local",
                "Propune editări în filele deschise",
                "Propune o acțiune cu aprobare",
            ][self.mode]
        } else if streaming {
            "ARGUS scrie…"
        } else {
            "Conversație locală"
        };
        txt(
            R(area.0, baseline, area.2, 24.),
            status,
            13.,
            if live { 2 } else { 0 },
            if live { shade } else { DIM },
        );
        let controls_y = baseline + 33.;
        let cw = (area.2 - 52.) * 0.5;
        let can_interrupt = matches!(phase, Phase::Speaking | Phase::Waiting);
        let stop = self.talk.active();
        for (i, (a, name, sym, high)) in [
            (
                "mic",
                if phase == Phase::Hearing {
                    "Trimite"
                } else if can_interrupt {
                    "Întrerupe"
                } else {
                    "Microfon"
                },
                "mic",
                phase == Phase::Hearing,
            ),
            (
                if stop { "silence" } else { "dialog" },
                if stop { "Oprește" } else { "Dialog" },
                if stop { "stop" } else { "wave" },
                !stop,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let b = R(area.0 + (cw + 7.) * i as f64, controls_y, cw, 35.);
            let col = if high { WHITE } else { INK };
            b.fill(
                8.,
                if high { WHITE } else { BORDER },
                if b.has(self.mx, self.my) {
                    0.22
                } else if high {
                    0.115
                } else {
                    0.083
                },
            );
            b.edge(
                8.,
                if high { WHITE } else { BORDER },
                if high { 0.33 } else { 0.17 },
            );
            let sz = if cw < 115. { 12. } else { 13. };
            let text_w = width(name, sz, 2);
            let left = b.0 + ((cw - text_w - 27.) * 0.5).max(3.);
            if sym == "stop" {
                R(left + 4., controls_y + 12., 11., 11.).fill(2., col, 1.);
            } else {
                icon(R(left, controls_y, 19., 35.), sym, col);
            }
            label(left + 27., controls_y + 22., name, sz, 2, col, cw - 27.);
            self.hit.push((b, a.into()));
        }
        let b = R(area.0 + area.2 - 38., controls_y, 38., 35.);
        let speaker = self.talk.read_aloud;
        b.fill(
            8.,
            if speaker { WHITE } else { BORDER },
            if b.has(self.mx, self.my) { 0.23 } else { 0.11 },
        );
        if phase == Phase::Speaking {
            if self.talk.paused() {
                txt(b, "▶", 15., 2, WHITE);
            } else {
                for dx in [14., 21.] {
                    R(b.0 + dx, b.1 + 10., 3., 15.).fill(1., WHITE, 1.);
                }
            }
            self.hit.push((b, "pauseaudio".into()));
        } else {
            icon(
                b,
                if speaker { "speaker" } else { "silent" },
                if speaker { WHITE } else { DIM },
            );
            self.hit.push((b, "speaker".into()));
        }
        if empty {
            if controls_y + 88. < area.1 + area.3 && !stop {
                if self.ai.active.is_empty() {
                    self.button(
                        R(x + w * 0.5 - 88., controls_y + 51., 176., 30.),
                        "Alege modelul",
                        "side:model",
                        0,
                    );
                } else {
                    txt(
                        R(x, controls_y + 51., w, 30.),
                        "F4   Microfon      F7   Dialog",
                        12.,
                        1,
                        DIM,
                    );
                }
            }
        } else {
            let yy = controls_y + 51.;
            let messages = R(area.0, yy, area.2, (area.1 + area.3 - yy).max(0.));
            rule(area.0 + 2., yy - 5., area.2 - 4.);
            let nch = ((messages.2 - 24.) / width("M", 13., 1)).max(8.) as usize;
            let partial = if self.agent.is_some() {
                // The action arrives as data; its description is shown instead.
                std::borrow::Cow::from(self.agent_progress())
            } else {
                String::from_utf8_lossy(&self.stream)
            };
            let ch = self.state.active();
            let utterance = &self.talk.partial;
            let lines = conversation(
                ch.log
                    .iter()
                    .filter(|(r, _)| r != "Context")
                    .map(|(r, t)| (r.as_str(), t.as_str()))
                    .chain(streaming.then_some(("ARGUS", partial.as_ref())))
                    .chain((!utterance.is_empty()).then_some(("Tu · în curs", utterance.as_str()))),
                nch,
                self.chat_scroll
                    .saturating_add((messages.3 / 19.) as usize + 1),
            );
            let count = (messages.3 / 19.) as usize;
            self.chat_scroll = self.chat_scroll.min(lines.len().saturating_sub(count));
            messages.clip();
            for (i, (s, c)) in lines
                .iter()
                .skip(lines.len().saturating_sub(count + self.chat_scroll))
                .take(count)
                .enumerate()
            {
                let y = messages.1 + 15. + i as f64 * 19.;
                let role = *c == WHITE || *c == SILVER;
                if role {
                    R(messages.0 + 5., y - 8., 6., 6.).fill(3., *c, 0.95);
                }
                label(
                    messages.0 + 18.,
                    y,
                    s,
                    13.,
                    if role { 2 } else { 1 },
                    *c,
                    messages.2 - 21.,
                );
            }
            pop();
        }
        let context = if self.ticket.is_some() && self.ticket_ready() {
            self.hit
                .push((R(x + 14., msg.1 - 33., w - 28., 32.), "tool8".into()));
            "Analizează cererea Agent →".into()
        } else if self.mode == 4 {
            format!("{} file deschise", self.docs.len())
        } else if self.mode == 3 {
            "Index de proiect".to_owned()
        } else if self.mode != 1 && !self.doc().selected().is_empty() {
            format!(
                "Selecție · {} caractere",
                self.doc().selected().chars().count()
            )
        } else {
            self.doc().name.clone()
        };
        label(
            x + 20.,
            msg.1 - 13.,
            &format!("↳  {context}"),
            12.,
            1,
            SILVER,
            w - 41.,
        );
        msg.fill(10., DARK, 0.77);
        msg.edge(10., if self.focus == "chat" { WHITE } else { BORDER }, 0.49);
        self.hit.push((msg, "focus".into()));
        let draft = &self.state.active().draft;
        if draft.is_empty() && self.focus != "chat" {
            label(
                msg.0 + 14.,
                msg.1 + 26.,
                "Scrie un mesaj…",
                14.,
                0,
                DIM,
                msg.2 - 28.,
            )
        } else {
            let text = format!("{draft}{}", if self.focus == "chat" { "│" } else { "" });
            let lines = wrap(&text, ((msg.2 - 30.) / width("M", 14., 1)) as usize);
            for (i, s) in lines.iter().skip(lines.len().saturating_sub(4)).enumerate() {
                label(
                    msg.0 + 14.,
                    msg.1 + 24. + i as f64 * 20.,
                    s,
                    14.,
                    1,
                    INK,
                    msg.2 - 26.,
                )
            }
        }
        let by = msg.1 + msg.3 - 44.;
        let state = if self.ai.busy
            && !self.state.active().draft.is_empty()
            && self.job_session == self.state.current
        {
            "Ctrl+Enter · Ajustează".to_string()
        } else if self.ai.busy {
            self.ai.status.clone()
        } else if !self.ai.active.is_empty() {
            format!("Prompt activ · {}", self.ai.active)
        } else if self.auto {
            "Pornire automată".into()
        } else {
            "GGUF local".into()
        };
        label(msg.0 + 14., by + 21., &state, 12., 0, DIM, msg.2 - 132.);
        self.hit
            .push((R(msg.0 + 11., by, msg.2 - 128., 32.), "side:model".into()));
        if self.ai.busy {
            if !self.state.active().draft.trim().is_empty() && !self.ai.active.is_empty() {
                self.button(
                    R(msg.0 + msg.2 - 113., by, 102., 33.),
                    "+ În coadă",
                    "send",
                    2,
                );
                return;
            }
            self.button(R(msg.0 + msg.2 - 115., by, 104., 33.), "Oprește", "stop", 1)
        } else {
            self.button(
                R(msg.0 + msg.2 - 108., by, 97., 33.),
                "Trimite  ↑",
                "send",
                2,
            )
        }
    }
    fn overlay(&mut self, w: f64, h: f64) {
        self.hit.clear();
        self.areas.clear();
        R(0., 0., w, h).fill(0., 0x010101, 0.68);
        if let Some(p) = &self.pending {
            let r = R(w * 0.1, 65., w * 0.8, h - 130.);
            let R(x, y, b, m) = r;
            r.fill(14., 0x141414, 1.);
            r.edge(14., BORDER, 0.5);
            label(x + 25., y + 36., &p.title, 18., 2, INK, b - 80.);
            rule(x + 17., y + 55., b - 34.);
            let mut visible = Vec::new();
            let rows = ((m - 123.) / 21.) as usize;
            for c in &p.changes {
                visible.push((
                    format!(
                        "  {}   ·   {}",
                        c.path,
                        if c.after.is_none() {
                            "Ștergere"
                        } else if c.before.is_none() {
                            "Creare"
                        } else {
                            "Modificare"
                        }
                    ),
                    WHITE,
                ));
                let a = c
                    .before
                    .as_deref()
                    .unwrap_or("")
                    .lines()
                    .collect::<Vec<_>>();
                let d = c.after.as_deref().unwrap_or("").lines().collect::<Vec<_>>();
                let begin = a.iter().zip(&d).take_while(|(l, r)| l == r).count();
                let suffix = a[begin..]
                    .iter()
                    .rev()
                    .zip(d[begin..].iter().rev())
                    .take_while(|(l, r)| l == r)
                    .count();
                for line in &a[begin.saturating_sub(2)..begin] {
                    visible.push((format!("  {line}"), DIM))
                }
                for line in &a[begin..a.len() - suffix] {
                    visible.push((format!("- {line}"), BAD))
                }
                for line in &d[begin..d.len() - suffix] {
                    visible.push((format!("+ {line}"), SECONDARY))
                }
                for line in a[a.len() - suffix..].iter().take(2) {
                    visible.push((format!("  {line}"), DIM))
                }
            }
            let start = p.top.min(visible.len().saturating_sub(rows));
            for (i, (s, c)) in visible.iter().skip(start).take(rows).enumerate() {
                let base = y + 79. + i as f64 * 21.;
                R(x + 13., base - 16., b - 26., 21.).fill(0., *c, 0.07);
                label(x + 24., base, s, 14., 1, *c, b - 49.)
            }
            label(
                x + 22.,
                y + m - 27.,
                &format!(
                    "{} fișiere   ·   rândul {} din {}",
                    p.changes.len(),
                    start + 1,
                    visible.len()
                ),
                13.,
                0,
                DIM,
                b - 575.,
            );
            self.pending.as_mut().unwrap().top = start;
            if self.root.join(".git").exists() {
                self.button(R(x + b - 511., y + m - 50., 177., 35.), "Pe altă ramură", "aside", 1);
            }
            self.button(
                R(x + b - 321., y + m - 50., 117., 35.),
                "Renunță",
                "decline",
                3,
            );
            self.button(
                R(x + b - 190., y + m - 50., 168., 35.),
                "Aplică pe disc",
                "apply",
                2,
            );
        } else if let Some(q) = &self.query {
            let count = q.items.len().min(12);
            let b = (w * 0.58).min(790.);
            let x = ((w - b) / 2.).floor();
            let y = 84.;
            let r = R(x, y, b, 121. + count as f64 * 33.);
            r.fill(12., 0x151515, 1.);
            r.edge(12., BORDER, 0.55);
            label(x + 21., y + 31., &q.title, 15., 2, INK, b - 111.);
            label(x + b - 68., y + 31., "Esc", 13., 1, DIM, 55.);
            let field = R(x + 16., y + 47., b - 32., 39.);
            field.fill(6., DARK, 0.95);
            field.edge(6., WHITE, 0.53);
            let s = q
                .text
                .chars()
                .rev()
                .take(((b - 80.) / width("M", 15., 1)) as usize)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<String>();
            label(x + 28., y + 73., &format!("{s}│"), 15., 1, INK, b - 55.);
            let base = q.selected.saturating_sub(count.saturating_sub(1));
            for (i, (item, _)) in q.items.iter().enumerate().skip(base).take(count) {
                let row = R(x + 15., y + 94. + (i - base) as f64 * 33., b - 30., 32.);
                if q.selected == i || row.has(self.mx, self.my) {
                    row.fill(6., if q.selected == i { WHITE } else { BORDER }, 0.13)
                }
                label(
                    x + 29.,
                    row.1 + 21.,
                    item,
                    14.,
                    0,
                    if q.selected == i { WHITE } else { INK },
                    b - 66.,
                );
                self.hit.push((row, format!("select:{i}")));
            }
        }
    }
}

impl App {
    fn draw_merge(&mut self, w: f64, h: f64) {
        self.hit.clear();
        self.areas.clear();
        let m = self.merge.as_ref().unwrap();
        let b = &m.blocks[m.at];
        let chosen = b.chosen;
        R(0., 0., w, h).fill(0., 0x010101, 0.86);
        R(24., 38., w - 48., h - 76.).glass(14., 0, 0);
        let status = format!(
            "Conflict  {} / {}      ·      {} rezolvate",
            m.at + 1,
            m.blocks.len(),
            m.blocks.iter().filter(|b| b.chosen > 0).count()
        );
        label(52., 80., &status, 19., 2, INK, w - 350.);
        let cw = (w - 108.) / 3.;
        let rows = ((h - 265.) / 21.).max(1.) as usize;
        for (i, (title, color)) in [("Local", WHITE), ("Bază", DIM), ("Propus", SUBTLE)]
            .iter()
            .enumerate()
        {
            let x = 43. + i as f64 * (cw + 11.);
            R(x, 104., cw, h - 283.).fill(8., DARK, 0.94);
            label(x + 12., 133., title, 15., 2, *color, cw - 24.);
            if i == 1 && !b.has_base {
                label(
                    x + 12.,
                    165.,
                    "Baza lipsește din marcaje",
                    13.,
                    1,
                    DIM,
                    cw - 24.,
                );
                continue;
            }
            for (r, line) in b.sides[i]
                .lines()
                .skip(m.scroll)
                .take(rows.saturating_sub(3))
                .enumerate()
            {
                label(
                    x + 12.,
                    163. + 21. * r as f64,
                    &line.replace('\t', "    "),
                    13.,
                    1,
                    INK,
                    cw - 24.,
                );
            }
        }
        for (i, (title, act)) in [
            ("Păstrează local", "merge:ours"),
            ("Păstrează ambele", "merge:both"),
            ("Păstrează propus", "merge:theirs"),
        ]
        .iter()
        .enumerate()
        {
            self.button(
                R(43. + i as f64 * (cw + 11.), h - 167., cw, 38.),
                title,
                act,
                if chosen == [1, 3, 2][i] { 1 } else { 0 },
            );
        }
        self.button(R(w - 292., 54., 112., 36.), "Anterior", "merge:previous", 0);
        self.button(R(w - 170., 54., 123., 36.), "Următor", "merge:next", 0);
        self.button(R(43., h - 102., 80., 34.), "Sus", "merge:up", 0);
        self.button(R(130., h - 102., 80., 34.), "Jos", "merge:down", 0);
        self.button(
            R(w - 374., h - 102., 112., 34.),
            "Renunță",
            "merge:close",
            0,
        );
        self.button(
            R(w - 252., h - 102., 205., 34.),
            "Vezi modificările",
            "merge:preview",
            1,
        );
    }
}
