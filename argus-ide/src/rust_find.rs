//! Structural identifier search in the active Rust file. This is intentionally
//! syntactic: macro token streams are opaque, and names are not resolved.
use crate::document_find::{Action, ResultView};
use anyhow::{ensure, Context, Result};
use std::ops::Range;
use syn::visit::Visit;

struct Names<'a> {
    name: &'a str,
    hits: Vec<Range<usize>>,
    offset: usize,
}

impl<'ast> Visit<'ast> for Names<'_> {
    fn visit_ident(&mut self, ident: &'ast syn::Ident) {
        if ident == self.name {
            let r = ident.span().byte_range();
            self.hits.push(self.offset + r.start..self.offset + r.end);
        }
    }
    fn visit_lifetime(&mut self, _: &'ast syn::Lifetime) {}
    fn visit_attribute(&mut self, _: &'ast syn::Attribute) {}
}

fn check_name(s: &str) -> Result<()> {
    ensure!(
        s.len() <= 1024 && syn::parse_str::<syn::Ident>(s).is_ok_and(|id| id == s),
        "Use one valid Rust identifier, including r# for a raw name."
    );
    Ok(())
}

fn inspect(text: &str, name: &str) -> Result<Vec<Range<usize>>> {
    let file = syn::parse_file(text).context("Fix Rust syntax before structural replacement")?;
    let bom = usize::from(text.starts_with('\u{feff}')) * 3;
    let mut names = Names {
        name,
        hits: Vec::new(),
        offset: bom + file.shebang.as_deref().map_or(0, str::len),
    };
    names.visit_file(&file);
    let mut hits = names.hits;
    hits.sort_unstable_by_key(|r| r.start);
    hits.dedup();
    ensure!(
        hits.iter().all(|r| text.get(r.clone()) == Some(name))
            && hits.windows(2).all(|p| p[0].end <= p[1].start),
        "Unstable Rust source mapping"
    );
    Ok(hits)
}

pub fn run(
    text: &str,
    name: &str,
    replacement: &str,
    anchor: usize,
    selected: bool,
    action: Action,
) -> Result<ResultView> {
    check_name(name)?;
    ensure!(
        text.len() <= 2 * 1024 * 1024,
        "Structural search limit is 2 MiB"
    );
    let hits = inspect(text, name)?;
    let mut view = ResultView {
        count: hits.len(),
        index: None,
        selection: None,
        text: None,
        replaced: 0,
    };
    if hits.is_empty() {
        return Ok(view);
    }
    let i = match action {
        Action::Previous => hits
            .iter()
            .rposition(|r| r.start < anchor)
            .unwrap_or(hits.len() - 1),
        Action::Next if selected => hits.iter().position(|r| r.start > anchor).unwrap_or(0),
        _ => hits.iter().position(|r| r.start >= anchor).unwrap_or(0),
    };
    view.index = Some(i);
    view.selection = Some(hits[i].clone());
    if !matches!(action, Action::Replace | Action::ReplaceAll) {
        return Ok(view);
    }
    check_name(replacement)?;
    let ranges = if action == Action::ReplaceAll {
        &hits[..]
    } else {
        &hits[i..=i]
    };
    let bytes = text.len() - name.len() * ranges.len() + replacement.len() * ranges.len();
    ensure!(bytes <= 2 * 1024 * 1024, "Replacement exceeds 2 MiB");
    let mut out = String::with_capacity(bytes);
    let mut start = 0;
    for r in ranges {
        out.push_str(&text[start..r.start]);
        out.push_str(replacement);
        start = r.end;
    }
    out.push_str(&text[start..]);
    let rest = inspect(&out, name)?;
    view.count = rest.len();
    view.replaced = ranges.len();
    view.index = rest
        .iter()
        .position(|r| r.start > hits[i].start)
        .or((!rest.is_empty()).then_some(0));
    let end = ranges[0].start + replacement.len();
    view.selection = Some(view.index.map_or(end..end, |j| rest[j].clone()));
    if out != text {
        view.text = Some(out);
    }
    Ok(view)
}

/// Discover Rust tests from syntax, including qualified attributes such as
/// tokio::test. Macro-generated items are left to Cargo's own test listing.
pub fn tests_in_file(text: &str) -> Result<Vec<(String, usize)>> {
    ensure!(
        text.len() <= 2 * 1024 * 1024,
        "Test explorer limit is 2 MiB"
    );
    let file = syn::parse_file(text).context("Fix Rust syntax before listing tests")?;
    struct Tests(Vec<(String, usize)>);
    impl<'ast> Visit<'ast> for Tests {
        fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
            if node
                .attrs
                .iter()
                .any(|a| a.path().segments.last().is_some_and(|s| s.ident == "test"))
            {
                self.0.push((
                    node.sig.ident.to_string(),
                    node.sig.ident.span().start().line,
                ));
            }
            syn::visit::visit_item_fn(self, node);
        }
    }
    let mut list = Tests(Vec::new());
    list.visit_file(&file);
    Ok(list.0)
}
