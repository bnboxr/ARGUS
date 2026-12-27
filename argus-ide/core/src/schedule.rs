use anyhow::{ensure, Result};
pub fn allowed(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 380
        && !path.starts_with('/')
        && !path.contains('\\')
        && path.split('/').all(|s| {
            !s.starts_with('.')
                && !s.is_empty()
                && !s.chars().any(|c| {
                    c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
        })
        && ![
            ".key",
            ".p12",
            ".pem",
            ".pfx",
            ".kdbx",
            "credentials",
            "passwd",
            "secrets",
            "id_rsa",
            "id_ed25519",
            "password",
        ]
        .iter()
        .any(|k| path.to_lowercase().contains(k))
}

pub const MAX_AGENTS: usize = 24;
pub const PAUSED: u32 = 1;
pub const DONE: u32 = 2;
pub const REVOKED: u32 = 4;
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub step: u64,
    pub after: i32,
    pub flags: u32,
}
/// Only a predecessor can be declared as a dependency. A fast worker is held
/// at the lowest unfinished step until every runnable peer has caught up.
pub fn ready(states: &[State]) -> Option<u32> {
    if states.len() > MAX_AGENTS {
        return None;
    }
    let mut mask = 0u32;
    let mut floor = u64::MAX;
    for (i, p) in states.iter().enumerate() {
        if p.after < -1 || p.after >= i as i32 || p.flags & !(PAUSED | DONE | REVOKED) != 0 {
            return None;
        }
        if p.flags != 0 || p.after >= 0 && states[p.after as usize].flags & (DONE | REVOKED) != DONE
        {
            continue;
        }
        if p.step < floor {
            floor = p.step;
            mask = 0
        }
        if p.step == floor {
            mask |= 1 << i
        }
    }
    Some(mask)
}
pub fn affected(states: &[State], who: Option<usize>) -> Vec<usize> {
    let mut ids = Vec::new();
    for (i, p) in states.iter().enumerate() {
        if p.flags & REVOKED == 0
            && (who.is_none_or(|x| x == i) || (p.after >= 0 && ids.contains(&(p.after as usize))))
        {
            ids.push(i)
        }
    }
    ids
}
pub fn replace(
    text: &str,
    visible: std::ops::Range<usize>,
    old: &str,
    new: &str,
) -> Result<String> {
    let Some(page) = text.get(visible) else {
        anyhow::bail!("Interval de lectură invalid")
    };
    ensure!(
        old != new
            && if text.is_empty() {
                old.is_empty()
            } else {
                !old.is_empty() && page.contains(old) && text.find(old) == text.rfind(old)
            },
        "Fragmentul trebuie să fie unic, vizibil și schimbat"
    );
    ensure!(
        text.len() - old.len() + new.len() <= 5_000_000 && !new.contains('\0'),
        "Propunere prea mare sau binară"
    );
    Ok(text.replacen(old, new, 1))
}
