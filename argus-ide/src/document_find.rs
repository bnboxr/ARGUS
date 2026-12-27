//! Find and replace in one UTF-8 editor buffer. All ranges are byte offsets.
//! Scanning keeps a constant number of matches, even for a zero-width pattern.
use anyhow::{bail, ensure, Result};
use regex::{Captures, Regex, RegexBuilder};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    #[cfg(test)]
    Inspect,
    Next,
    Previous,
    Replace,
    ReplaceAll,
}

#[derive(Debug, PartialEq, Eq)]
pub struct ResultView {
    pub count: usize,
    pub index: Option<usize>,
    pub selection: Option<Range<usize>>,
    pub text: Option<String>,
    pub replaced: usize,
}

struct Hits {
    total: usize,
    selected: Option<(usize, Range<usize>)>,
}

fn locate(
    re: &Regex,
    text: &str,
    anchor: usize,
    previous: bool,
    skip_equal: bool,
    cancelled: &impl Fn() -> bool,
) -> Result<Hits> {
    let mut total = 0;
    let mut wrap = None;
    let mut best = None;
    for (index, hit) in re.find_iter(text).enumerate() {
        if index % 256 == 0 && cancelled() {
            bail!("Search superseded");
        }
        let range = hit.range();
        if previous || wrap.is_none() {
            wrap = Some((index, range.clone()));
        }
        if previous {
            if range.start < anchor || (!skip_equal && range.start == anchor) {
                best = Some((index, range));
            }
        } else if best.is_none() && (range.start > anchor || (!skip_equal && range.start == anchor))
        {
            best = Some((index, range));
        }
        total = index + 1;
    }
    Ok(Hits {
        total,
        selected: best.or(wrap),
    })
}

enum Part<'a> {
    Text(&'a str),
    Capture(&'a str),
}

/// A replacement is literal in text mode. Regex mode supports $1, ${name},
/// $$ and the common newline/tab/backslash escapes used in a single-line field.
fn template(value: &str, regex_mode: bool) -> Vec<Part<'_>> {
    if !regex_mode {
        return vec![Part::Text(value)];
    }
    let bytes = value.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let (part, end) = match (bytes[i], bytes.get(i + 1)) {
            (b'\\', Some(c)) => match c {
                b'n' => (Part::Text("\n"), i + 2),
                b'r' => (Part::Text("\r"), i + 2),
                b't' => (Part::Text("\t"), i + 2),
                b'\\' => (Part::Text("\\"), i + 2),
                _ => {
                    i += 1;
                    continue;
                }
            },
            (b'$', Some(b'$')) => (Part::Text("$"), i + 2),
            (b'$', Some(b'{')) => {
                let Some(len) = value[i + 2..].find('}') else {
                    i += 1;
                    continue;
                };
                let end = i + 2 + len;
                (Part::Capture(&value[i + 2..end]), end + 1)
            }
            (b'$', Some(c)) if c.is_ascii_alphanumeric() || *c == b'_' => {
                let mut end = i + 2;
                while bytes
                    .get(end)
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
                {
                    end += 1;
                }
                (Part::Capture(&value[i + 1..end]), end)
            }
            _ => {
                i += 1;
                continue;
            }
        };
        if start < i {
            parts.push(Part::Text(&value[start..i]));
        }
        parts.push(part);
        i = end;
        start = end;
    }
    if start < value.len() {
        parts.push(Part::Text(&value[start..]));
    }
    parts
}

fn append(output: &mut String, text: &str, limit: usize) -> Result<()> {
    ensure!(
        text.len() <= limit.saturating_sub(output.len()),
        "Replacement exceeds the editor buffer limit"
    );
    output.push_str(text);
    Ok(())
}

fn expand(
    output: &mut String,
    parts: &[Part],
    captures: &Captures<'_>,
    limit: usize,
) -> Result<()> {
    for part in parts {
        let text = match part {
            Part::Text(literal) => literal,
            Part::Capture(name) => {
                let hit = match name.parse::<usize>() {
                    Ok(index) => captures.get(index),
                    Err(_) => captures.name(name),
                };
                hit.map(|m| m.as_str()).unwrap_or("")
            }
        };
        append(output, text, limit)?;
    }
    Ok(())
}

pub struct Query<'a> {
    pub pattern: &'a str,
    pub replacement: &'a str,
    pub regular: bool,
    pub case_sensitive: bool,
}

impl Query<'_> {
    pub fn run(
        &self,
        text: &str,
        anchor: usize,
        selected_match: bool,
        action: Action,
        cancelled: impl Fn() -> bool,
    ) -> Result<ResultView> {
        self.run_bounded(text, anchor, selected_match, action, cancelled, 5_000_000)
    }

    fn run_bounded(
        &self,
        text: &str,
        anchor: usize,
        selected_match: bool,
        action: Action,
        cancelled: impl Fn() -> bool,
        limit: usize,
    ) -> Result<ResultView> {
        ensure!(!self.pattern.is_empty(), "Enter text to find");
        ensure!(
            self.pattern.len() <= 4096,
            "Search pattern exceeds 4096 bytes"
        );
        ensure!(
            self.replacement.len() <= limit && text.len() <= limit,
            "Text exceeds the editor buffer limit"
        );
        ensure!(!cancelled(), "Search superseded");
        let pattern = if self.regular {
            self.pattern.into()
        } else {
            regex::escape(self.pattern)
        };
        let re = RegexBuilder::new(&pattern)
            .multi_line(true)
            .crlf(true)
            .case_insensitive(!self.case_sensitive)
            .size_limit(2 * 1024 * 1024)
            .build()?;
        let anchor = anchor.min(text.len());
        let mut result = ResultView {
            count: 0,
            index: None,
            selection: None,
            text: None,
            replaced: 0,
        };
        if action == Action::ReplaceAll {
            let parts = template(self.replacement, self.regular);
            let mut output = String::new();
            let mut previous_end = 0;
            for (index, captures) in re.captures_iter(text).enumerate() {
                if index % 256 == 0 && cancelled() {
                    bail!("Search superseded");
                }
                let hit = captures.get(0).unwrap();
                append(&mut output, &text[previous_end..hit.start()], limit)?;
                expand(&mut output, &parts, &captures, limit)?;
                if result.selection.is_none() {
                    result.selection = Some(output.len()..output.len());
                }
                result.replaced = index + 1;
                previous_end = hit.end();
            }
            if result.replaced > 0 {
                append(&mut output, &text[previous_end..], limit)?;
                if output != text {
                    result.text = Some(output);
                }
            }
            return Ok(result);
        }
        let skip = matches!(action, Action::Next | Action::Previous) && selected_match;
        let hits = locate(
            &re,
            text,
            anchor,
            action == Action::Previous,
            skip,
            &cancelled,
        )?;
        result.count = hits.total;
        let Some((index, found)) = hits.selected else {
            return Ok(result);
        };
        if action != Action::Replace {
            result.index = Some(index);
            result.selection = Some(found);
            return Ok(result);
        }
        let captures = re
            .captures_at(text, found.start)
            .filter(|c| c.get(0).is_some_and(|m| m.range() == found))
            .ok_or_else(|| anyhow::anyhow!("Match changed before replacement"))?;
        let mut output = String::new();
        append(&mut output, &text[..found.start], limit)?;
        expand(
            &mut output,
            &template(self.replacement, self.regular),
            &captures,
            limit,
        )?;
        let end = output.len();
        append(&mut output, &text[found.end..], limit)?;
        // A zero-width match can move to the end of the inserted text (e.g. $).
        // Skip that boundary once so repeated Replace advances through the document.
        let hits = locate(&re, &output, end, false, found.is_empty(), &cancelled)?;
        result.count = hits.total;
        result.index = hits.selected.as_ref().map(|(i, _)| *i);
        result.selection = hits.selected.map(|(_, range)| range).or(Some(end..end));
        result.replaced = 1;
        if output != text {
            result.text = Some(output);
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn q<'a>(pattern: &'a str, replacement: &'a str, regular: bool) -> Query<'a> {
        Query {
            pattern,
            replacement,
            regular,
            case_sensitive: false,
        }
    }

    #[test]
    fn unicode_literal_search_returns_byte_ranges_and_wraps_both_ways() {
        let query = q("ș", "", false);
        let text = "😀Ș/ș";
        let first = query
            .run(text, 0, false, Action::Inspect, || false)
            .unwrap();
        assert_eq!(
            (first.count, first.index, first.selection),
            (2, Some(0), Some(4..6))
        );
        assert_eq!(
            query
                .run(text, 4, true, Action::Next, || false)
                .unwrap()
                .selection,
            Some(7..9)
        );
        assert_eq!(
            query
                .run(text, 7, true, Action::Next, || false)
                .unwrap()
                .selection,
            Some(4..6)
        );
        assert_eq!(
            query
                .run(text, 4, true, Action::Previous, || false)
                .unwrap()
                .selection,
            Some(7..9)
        );
        assert_eq!(
            Query {
                case_sensitive: true,
                ..query
            }
            .run(text, 0, false, Action::Inspect, || false)
            .unwrap()
            .count,
            1
        );
    }
    #[test]
    fn replace_all_uses_original_offsets_and_respects_literal_dollars() {
        let r = q(".", "$1.", false)
            .run("a.b.c", 0, false, Action::ReplaceAll, || false)
            .unwrap();
        assert_eq!(r.text.as_deref(), Some("a$1.b$1.c"));
        assert_eq!(r.replaced, 2);
        assert_eq!(r.selection, Some(4..4));
    }
    #[test]
    fn captures_newlines_and_crlf_anchors_work_against_full_document() {
        let query = q(r"^(?<letter>\p{L}+):(\d+)$", r"${letter}\t$2\n$$", true);
        let r = query
            .run("Ș:21\r\nB:3", 0, false, Action::ReplaceAll, || false)
            .unwrap();
        assert_eq!(r.text.as_deref(), Some("Ș\t21\n$\r\nB\t3\n$"));
        assert_eq!(
            q(r"A\r?\nB", "X", true)
                .run("A\r\nB", 0, false, Action::ReplaceAll, || false)
                .unwrap()
                .text
                .as_deref(),
            Some("X")
        );
    }
    #[test]
    fn empty_match_navigates_even_at_eof_and_never_splits_a_codepoint() {
        let query = q(r"(?m)$", "!", true);
        let r = query
            .run("é\nB", 0, false, Action::Replace, || false)
            .unwrap();
        assert_eq!(r.text.as_deref(), Some("é!\nB"));
        assert_eq!(r.selection, Some(5..5));
        assert_eq!(
            query
                .run("é!\nB", 5, true, Action::Next, || false)
                .unwrap()
                .selection,
            Some(3..3)
        );
        let r = q(r"(?:)", "·", true)
            .run("😀", 0, false, Action::ReplaceAll, || false)
            .unwrap();
        assert_eq!(r.text.as_deref(), Some("·😀·"));
    }
    #[test]
    fn replacements_are_single_edits_even_when_empty_and_no_op_preserves_history() {
        let r = q("x", "", false)
            .run("xx", 0, false, Action::ReplaceAll, || false)
            .unwrap();
        assert_eq!(r.text.as_deref(), Some(""));
        let r = q("x", "x", false)
            .run("xx", 0, false, Action::Replace, || false)
            .unwrap();
        assert_eq!(r.text, None);
        assert_eq!(r.selection, Some(1..2));
        let r = q("?", "!", false)
            .run("xx", 0, false, Action::ReplaceAll, || false)
            .unwrap();
        assert_eq!(r.replaced, 0);
        assert_eq!(r.text, None);
    }
    #[test]
    fn invalid_pattern_cancellation_and_growth_limit_cannot_return_partial_edits() {
        assert!(q("(", "", true)
            .run("a", 0, false, Action::Inspect, || false)
            .is_err());
        assert!(q("a", "b", false)
            .run("aa", 0, false, Action::ReplaceAll, || true)
            .is_err());
        assert!(q("a+", "$0$0$0", true)
            .run_bounded("aaaa", 0, false, Action::ReplaceAll, || false, 9)
            .is_err());
    }
}
