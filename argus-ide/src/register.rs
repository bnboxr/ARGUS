//! Single source for the palette and the user-facing export. All records use quoted CSV, one per line.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::OnceLock;
const STATUS: &str = include_str!("../docs/ARGUS_Stadiu.csv");
const RECORDS: &str = include_str!("../docs/PROBE_SI_ISTORIC.csv");
pub struct Item {
    pub category: &'static str,
    pub group: String,
    pub id: String,
    pub title: String,
    pub info: String,
}
fn decode(line: &str) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut iter = line.chars().peekable();
    while iter.next() == Some('"') {
        let mut cell = String::new();
        loop {
            match iter.next().context("Rând CSV trunchiat")? {
                '"' if iter.peek() == Some(&'"') => {
                    iter.next();
                    cell.push('"');
                }
                '"' => break,
                ch => cell.push(ch),
            }
        }
        out.push(cell);
        match iter.next() {
            None => return Ok(out),
            Some(';') => {}
            _ => bail!("Separator CSV invalid"),
        }
    }
    bail!("Câmp CSV invalid")
}
fn records() -> Result<Vec<Item>> {
    let mut out = Vec::new();
    let mut ids = BTreeSet::new();
    for line in STATUS.lines().skip(1) {
        let f = decode(line)?;
        ensure!(
            f.len() >= 9 && ids.insert(f[1].clone()),
            "Înregistrare duplicată sau incompletă"
        );
        let category = match f[0].as_str() {
            "Finalizat" => "Finalizat",
            "Parțial" => "Parțial",
            "Nefăcut" => "Nefăcut",
            _ => bail!("Stare invalidă"),
        };
        let mut info = vec![f[6].clone()];
        for (k, i) in [
            ("Disponibil", 3),
            ("De implementat", 4),
            ("Surse", 5),
            ("Acceptare inițială", 8),
        ] {
            if !f[i].is_empty() {
                info.push(format!("{k} · {}", f[i]));
            }
        }
        out.push(Item {
            category,
            group: f[7].clone(),
            id: f[1].clone(),
            title: f[2].clone(),
            info: info.join("\n"),
        });
    }
    for line in RECORDS.lines().skip(1) {
        let f = decode(line)?;
        ensure!(
            f.len() >= 6 && ids.insert(f[0].clone()),
            "Înregistrare duplicată sau incompletă"
        );
        let (category, group) = match f[1].as_str() {
            "Probe și rulare" => ("Probă", "541"),
            "Istoric și decizii" => ("Istoric", "263"),
            _ => bail!("Categorie necunoscută"),
        };
        out.push(Item {
            category,
            group: group.into(),
            id: f[0].clone(),
            title: f[2].clone(),
            info: format!("Context de origine · {}\n{}\n{}", f[3], f[4], f[5]),
        });
    }
    Ok(out)
}
pub fn all() -> &'static [Item] {
    static DATA: OnceLock<Vec<Item>> = OnceLock::new();
    DATA.get_or_init(|| records().expect("Invalid built-in ARGUS register"))
}
impl Item {
    pub fn in_group(&self, which: &str) -> bool {
        match which {
            "361" => matches!(self.group.as_str(), "118" | "243"),
            _ => self.group == which,
        }
    }
}
pub fn export(group: &str) -> Result<()> {
    use std::io::Write;
    ensure!(
        matches!(group, "361" | "243" | "118" | "541" | "263"),
        "Alege 361, 243, 118, 541 sau 263"
    );
    let code = !matches!(group, "541" | "263");
    let source = if code { STATUS } else { RECORDS };
    let mut stream = std::io::stdout().lock();
    writeln!(stream, "{}", source.lines().next().unwrap())?;
    for (row, line) in all()
        .iter()
        .filter(|v| v.in_group("361") == code)
        .zip(source.lines().skip(1))
    {
        if row.in_group(group) {
            writeln!(stream, "{line}")?;
        }
    }
    Ok(())
}
pub fn check(base: &Path) -> Result<()> {
    let text = read(&safe(base, "SHA256SUMS")?)?;
    let mut checked = BTreeSet::new();
    let mut buf = vec![0u8; 65536];
    let mut errors = 0;
    for line in text.lines() {
        let (expected, rel) = line.split_once("  ").context("Format SHA256SUMS invalid")?;
        ensure!(
            expected.len() == 64
                && expected.bytes().all(|c| c.is_ascii_hexdigit())
                && checked.insert(rel),
            "Intrare de manifest invalidă sau duplicată"
        );
        let verify = (|| -> Result<()> {
            let mut f = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(safe(base, rel)?)?;
            ensure!(f.metadata()?.is_file(), "Tip de fișier invalid");
            let mut hash = Sha256::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hash.update(&buf[..n]);
            }
            ensure!(
                format!("{:x}", hash.finalize()) == expected,
                "Amprentă diferită"
            );
            Ok(())
        })();
        if let Err(e) = verify {
            eprintln!("{rel} · {e}");
            errors += 1;
        }
    }
    for p in [
        "ARGUS",
        "HANDOFF.md",
        "prompts/ARGUS_MASTER_SYSTEM.md",
        "docs/ARGUS_Stadiu.csv",
        "docs/PROBE_SI_ISTORIC.csv",
        "src/main.rs",
        "Cargo.lock",
    ] {
        ensure!(checked.contains(p), "Lipsește din manifest · {p}");
    }
    ensure!(errors == 0, "{errors} fișiere absente sau modificate");
    let registry = records()?;
    for (group, count) in [
        ("361", 361),
        ("243", 243),
        ("118", 118),
        ("541", 541),
        ("263", 263),
    ] {
        ensure!(
            registry.iter().filter(|r| r.in_group(group)).count() == count,
            "Grup incomplet · {group}"
        );
    }
    println!("{} fișiere verificate prin SHA-256 · {} ID-uri distincte · 361 cerințe, 541 probe, 263 repere",checked.len(),registry.len());
    Ok(())
}
#[cfg(test)]
mod tests {
    #[test]
    fn ids_and_groups() {
        let rows = super::records().unwrap();
        assert_eq!(rows.len(), 1165);
        assert_eq!(rows.iter().filter(|r| r.in_group("243")).count(), 243);
    }
}
