//! A buffer is owned by the caller. No window handle or file system access.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
#[derive(Clone, Serialize, Deserialize)]
pub struct Change {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}
/// The largest text the editor opens. Project sweeps use lower limits.
pub const LARGEST: usize = 48_000_000;
const STEPS: usize = 4096;
const MEMORY: usize = 64_000_000;
/// The carets before or after a step.
#[derive(Clone, Default)]
struct Carets {
    cursor: usize,
    anchor: usize,
    extra: Vec<(usize, usize)>,
}
/// Opened minus closed braces, without those in strings and line comments.
fn braces(line: &str) -> i32 {
    let mut depth = 0;
    let mut quote = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(_), '\\') => {
                chars.next();
            }
            (Some(q), c) if c == q => quote = None,
            (Some(_), _) => {}
            (None, '"' | '`') => quote = Some(c),
            // A short character literal. Lifetimes and apostrophes stay text.
            (None, '\'') => {
                let mut next = chars.clone();
                if next.next() == Some('\\') {
                    next.next();
                }
                if next.next() == Some('\'') {
                    chars = next;
                }
            }
            (None, '/') if chars.peek() == Some(&'/') => break,
            (None, '{') => depth += 1,
            (None, '}') => depth -= 1,
            _ => {}
        }
    }
    depth
}
/// One replacement. The place is valid after the previous parts of the step.
#[derive(Clone)]
struct Part {
    at: usize,
    old: String,
    new: String,
}
#[derive(Clone, Default)]
struct Step {
    parts: Vec<Part>,
    before: Carets,
    after: Carets,
}
impl Step {
    fn size(&self) -> usize {
        self.parts.iter().map(|p| p.old.len() + p.new.len() + 64).sum()
    }
}
pub struct Doc {
    pub name: String,
    pub original: Option<String>,
    pub text: String,
    pub cursor: usize,
    pub anchor: usize,
    pub top: usize,
    pub horizontal: usize,
    pub rows: Vec<usize>,
    pub folds: BTreeSet<usize>,
    pub extra: Vec<(usize, usize)>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    history: usize,
    pub crlf: bool,
    /// The places of an inserted snippet, and the group the carets are in.
    stops: Vec<Vec<(usize, usize)>>,
    stop: usize,
}
/// Draws over or changes the character before it.
fn joins(c: char) -> bool {
    matches!(c as u32, 0x300..=0x36f | 0x483..=0x489 | 0x591..=0x5bd | 0x610..=0x61a | 0x64b..=0x65f | 0x900..=0x903 | 0x93a..=0x93c | 0x93e..=0x94f
        | 0xe31 | 0xe34..=0xe3a | 0xe47..=0xe4e | 0x1ab0..=0x1aff | 0x1dc0..=0x1dff | 0x200d | 0x20d0..=0x20ff | 0x3099..=0x309a
        | 0xfe00..=0xfe0f | 0xfe20..=0xfe2f | 0x1f3fb..=0x1f3ff | 0xe0020..=0xe007f | 0xe0100..=0xe01ef)
}
fn flag(c: char) -> bool {
    matches!(c as u32, 0x1f1e6..=0x1f1ff)
}
impl Doc {
    pub fn from(name: String, src: Option<String>) -> Self {
        let crlf = src.as_ref().is_some_and(|t| t.contains("\r\n"));
        let text = src.as_deref().unwrap_or("").replace("\r\n", "\n");
        let mut d = Self {
            name,
            original: src,
            text,
            cursor: 0,
            anchor: 0,
            top: 0,
            horizontal: 0,
            rows: vec![],
            folds: BTreeSet::new(),
            extra: vec![],
            undo: vec![],
            redo: vec![],
            history: 0,
            crlf,
            stops: vec![],
            stop: 0,
        };
        d.index();
        d
    }
    pub fn dirty(&self) -> bool {
        match &self.original {
            None => true,
            Some(s) if !self.crlf => &self.text != s,
            // Only lengths are compared until they agree, so typing stays cheap.
            Some(s) => {
                s.len() != self.text.len() + s.matches("\r\n").count()
                    || !s.split("\r\n").flat_map(|l| [l, "\n"]).flat_map(str::bytes).take(self.text.len()).eq(self.text.bytes())
            }
        }
    }
    pub fn saved(&self) -> String {
        if self.crlf {
            self.text.replace('\n', "\r\n")
        } else {
            self.text.clone()
        }
    }
    pub fn change(&self) -> Change {
        Change {
            path: self.name.clone(),
            before: self.original.clone(),
            after: Some(self.saved()),
        }
    }
    pub fn index(&mut self) {
        self.rows.clear();
        self.rows.push(0);
        self.rows
            .extend(self.text.match_indices('\n').map(|(i, _)| i + 1));
        self.folds.clear();
        self.top = self.top.min(self.rows.len() - 1);
    }
    pub fn start(&self, line: usize) -> usize {
        self.rows.get(line).copied().unwrap_or(self.text.len())
    }
    pub fn end(&self, line: usize) -> usize {
        self.rows
            .get(line + 1)
            .map(|p| p - 1)
            .unwrap_or(self.text.len())
    }
    pub fn line(&self, i: usize) -> &str {
        &self.text[self.start(i)..self.end(i)]
    }
    pub fn pos(&self, at: usize) -> (usize, usize) {
        let n = self.rows.partition_point(|p| *p <= at).saturating_sub(1);
        (n, self.text[self.start(n)..at].chars().count())
    }
    pub fn at(&self, line: usize, col: usize) -> usize {
        let line = line.min(self.rows.len() - 1);
        self.line(line)
            .char_indices()
            .nth(col)
            .map(|(n, _)| self.start(line) + n)
            .unwrap_or(self.end(line))
    }
    /// The last row hidden when this row is folded. Braces decide first, then
    /// the indentation, as in Python, YAML and Markdown lists.
    pub fn fold_end(&self, n: usize) -> Option<usize> {
        let mut depth = braces(self.line(n));
        if depth > 0 {
            for i in n + 1..self.rows.len() {
                depth += braces(self.line(i));
                if depth <= 0 {
                    return (i > n + 1 || !self.line(i).trim().is_empty()).then_some(i);
                }
            }
            return (n + 1 < self.rows.len()).then(|| self.rows.len() - 1);
        }
        let indent = |s: &str| s.len() - s.trim_start().len();
        let head = self.line(n);
        if head.trim().is_empty() || head.trim_start().starts_with(['}', ')', ']']) {
            return None;
        }
        let own = indent(head);
        let mut last = None;
        for i in n + 1..self.rows.len() {
            let l = self.line(i);
            if l.trim().is_empty() {
                continue;
            }
            if indent(l) <= own {
                break;
            }
            last = Some(i);
        }
        last
    }
    /// Cheap enough to ask for every row on the screen.
    pub fn foldable(&self, n: usize) -> bool {
        let head = self.line(n);
        if braces(head) > 0 {
            return n + 1 < self.rows.len();
        }
        let indent = |s: &str| s.len() - s.trim_start().len();
        !head.trim().is_empty()
            && !head.trim_start().starts_with(['}', ')', ']'])
            && (n + 1..self.rows.len().min(n + 12))
                .map(|i| self.line(i))
                .find(|l| !l.trim().is_empty())
                .is_some_and(|l| indent(l) > indent(head))
    }
    pub fn visible(&self) -> Vec<usize> {
        let mut indices = vec![];
        let mut n = 0;
        while n < self.rows.len() {
            indices.push(n);
            n = if self.folds.contains(&n) { self.fold_end(n).unwrap_or(n) + 1 } else { n + 1 };
        }
        indices
    }
    pub fn toggle_fold(&mut self, n: usize) {
        if self.folds.remove(&n) || n >= self.rows.len() {
            return;
        }
        if self.fold_end(n).is_some() {
            self.folds.insert(n);
            self.go(self.start(n), false);
        }
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.cursor.min(self.anchor), self.cursor.max(self.anchor))
    }
    pub fn selected(&self) -> &str {
        let (a, b) = self.selection();
        &self.text[a..b]
    }
    pub fn go(&mut self, i: usize, shift: bool) {
        let mut pos = i.min(self.text.len());
        while !self.text.is_char_boundary(pos) {
            pos -= 1
        }
        self.cursor = pos;
        if !shift {
            self.anchor = pos
        }
        self.extra.clear();
    }
    /// The start of the character seen before a place. Accents, skin tones,
    /// flags and joined emoji are one character for the person who types.
    pub fn prev(&self, i: usize) -> usize {
        let mut it = self.text[..i].char_indices().rev().peekable();
        let Some((mut at, mut c)) = it.next() else { return 0 };
        if flag(c) {
            let run = self.text[..i].chars().rev().take_while(|c| flag(*c)).count();
            return if run % 2 == 0 { it.next().map_or(at, |p| p.0) } else { at };
        }
        while let Some(&(p, before)) = it.peek() {
            if before == '\n' || !(joins(c) || before == '\u{200d}') {
                break;
            }
            (at, c) = (p, before);
            it.next();
        }
        at
    }
    pub fn next(&self, i: usize) -> usize {
        let mut it = self.text[i..].char_indices().peekable();
        let Some((_, first)) = it.next() else { return i };
        let mut end = i + first.len_utf8();
        if first == '\n' {
            return end;
        }
        if flag(first) {
            return it.next().filter(|p| flag(p.1)).map_or(end, |p| i + p.0 + p.1.len_utf8());
        }
        let mut last = first;
        while let Some((p, c)) = it.next() {
            if c == '\n' || !(joins(c) || last == '\u{200d}') {
                break;
            }
            end = i + p + c.len_utf8();
            last = c;
        }
        end
    }
    fn carets(&self) -> Carets {
        Carets {
            cursor: self.cursor,
            anchor: self.anchor,
            extra: self.extra.clone(),
        }
    }
    /// Replaces a range and moves only the line starts behind it.
    fn splice(&mut self, at: usize, removed: usize, new: &str) {
        let end = at + removed;
        let first = self.rows.partition_point(|p| *p <= at);
        let last = self.rows.partition_point(|p| *p <= end);
        let starts = new.match_indices('\n').map(|(i, _)| at + i + 1).collect::<Vec<_>>();
        if !self.folds.is_empty() {
            // Folds behind the change keep their line; a changed one opens.
            let (top, moved) = (first - 1, starts.len() as isize - (last - first) as isize);
            self.folds = std::mem::take(&mut self.folds)
                .into_iter()
                .filter(|n| *n < top || *n >= last)
                .map(|n| if n < top { n } else { (n as isize + moved) as usize })
                .collect();
        }
        for p in &mut self.rows[last..] {
            *p = *p - removed + new.len();
        }
        self.rows.splice(first..last, starts);
        self.text.replace_range(at..end, new);
        let current = self.stop;
        for (i, group) in self.stops.iter_mut().enumerate() {
            group.retain_mut(|(a, b)| {
                let inside = *a <= at && *b >= end;
                if inside && (i == current || *a < at) {
                    *b = *b - removed + new.len();
                } else if *a >= end {
                    *a = *a - removed + new.len();
                    *b = *b - removed + new.len();
                } else if *b > at {
                    return false;
                }
                true
            });
        }
        self.top = self.top.min(self.rows.len() - 1);
    }
    fn record(&mut self, step: Step) {
        self.redo.clear();
        self.history += step.size();
        self.undo.push(step);
        let mut drop = self.undo.len().saturating_sub(STEPS);
        let mut size = self.history;
        for s in &self.undo[..drop] {
            size -= s.size().min(size);
        }
        while size > MEMORY && drop + 1 < self.undo.len() {
            size -= self.undo[drop].size().min(size);
            drop += 1;
        }
        self.undo.drain(..drop);
        self.history = size;
    }
    pub fn undo(&mut self, redo: bool) {
        let step = if redo {
            self.redo.pop()
        } else {
            self.undo.pop()
        };
        let Some(step) = step else { return };
        if redo {
            for p in &step.parts {
                self.splice(p.at, p.old.len(), &p.new);
            }
        } else {
            for p in step.parts.iter().rev() {
                self.splice(p.at, p.new.len(), &p.old);
            }
        }
        let to = if redo { &step.after } else { &step.before };
        self.cursor = to.cursor;
        self.anchor = to.anchor;
        self.extra = to.extra.clone();
        if redo {
            self.history += step.size();
            self.undo.push(step)
        } else {
            self.history -= step.size().min(self.history);
            self.redo.push(step)
        }
    }
    pub fn select_more(&mut self, all: bool) {
        if self.cursor == self.anchor {
            let word = |c: char| c.is_alphanumeric() || c == '_';
            while self.anchor > 0
                && self.text[..self.anchor]
                    .chars()
                    .next_back()
                    .is_some_and(word)
            {
                self.anchor = self.prev(self.anchor)
            }
            while self.text[self.cursor..].chars().next().is_some_and(word) {
                self.cursor = self.next(self.cursor)
            }
            if !all {
                return;
            }
        }
        let (a, b) = self.selection();
        if a == b {
            return;
        }
        let pattern = self.text[a..b].to_owned();
        let mut ranges = self.extra.clone();
        ranges.push((a, b));
        for (i, s) in self.text.match_indices(&pattern) {
            let end = i + s.len();
            if !ranges.iter().any(|&(lo, hi)| i < hi && end > lo) {
                self.extra.push((i, end));
                if !all || self.extra.len() >= 2047 {
                    break;
                }
            }
        }
    }
    /// Changes made until the returned call form a single undo step.
    pub fn group_start(&mut self) -> impl FnOnce(&mut Doc) {
        let before = self.carets();
        let saved = std::mem::take(&mut self.undo);
        let size = std::mem::take(&mut self.history);
        move |doc| {
            let steps = std::mem::replace(&mut doc.undo, saved);
            doc.history = size;
            let parts = steps.into_iter().flat_map(|s| s.parts).collect::<Vec<_>>();
            if !parts.is_empty() {
                let after = doc.carets();
                doc.record(Step {
                    parts,
                    before,
                    after,
                });
            }
        }
    }
    pub fn edit(&mut self, insert: &str, delete: i8) {
        let mut parts = self.extra.clone();
        parts.push(self.selection());
        parts.sort_unstable();
        parts.dedup();
        for r in &mut parts {
            if r.0 == r.1 {
                if delete < 0 {
                    r.0 = self.prev(r.0)
                } else if delete > 0 {
                    r.1 = self.next(r.1)
                }
            }
        }
        if parts.windows(2).any(|p| p[0].1 > p[1].0)
            || self
                .text
                .len()
                .saturating_add(parts.len().saturating_mul(insert.len()))
                > LARGEST
        {
            return;
        }
        let before = self.carets();
        let mut changes = vec![];
        let mut positions = vec![];
        let mut moved = 0isize;
        for (a, b) in parts {
            let at = (a as isize + moved) as usize;
            let old = self.text[at..at + b - a].to_owned();
            moved += insert.len() as isize - (b - a) as isize;
            positions.push(at + insert.len());
            if old != insert {
                changes.push(Part {
                    at,
                    old,
                    new: insert.into(),
                });
                self.splice(at, b - a, insert);
            }
        }
        self.cursor = positions[0];
        self.anchor = self.cursor;
        self.extra = positions[1..].iter().map(|&i| (i, i)).collect();
        if !changes.is_empty() {
            let after = self.carets();
            self.record(Step {
                parts: changes,
                before,
                after,
            });
        }
    }
    /// Puts a snippet over the selection and enters its first place.
    /// Equal numbers are written together, through the additional carets.
    pub fn insert_snippet(&mut self, text: &str, places: &[Vec<(usize, usize)>]) {
        let single = self.extra.is_empty();
        let at = self.selection().0;
        let margin = self.text[self.start(self.pos(at).0)..at]
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .collect::<String>();
        let deep = |s: &str| s.replace('\n', &format!("\n{margin}"));
        self.leave_snippet();
        self.edit(&deep(text), 0);
        if single {
            self.stops = places
                .iter()
                .map(|g| g.iter().map(|&(a, b)| (at + deep(&text[..a]).len(), at + deep(&text[..b]).len())).collect())
                .collect();
            self.enter(0);
        }
    }
    pub fn leave_snippet(&mut self) {
        self.stops.clear();
        self.stop = 0;
    }
    fn enter(&mut self, i: usize) {
        self.stop = i;
        if let Some((&(a, b), rest)) = self.stops.get(i).and_then(|g| g.split_first()) {
            let rest = rest.to_vec();
            self.go(a, false);
            self.go(b, true);
            self.extra = rest;
        }
        if i + 1 >= self.stops.len() {
            self.leave_snippet();
        }
    }
    /// The next or the previous place. False when the caret left the snippet.
    pub fn next_stop(&mut self, back: bool) -> bool {
        let (a, b) = self.selection();
        if !self.stops.get(self.stop).is_some_and(|g| g.iter().any(|p| p.0 <= a && b <= p.1)) {
            self.leave_snippet();
            return false;
        }
        let filled = |i: &usize| !self.stops[*i].is_empty();
        let to = if back { (0..self.stop).rev().find(filled) } else { (self.stop + 1..self.stops.len()).find(filled) };
        match to {
            Some(i) => self.enter(i),
            None if back => {}
            None => self.leave_snippet(),
        }
        true
    }
    pub fn navigate(&mut self, how: &str, shift: bool) {
        let (row, col) = self.pos(self.cursor);
        let (a, b) = self.selection();
        let next = match how {
            "left" if !shift && a != b => a,
            "right" if !shift && a != b => b,
            "left" => self.prev(self.cursor),
            "right" => self.next(self.cursor),
            "up" => self.at(row.saturating_sub(1), col),
            "down" => self.at(row + 1, col),
            "home" => self.start(row),
            "end" => self.end(row),
            "first" => 0,
            "last" => self.text.len(),
            "pgup" => self.at(row.saturating_sub(18), col),
            "pgdn" => self.at(row + 18, col),
            _ => self.cursor,
        };
        if !self.folds.is_empty() && !self.visible().contains(&self.pos(next).0) {
            self.folds.clear()
        }
        self.go(next, shift)
    }
    pub fn find(&mut self, s: &str) -> bool {
        if s.is_empty() {
            return false;
        }
        let hit = self.text[self.cursor..]
            .find(s)
            .map(|p| p + self.cursor)
            .or_else(|| self.text.find(s));
        if let Some(p) = hit {
            self.go(p, false);
            self.go(p + s.len(), true);
            self.folds.clear();
            true
        } else {
            false
        }
    }
}
impl Doc {
    pub fn replace_all_undo(&mut self, text: String, pos: usize) {
        // Only the part that differs is kept in memory.
        let (a, b) = (self.text.as_bytes(), text.as_bytes());
        let mut head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        while !self.text.is_char_boundary(head) || !text.is_char_boundary(head) {
            head -= 1;
        }
        let mut tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
        while !self.text.is_char_boundary(a.len() - tail) || !text.is_char_boundary(b.len() - tail) {
            tail -= 1;
        }
        let part = Part {
            at: head,
            old: self.text[head..self.text.len() - tail].into(),
            new: text[head..text.len() - tail].into(),
        };
        let before = self.carets();
        self.splice(head, part.old.len(), &part.new);
        self.go(pos, false);
        if part.old != part.new {
            let after = self.carets();
            self.record(Step {
                parts: vec![part],
                before,
                after,
            });
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn check(d: &Doc) {
        let mut rows = vec![0];
        rows.extend(d.text.match_indices('\n').map(|(i, _)| i + 1));
        assert_eq!(d.rows, rows);
    }
    #[test]
    fn composed_characters_move_and_delete_as_one() {
        let parts = ["a\u{306}", "ș", "👩🏽\u{200d}💻", "🇷🇴", "🇲🇩", "❤\u{fe0f}", "\n", "\u{301}x"];
        let d = Doc::from("a".into(), Some(parts.concat()));
        let mut at = 0;
        let mut stops = vec![0];
        while at < d.text.len() {
            let n = d.next(at);
            assert_eq!(d.prev(n), at, "{:?}", &d.text[at..n]);
            at = n;
            stops.push(at);
        }
        // An accent after a line end has nothing to join, so it stands alone.
        assert_eq!(stops.len(), parts.len() + 2);
        assert_eq!((d.next(d.text.len()), d.prev(0)), (d.text.len(), 0));
    }
    #[test]
    fn random_edits_undo_and_redo_exactly() {
        let mut seed = 7u64;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let words = ["a", "ș\n", "\n\n", "", "🦀 b", "fn x() {\n}\n"];
        for _ in 0..60 {
            let mut d = Doc::from("a".into(), Some("unu\ndoi ș\ntrei\n\nunu 🦀 unu\n".into()));
            let mut states = vec![d.text.clone()];
            for _ in 0..40 {
                let old = d.text.clone();
                match next(6) {
                    0 => {
                        d.go(next(d.text.len() + 1), false);
                        d.select_more(false);
                        d.select_more(next(2) == 0);
                        d.edit(words[next(6)], 0);
                    }
                    1 => {
                        let done = d.group_start();
                        d.go(next(d.text.len() + 1), false);
                        d.edit(words[next(6)], 0);
                        d.go(next(d.text.len() + 1), false);
                        d.edit(words[next(6)], -1);
                        done(&mut d);
                    }
                    2 => {
                        let text = d.text.replacen("unu", words[next(6)], 1);
                        d.replace_all_undo(text, 0);
                    }
                    n => {
                        d.go(next(d.text.len() + 1), false);
                        d.go(next(d.text.len() + 1), n == 3);
                        d.edit(words[next(6)], next(3) as i8 - 1);
                    }
                }
                check(&d);
                if d.text != old {
                    states.push(d.text.clone());
                }
            }
            for s in states.iter().rev().skip(1) {
                let now = d.text.clone();
                while &d.text != s || d.text == now {
                    assert!(!d.undo.is_empty());
                    d.undo(false);
                    check(&d);
                }
            }
            while !d.redo.is_empty() {
                d.undo(true);
                check(&d);
            }
            assert_eq!(&d.text, states.last().unwrap());
        }
    }
    #[test]
    fn typing_in_a_large_file_is_fast_and_small() {
        let line = "let valoare = calcul(12, 34); // linie\n";
        let mut d = Doc::from("mare.rs".into(), Some(line.repeat(20_000_000 / line.len())));
        d.go(d.text.len() / 2, false);
        let start = std::time::Instant::now();
        for _ in 0..200 {
            d.edit("x", 0);
        }
        d.edit("\n", 0);
        let spent = start.elapsed();
        assert!(d.history < 100_000 && d.dirty());
        assert!(spent.as_millis() < 201 * 50, "{spent:?}");
        println!("{:?} pe tastă", spent / 201);
        for _ in 0..201 {
            d.undo(false);
        }
        assert!(!d.dirty());
        check(&d);
    }
    #[test]
    fn folding_follows_braces_and_indentation() {
        let d = Doc::from("a.py".into(), Some("def f():\n    a = 1\n\n    return a\nprint(1)\n".into()));
        assert_eq!((d.fold_end(0), d.fold_end(4)), (Some(3), None));
        let d = Doc::from("a.rs".into(), Some("fn f() {\n  let s = \"}{{\"; // }\n  let c = '}';\n}\nfn g<'a>() {}\n".into()));
        assert_eq!((d.fold_end(0), d.fold_end(4)), (Some(3), None));
        assert!(d.foldable(0) && !d.foldable(1) && !d.foldable(4));
    }
    #[test]
    fn folds_behind_an_edit_stay_closed() {
        let mut d = Doc::from("a".into(), Some("a\nfn x() {\n1\n}\nfn y() {\n2\n}\n".into()));
        d.toggle_fold(1);
        d.toggle_fold(4);
        d.go(0, false);
        d.edit("nou\n", 0);
        assert_eq!(d.folds, BTreeSet::from([2, 5]));
        d.go(d.start(2), false);
        d.edit("p", 0);
        assert_eq!(d.folds, BTreeSet::from([5]));
        let mut w = Doc::from("a".into(), Some("a\r\nb\r\n".into()));
        assert!(!w.dirty());
        w.edit("x", 0);
        assert!(w.dirty());
        w.undo(false);
        assert!(!w.dirty());
    }
    #[test]
    fn snippet_places_follow_the_text() {
        let mut d = Doc::from("a.rs".into(), Some("    \n".into()));
        d.go(4, false);
        // for i in 0..n {\n    i;\n    \n}
        d.insert_snippet("for i in 0..n {\n    i;\n    \n}", &[vec![(4, 5), (20, 21)], vec![(12, 13)], vec![(27, 27)]]);
        d.edit("k", 0);
        d.edit("w", 0);
        assert!(d.next_stop(false));
        assert_eq!(d.selected(), "n");
        d.edit("9", 0);
        assert!(d.next_stop(true));
        assert_eq!((d.selected(), d.extra.len()), ("kw", 1));
        d.edit("j", 0);
        assert!(d.next_stop(false) && d.next_stop(false));
        d.edit("x();", 0);
        assert_eq!(d.text, "    for j in 0..9 {\n        j;\n        x();\n    }\n");
        assert!(!d.next_stop(false));
        d.insert_snippet("a b", &[vec![(0, 1)], vec![(2, 3)]]);
        d.go(0, false);
        assert!(!d.next_stop(false));
    }
}
