//! Declarative, per-workspace snippet import. No path in the archive is extracted or run.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, io::Read, os::unix::fs::OpenOptionsExt};
const MAX_INPUT: usize = 16 << 20;
const MAX_STORE: usize = 4 << 20;
const MAX_JSON: usize = 1 << 20;
/// The JSON files of the archive. Everything else is skipped, nothing is written.
struct Archive(BTreeMap<String, Vec<u8>>);
impl Archive {
    fn load(bytes: &[u8]) -> Result<Self> {
        let mut out = BTreeMap::new();
        let mut total = 0;
        security::unzip(&mut std::io::Cursor::new(bytes), |name, data| {
            total += data.len();
            ensure!(total <= 4 * MAX_INPUT, "Conținut VSIX prea mare");
            if name.ends_with(".json") || name.ends_with(".code-snippets") {
                ensure!(out.insert(name.to_owned(), data.to_vec()).is_none(), "Nume repetat în VSIX");
            }
            ensure!(out.len() <= 4096, "Prea multe intrări");
            Ok(())
        })
        .context("Structură VSIX invalidă")?;
        ensure!(!out.is_empty(), "VSIX fără descriere");
        Ok(Self(out))
    }
    fn json(&self, path: &str, budget: &mut usize) -> Result<Value> {
        let bytes = self.0.get(path).context("Lipsește o resursă declarată în VSIX")?;
        ensure!(bytes.len() <= MAX_JSON.min(*budget), "Resursă VSIX prea mare");
        *budget -= bytes.len();
        parse_jsonc(std::str::from_utf8(bytes)?.trim_start_matches('\u{feff}'))
    }
}
#[derive(Serialize, Deserialize)]
pub struct Package {
    id: String,
    version: String,
    enabled: bool,
    entries: Vec<(String, String, String)>,
}
type Store = BTreeMap<String, Package>;
fn label(s: &str) -> bool {
    !s.is_empty() && s.len() <= 96 && !s.chars().any(|c| c.is_control())
}
fn checked(root: &Path, rel: &str, limit: usize) -> Result<Vec<u8>> {
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(safe(root, rel)?)?;
    let m = f.metadata()?;
    ensure!(
        m.is_file() && m.len() <= limit as u64,
        "Tip sau mărime neacceptată"
    );
    let mut b = Vec::new();
    f.take(limit as u64 + 1).read_to_end(&mut b)?;
    ensure!(b.len() <= limit, "Fișier prea mare");
    Ok(b)
}
/// The text of a snippet with its default values, and the places to fill in order.
pub(crate) fn expand(text: &str) -> (String, Vec<Vec<(usize, usize)>>) {
    fn part(s: &str, out: &mut String, places: &mut BTreeMap<usize, Vec<(usize, usize)>>, depth: usize) {
        let mut rest = s;
        while let Some(i) = rest.find(['$', '\\']) {
            out.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            if rest[i..].starts_with('\\') {
                // Only these three are escaped. Other backslashes are text.
                let escaped = after.starts_with(['$', '}', '\\']);
                out.push_str(if escaped { &after[..1] } else { "\\" });
                rest = &after[usize::from(escaped)..];
                continue;
            }
            let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if digits > 0 {
                let n = after[..digits].parse().unwrap_or(0);
                places.entry(n).or_default().push((out.len(), out.len()));
                rest = &after[digits..];
                continue;
            }
            let (mut level, mut skip) = (0, false);
            let end = after.char_indices().take_while(|_| after.starts_with('{')).find(|&(_, c)| {
                let was = skip;
                skip = c == '\\' && !was;
                level += i32::from(c == '{' && !was) - i32::from(c == '}' && !was);
                level == 0
            });
            let Some((end, _)) = end else {
                out.push('$');
                rest = after;
                continue;
            };
            let inner = &after[1..end];
            rest = &after[end + 1..];
            let cut = inner.find([':', '|']).unwrap_or(inner.len());
            let (name, value) = (&inner[..cut], inner.get(cut + 1..).unwrap_or(""));
            let from = out.len();
            if inner[cut..].starts_with('|') {
                out.push_str(value.trim_end_matches('|').split(',').next().unwrap_or(""));
            } else if depth < 8 {
                part(value, out, places, depth + 1);
            }
            if let Ok(n) = name.parse::<usize>() {
                places.entry(n).or_default().push((from, out.len()));
            }
        }
        out.push_str(rest);
    }
    let (mut out, mut places) = (String::new(), BTreeMap::new());
    part(text, &mut out, &mut places, 0);
    if places.is_empty() {
        return (out, vec![]);
    }
    let last = places.remove(&0).unwrap_or_else(|| vec![(out.len(), out.len())]);
    // A bare repetition shows the default value of its number.
    let mut order = places.into_values().collect::<Vec<_>>();
    order.push(last);
    let mut empty = vec![];
    for (g, group) in order.iter().enumerate() {
        if let Some(&(a, b)) = group.iter().find(|p| p.0 < p.1) {
            let value = out[a..b].to_owned();
            empty.extend(group.iter().enumerate().filter(|(_, p)| p.0 == p.1).map(|(i, p)| (p.0, g, i, value.clone())));
        }
    }
    empty.sort_by(|a, b| b.0.cmp(&a.0));
    for (at, g, i, value) in empty {
        out.insert_str(at, &value);
        for (h, group) in order.iter_mut().enumerate() {
            for (j, p) in group.iter_mut().enumerate() {
                if (h, j) == (g, i) {
                    p.1 += value.len();
                } else {
                    // Zero-width neighbours at the same place stay in front.
                    p.0 += if p.0 > at || (p.0 == at && p.1 > at) { value.len() } else { 0 };
                    p.1 += if p.1 > at { value.len() } else { 0 };
                }
            }
        }
    }
    (out, order)
}
fn import(bytes: &[u8]) -> Result<Package> {
    let zip = Archive::load(bytes)?;
    let mut budget = MAX_STORE;
    let manifest = zip.json("extension/package.json", &mut budget)?;
    ensure!(
        manifest["main"].is_null() && manifest["browser"].is_null(),
        "Extensia cere un host executabil. Sunt acceptate numai fragmente declarative."
    );
    let publisher = manifest["publisher"].as_str().unwrap_or("local");
    let name = manifest["name"]
        .as_str()
        .context("Numele extensiei lipsește")?;
    let version = manifest["version"].as_str().unwrap_or("0");
    let id = format!("{publisher}.{name}");
    ensure!(
        label(&id)
            && label(version)
            && !name.is_empty()
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')),
        "Identitate de extensie invalidă"
    );
    let lists = manifest["contributes"]["snippets"]
        .as_array()
        .context("VSIX fără fragmente de cod declarative")?;
    ensure!(lists.len() <= 64, "Prea multe liste de fragmente");
    let mut entries = vec![];
    let mut total = 0usize;
    for list in lists {
        let path = list["path"].as_str().context("Lipsește calea JSON")?;
        let rel = path.strip_prefix("./").unwrap_or(path);
        ensure!(
            rel.len() < 512
                && !rel.contains('\\')
                && rel.split('/').all(|c| !matches!(c, "" | "." | "..")),
            "Cale VSIX invalidă"
        );
        let lang = list["language"]
            .as_str()
            .filter(|s| label(s))
            .unwrap_or("*");
        let data = zip.json(&format!("extension/{rel}"), &mut budget)?;
        for v in data
            .as_object()
            .context("Format fragmente invalid")?
            .values()
        {
            let prefixes: Vec<_> = if let Some(s) = v["prefix"].as_str() {
                vec![s]
            } else {
                v["prefix"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|s| s.as_str())
                    .take(32)
                    .collect()
            };
            let body = if let Some(s) = v["body"].as_str() {
                s.to_owned()
            } else {
                v["body"]
                    .as_array()
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            ensure!(
                body.len() <= 32768
                    && !body
                        .chars()
                        .any(|c| c.is_control() && !matches!(c, '\n' | '\t' | '\r')),
                "Fragment invalid sau lungime peste 32 KiB"
            );
            if body.is_empty() {
                continue;
            }
            for prefix in prefixes.into_iter().filter(|x| label(x)) {
                total += body.len() + prefix.len() + lang.len();
                ensure!(
                    total <= MAX_JSON && entries.len() < 2048,
                    "Prea multe fragmente"
                );
                entries.push((lang.to_owned(), prefix.to_owned(), body.clone()));
            }
        }
    }
    ensure!(!entries.is_empty(), "VSIX fără fragmente compatibile");
    Ok(Package {
        id,
        version: version.into(),
        enabled: true,
        entries,
    })
}
const FILE: &str = "fragmente.json";
fn load(home: &Path) -> Result<Store> {
    if !home.join(FILE).try_exists()? {
        return Ok(Store::new());
    }
    Ok(serde_json::from_slice(&checked(home, FILE, MAX_STORE)?)?)
}
fn save(home: &Path, store: &Store) -> Result<()> {
    let data = serde_json::to_vec(store)?;
    ensure!(
        data.len() <= MAX_STORE && store.len() <= 64,
        "Catalog local peste limită"
    );
    atomic(&home.join(FILE), &data)
}
impl App {
    pub fn extension_preview(&mut self, rel: &str) -> Result<()> {
        ensure!(
            rel.to_ascii_lowercase().ends_with(".vsix"),
            "Alege un VSIX din proiect"
        );
        let p = import(&checked(&self.root, rel, MAX_INPUT)?)?;
        let verb = if load(&self.home)?.contains_key(&p.id) {
            "Înlocuiește"
        } else {
            "Instalează"
        };
        let title = format!("{} · {} · {} fragmente", p.id, p.version, p.entries.len());
        self.vsix = Some(p);
        self.menu(
            &title,
            vec![
                ("Renunță".into(), "dropvsix".into()),
                (
                    format!("{verb} doar fragmentele în proiect"),
                    "installvsix".into(),
                ),
            ],
        );
        Ok(())
    }
    pub fn extensions(&mut self, op: &str, s: &str) -> Result<()> {
        let mut store = load(&self.home)?;
        match op {
            "installvsix" => {
                let p = self.vsix.take().context("Reia previzualizarea")?;
                store.insert(p.id.clone(), p);
                save(&self.home, &store)?;
                self.notice = "Fragmente instalate".into();
            }
            "plugins" => {
                let mut options = vec![];
                for (id, p) in &store {
                    let toggle = if p.enabled {
                        "Dezactivează"
                    } else {
                        "Activează"
                    };
                    options.push((
                        format!("{toggle}   {id}   {}", p.version),
                        format!("togglevsix:{id}"),
                    ));
                    options.push((
                        format!("Elimină   {id}   {}", p.version),
                        format!("delvsix:{id}"),
                    ));
                }
                ensure!(!options.is_empty(), "Importă întâi un VSIX");
                self.menu("Fragmente instalate în acest proiect", options);
            }
            "delvsix" => {
                ensure!(store.contains_key(s), "Extensie absentă");
                self.menu(
                    &format!("Elimini fragmentele {s}?"),
                    vec![
                        ("Renunță".into(), "dismiss".into()),
                        ("Elimină".into(), format!("removevsix:{s}")),
                    ],
                );
            }
            "removevsix" | "togglevsix" => {
                let p = store.get_mut(s).context("Extensie absentă")?;
                if op == "removevsix" {
                    store.remove(s);
                } else {
                    p.enabled = !p.enabled;
                }
                save(&self.home, &store)?;
            }
            "snips" => {
                let mut options = vec![];
                for (id, p) in store.iter().filter(|(_, p)| p.enabled) {
                    for (i, (lang, key, _)) in p.entries.iter().enumerate() {
                        options.push((
                            format!("{key}   ·   {lang}   ·   {id}"),
                            format!("putsnippet:{id}:{i}"),
                        ));
                    }
                }
                ensure!(!options.is_empty(), "Niciun fragment activ");
                self.menu("Inserează în editor", options);
            }
            "putsnippet" => {
                ensure!(self.viewer.is_none(), "Deschide un fișier editabil");
                let (id, n) = s.split_once(':').context("Fragment invalid")?;
                let (_, _, text) = store
                    .get(id)
                    .filter(|p| p.enabled)
                    .and_then(|p| p.entries.get(n.parse::<usize>().ok()?))
                    .context("Fragment absent")?;
                ensure!(
                    text.len().saturating_mul(1 + self.doc().extra.len()) <= MAX_STORE,
                    "Inserare prea mare"
                );
                let (text, places) = expand(&text.replace("\r\n", "\n").replace('\r', ""));
                self.doc_mut().insert_snippet(&text, &places);
                self.focus = "editor".into();
                self.reveal();
                self.dirty();
            }
            _ => bail!("Operație VSIX necunoscută"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn placeholders_become_text_and_a_selection() {
        assert_eq!(expand("for ${1:i} in ${2:0..${3:n}} {\n    $0\n}"), ("for i in 0..n {\n    \n}".into(), vec![vec![(4, 5)], vec![(9, 13)], vec![(12, 13)], vec![(20, 20)]]));
        assert_eq!(expand("a\\$b ${1|da,nu|} $x"), ("a$b da $x".into(), vec![vec![(4, 6)], vec![(9, 9)]]));
        assert_eq!(expand("for (${1:i}=0; $1<9; $1++) $0"), ("for (i=0; i<9; i++) ".into(), vec![vec![(5, 6), (10, 11), (15, 16)], vec![(20, 20)]]));
        assert_eq!(expand("{ ${1:{}} }").0, "{ {} }");
        assert_eq!(expand("cost $"), ("cost $".into(), vec![]));
    }
    #[test]
    fn an_archive_is_read_without_other_programs() -> Result<()> {
        let info = r#"{"name":"x","publisher":"p","version":"1.0","contributes":{"snippets":[{"language":"rust","path":"./s.json"}]}}"#;
        let text = r#"{"f":{"prefix":"fnn","body":["fn ${1:nume}() {","}"]}}"#;
        let mut raw = security::tests::archive(&[("extension/package.json", info), ("extension/s.json", text)]);
        let p = import(&raw)?;
        assert_eq!((p.id.as_str(), p.entries[0].1.as_str()), ("p.x", "fnn"));
        raw[60] ^= 0xff;
        assert!(import(&raw).is_err());
        assert!(import(b"PK").is_err());
        Ok(())
    }
    #[test]
    fn jsonc_urls_and_trailing_commas() {
        let value =
            super::parse_jsonc("{/* text */\"a\": [\"https://example.invalid//a\",],}").unwrap();
        assert_eq!(value["a"][0], "https://example.invalid//a");
    }
}

pub fn parse_jsonc(text: &str) -> Result<Value> {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut string = false;
    let mut escape = false;
    while let Some(c) = chars.next() {
        if string {
            out.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                string = false;
            }
            continue;
        }
        if c == '"' {
            string = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            chars.next();
            for x in chars.by_ref() {
                if x == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut prev = ' ';
            for x in chars.by_ref() {
                if prev == '*' && x == '/' {
                    break;
                }
                if x == '\n' {
                    out.push('\n');
                }
                prev = x;
            }
        } else {
            out.push(c);
        }
    }
    // Remove trailing commas outside strings, retaining literal URLs and comma characters inside snippets.
    let mut clean = String::new();
    let chars: Vec<char> = out.chars().collect();
    let mut string = false;
    let mut escape = false;
    for (i, c) in chars.iter().copied().enumerate() {
        if string {
            clean.push(c);
            if escape {
                escape = false;
            } else if c == '\\' {
                escape = true;
            } else if c == '"' {
                string = false;
            }
            continue;
        }
        if c == '"' {
            string = true;
        }
        if c == ','
            && chars[i + 1..]
                .iter()
                .copied()
                .find(|c| !c.is_whitespace())
                .map(|c| c == ']' || c == '}')
                .unwrap_or(false)
        {
            continue;
        }
        clean.push(c);
    }
    Ok(serde_json::from_str(&clean)?)
}
