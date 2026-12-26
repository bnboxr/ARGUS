//! UTF-8 editor with transactions, independent buffers and disk preconditions.
use anyhow::{bail, ensure, Context, Result};
pub use argus_core::sha;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn unique() -> String {
    format!(
        "{:x}-{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    )
}
pub fn atomic(p: &Path, b: &[u8]) -> Result<()> {
    let parent = p.parent().context("Cale fără director")?;
    let tmp = parent.join(format!(".argus-{}", unique()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&tmp)?;
    let result = (|| -> Result<()> {
        f.write_all(b)?;
        if p.try_exists()? {
            let m = p.symlink_metadata()?;
            ensure!(
                m.is_file() && m.nlink() == 1,
                "Țintă cu legături sau tip neacceptat"
            );
            f.set_permissions(m.permissions())?;
        }
        f.sync_all()?;
        fs::rename(&tmp, p)?;
        fs::File::open(parent)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn safe(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    ensure!(
        !rel.is_empty()
            && !rel.chars().any(|c| c.is_control())
            && p.components()
                .all(|v| matches!(v,Component::Normal(s) if s!=".git" && s!=".ssh" && s!=".gnupg")),
        "Cale invalidă"
    );
    let mut result = root.to_owned();
    for c in p.components() {
        result.push(c);
        match result.symlink_metadata() {
            Ok(m) => ensure!(!m.is_symlink(), "Legătură simbolică refuzată"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    // A new file may bring its own directories, created only when it is written.
    let near = result.ancestors().skip(1).find(|p| p.exists());
    ensure!(near.is_some_and(|d| d.is_dir() && d.starts_with(root)), "Calea trece printr-un fișier");
    Ok(result)
}
/// Project sweeps and requests to the model skip very large files.
pub fn read(p: &Path) -> Result<String> {
    bounded(p, 5_000_000)
}
fn bounded(p: &Path, limit: usize) -> Result<String> {
    let m = p.metadata()?;
    ensure!(
        m.is_file() && m.len() <= limit as u64,
        "Fișier peste {} MB sau format nesuportat",
        limit / 1_000_000
    );
    let s = fs::read_to_string(p)?;
    ensure!(!s.contains('\0'), "Fișier binar");
    Ok(s)
}
pub fn disk(p: &Path) -> Result<Option<String>> {
    if p.try_exists()? {
        Ok(Some(bounded(p, LARGEST)?))
    } else {
        Ok(None)
    }
}
pub const FILES: usize = 200_000;
pub fn list(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, result: &mut Vec<String>, depth: u8) {
        if depth > 16 || result.len() >= FILES {
            return;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            if result.len() >= FILES {
                break;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.')
                || matches!(
                    &*name,
                    "target"
                        | "node_modules"
                        | "build"
                        | "dist"
                        | "__pycache__"
                        | "venv"
                        | "vendor"
                )
            {
                continue;
            }
            let Ok(t) = e.file_type() else { continue };
            let path = e.path();
            if t.is_dir() {
                walk(base, &path, result, depth + 1)
            } else if t.is_file() {
                if let Ok(r) = path.strip_prefix(base) {
                    if let Some(s) = r.to_str() {
                        result.push(s.into())
                    }
                }
            }
        }
    }
    let mut out = vec![];
    walk(root, root, &mut out, 0);
    out.sort_unstable_by(|a, b| {
        let group = |s: &str| (s.starts_with("engine/"), !s.starts_with("src/"));
        group(a).cmp(&group(b)).then_with(|| a.cmp(b))
    });
    out
}

pub use argus_core::document::{Change, Doc, LARGEST};
pub fn open_document(root: &Path, name: &str) -> Result<Doc> {
    Ok(Doc::from(name.into(), Some(bounded(&safe(root, name)?, LARGEST)?)))
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Batch {
    pub id: String,
    pub when: u64,
    pub reason: String,
    pub status: String,
    pub files: Vec<Change>,
}
fn install(p: &Path, data: &Option<String>) -> Result<()> {
    match data {
        Some(s) => {
            fs::create_dir_all(p.parent().context("Cale fără director")?)?;
            atomic(p, s.as_bytes())
        }
        None => {
            if p.try_exists()? {
                fs::remove_file(p)?;
            }
            Ok(())
        }
    }
}
pub fn commit(root: &Path, home: &Path, reason: &str, changes: Vec<Change>) -> Result<String> {
    ensure!(
        !changes.is_empty() && changes.len() <= 512,
        "Lot gol sau prea mare"
    );
    let dir = home.join("journal");
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(home.join("edit.lock"))?;
    lock.try_lock()
        .map_err(|_| anyhow::anyhow!("Altă fereastră modifică proiectul"))?;
    let mut seen = BTreeSet::new();
    for r in &changes {
        let p = safe(root, &r.path)?;
        ensure!(
            r.after
                .as_ref()
                .is_none_or(|a| a.len() <= LARGEST && !a.contains('\0')),
            "Conținut nesuportat în {}",
            r.path
        );
        ensure!(
            seen.insert(p.clone()) && disk(&p)? == r.before,
            "Conflict pe disc la {}. Lotul a rămas intact.",
            r.path
        );
    }
    let mut b = Batch {
        id: unique(),
        when: now(),
        reason: reason.into(),
        status: "writing".into(),
        files: changes,
    };
    let path = dir.join(format!("{}.json", b.id));
    atomic(&path, &serde_json::to_vec(&b)?)?;
    let mut done = 0;
    let result = (|| -> Result<()> {
        for r in &b.files {
            let p = safe(root, &r.path)?;
            ensure!(disk(&p)? == r.before, "Modificare concurentă la {}", r.path);
            done += 1;
            install(&p, &r.after)?;
        }
        b.status = "saved".into();
        atomic(&path, &serde_json::to_vec(&b)?)?;
        Ok(())
    })();
    if let Err(e) = result {
        let mut conflicts = vec![];
        for r in b.files[..done].iter().rev() {
            if let Ok(p) = safe(root, &r.path) {
                if disk(&p).is_ok_and(|v| v == r.after) {
                    if install(&p, &r.before).is_err() {
                        conflicts.push(r.path.clone());
                    }
                } else if !disk(&p).is_ok_and(|v| v == r.before) {
                    conflicts.push(r.path.clone());
                }
            } else {
                conflicts.push(r.path.clone());
            }
        }
        b.status = if conflicts.is_empty() {
            "rolled-back".into()
        } else {
            "conflict".into()
        };
        let _ = atomic(&path, &serde_json::to_vec(&b)?);
        if !conflicts.is_empty() {
            bail!(
                "{} · verifică manual {} · jurnal {}",
                e,
                conflicts.join(", "),
                b.id
            )
        }
        bail!("{} · verifică jurnalul {}", e, b.id)
    }
    Ok(b.id)
}
pub fn history(home: &Path) -> Vec<PathBuf> {
    let mut files = fs::read_dir(home.join("journal"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|x| x.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect::<Vec<_>>();
    files.sort();
    files.reverse();
    files
}
pub fn reverse(root: &Path, file: &Path) -> Result<Vec<Change>> {
    let b: Batch = serde_json::from_slice(&fs::read(file)?)?;
    let mut edits = vec![];
    for r in b.files {
        let content = disk(&safe(root, &r.path)?)?;
        if content == r.before {
            continue;
        }
        ensure!(content == r.after, "Modificare externă la {}", r.path);
        edits.push(Change {
            path: r.path,
            before: content,
            after: r.before,
        });
    }
    ensure!(!edits.is_empty(), "Lot deja restaurat");
    Ok(edits)
}
