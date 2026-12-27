//! In-process Git. All paths refer to the current worktree.
use super::*;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
type Ptr = *mut c_void;
type Code = c_int;
type Dropper = unsafe extern "C" fn(Ptr);
struct Handle(Ptr, Dropper);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { (self.1)(self.0) }
    }
}
struct Library(unsafe extern "C" fn() -> Code);
impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            (self.0)();
        }
    }
}
/// libgit2 is built into the program, so nothing has to be installed.
macro_rules! symbol {
    ($lib:expr,$name:ident,$t:ty) => {{
        extern "C" {
            #[allow(clashing_extern_declarations)]
            fn $name();
        }
        let _: &Library = &$lib;
        std::mem::transmute::<*const (), $t>($name as *const ())
    }};
}
extern "C" {
    fn git_libgit2_init() -> Code;
    fn git_libgit2_shutdown() -> Code;
}
use libgit2_sys as _;
fn repository<T>(root: &Path, call: impl FnOnce(&Library, Ptr) -> Result<T>) -> Result<T> {
    unsafe {
        ensure!(git_libgit2_init() > 0, "Inițializare Git eșuată");
        let lib = Library(git_libgit2_shutdown);
        let open = symbol!(
            lib,
            git_repository_open,
            unsafe extern "C" fn(*mut Ptr, *const c_char) -> Code
        );
        let free = symbol!(lib, git_repository_free, Dropper);
        let mut repo = std::ptr::null_mut();
        ensure!(
            open(
                &mut repo,
                CString::new(root.as_os_str().as_encoded_bytes())?.as_ptr()
            ) == 0,
            "Deschide rădăcina unui depozit Git local"
        );
        let _repo = Handle(repo, free);
        call(&lib, repo)
    }
}
pub fn badge(flags: u32) -> String {
    let f = |v: u32| {
        if v & 1 != 0 {
            "+"
        } else if v & 2 != 0 {
            "M"
        } else if v & 4 != 0 {
            "D"
        } else if v & 8 != 0 {
            "R"
        } else {
            "·"
        }
    };
    if flags & 32768 != 0 {
        "!!".into()
    } else {
        format!("{}{}", f(flags), f(flags >> 7))
    }
}
type Item = unsafe extern "C" fn(*const c_char, u32, Ptr) -> Code;
unsafe extern "C" fn item(path: *const c_char, flags: u32, out: Ptr) -> Code {
    if let Ok(p) = CStr::from_ptr(path).to_str() {
        (*(out as *mut Vec<(String, u32)>)).push((p.into(), flags));
    }
    0
}
pub fn status(root: &Path) -> Result<(String, Vec<(String, u32)>)> {
    repository(root, |lib, repo| unsafe {
        let head = symbol!(
            lib,
            git_repository_head,
            unsafe extern "C" fn(*mut Ptr, Ptr) -> Code
        );
        let free = symbol!(lib, git_reference_free, Dropper);
        let name = symbol!(
            lib,
            git_reference_shorthand,
            unsafe extern "C" fn(Ptr) -> *const c_char
        );
        let list = symbol!(
            lib,
            git_status_foreach,
            unsafe extern "C" fn(Ptr, Item, Ptr) -> Code
        );
        let mut current = std::ptr::null_mut();
        let mut branch = String::from("HEAD");
        if head(&mut current, repo) == 0 {
            let _ref = Handle(current, free);
            let s = name(current);
            if !s.is_null() {
                branch = CStr::from_ptr(s).to_string_lossy().to_string()
            }
        }
        let mut v: Vec<(String, u32)> = vec![];
        ensure!(
            list(repo, item, (&mut v as *mut Vec<(String, u32)>).cast()) == 0,
            "Nu pot citi starea Git"
        );
        Ok((format!("{branch}   ·   {}", counted(v.len(), "modificare", "modificări")), v))
    })
}
pub fn stage(root: &Path, path: &str) -> Result<()> {
    let target = safe(root, path)?;
    let exists = target.try_exists()?;
    ensure!(!exists || target.is_file(), "Alege un fișier");
    repository(root, |lib, repo| unsafe {
        let get = symbol!(
            lib,
            git_repository_index,
            unsafe extern "C" fn(*mut Ptr, Ptr) -> Code
        );
        let free = symbol!(lib, git_index_free, Dropper);
        let update = if exists {
            symbol!(
                lib,
                git_index_add_bypath,
                unsafe extern "C" fn(Ptr, *const c_char) -> Code
            )
        } else {
            symbol!(
                lib,
                git_index_remove_bypath,
                unsafe extern "C" fn(Ptr, *const c_char) -> Code
            )
        };
        let write = symbol!(lib, git_index_write, unsafe extern "C" fn(Ptr) -> Code);
        let mut index = std::ptr::null_mut();
        ensure!(get(&mut index, repo) == 0, "Index Git inaccesibil");
        let _index = Handle(index, free);
        ensure!(
            update(index, CString::new(path)?.as_ptr()) == 0 && write(index) == 0,
            "Nu s-a actualizat indexul Git"
        );
        Ok(())
    })
}

// Opaque libgit2 handles avoid depending on the sizes of format-specific OIDs.
#[repr(C)]
struct Buffer {
    ptr: *mut c_char,
    reserved: usize,
    size: usize,
}
pub fn diff(root: &Path, staged: bool) -> Result<String> {
    repository(root, |lib, repo| unsafe {
        let work = symbol!(
            lib,
            git_diff_index_to_workdir,
            unsafe extern "C" fn(*mut Ptr, Ptr, Ptr, Ptr) -> Code
        );
        let index = symbol!(
            lib,
            git_diff_tree_to_index,
            unsafe extern "C" fn(*mut Ptr, Ptr, Ptr, Ptr, Ptr) -> Code
        );
        let resolve = symbol!(
            lib,
            git_revparse_single,
            unsafe extern "C" fn(*mut Ptr, Ptr, *const c_char) -> Code
        );
        let free_object = symbol!(lib, git_object_free, Dropper);
        let free_diff = symbol!(lib, git_diff_free, Dropper);
        let encode = symbol!(
            lib,
            git_diff_to_buf,
            unsafe extern "C" fn(*mut Buffer, Ptr, Code) -> Code
        );
        let free_buffer = symbol!(lib, git_buf_dispose, unsafe extern "C" fn(*mut Buffer));
        let null = std::ptr::null_mut();
        let mut d = null;
        let result = if staged {
            let mut tree = null;
            let rc = resolve(&mut tree, repo, c"HEAD^{tree}".as_ptr());
            ensure!(rc == 0 || rc == -3 || rc == -9, "Nu pot citi arborele Git");
            let _tree = (!tree.is_null()).then(|| Handle(tree, free_object));
            index(&mut d, repo, tree, null, null)
        } else {
            work(&mut d, repo, null, null)
        };
        ensure!(result == 0, "Diferențe Git indisponibile");
        let _d = Handle(d, free_diff);
        let mut buf = Buffer {
            ptr: std::ptr::null_mut(),
            reserved: 0,
            size: 0,
        };
        let rc = encode(&mut buf, d, 1);
        let bytes = if rc == 0 && !buf.ptr.is_null() && buf.size <= 12_000_000 {
            std::slice::from_raw_parts(buf.ptr.cast::<u8>(), buf.size).to_vec()
        } else {
            vec![]
        };
        free_buffer(&mut buf);
        ensure!(
            rc == 0 && !bytes.is_empty(),
            "Nu există diferențe text sub limita de 12 MB"
        );
        Ok(String::from_utf8(bytes).context("Diff Git non UTF-8")?)
    })
}
pub fn parts(root: &Path, name: &str, staged: bool) -> Result<Vec<String>> {
    safe(root, name)?;
    ensure!(
        name.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_-./".contains(&c)),
        "Fragmentele necesită un nume simplu"
    );
    let text = diff(root, staged)?;
    let filename = format!("diff --git a/{name} b/{name}\n");
    let mut sections = vec![];
    let mut selected = false;
    for line in text.split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            selected = line == filename;
            continue;
        }
        if !selected {
            continue;
        }
        if line.starts_with("new file")
            || line.starts_with("deleted file")
            || line.starts_with("new mode")
        {
            bail!("Pentru schimbări de tip sau creare folosește întreg fișierul")
        }
        if let Some(head) = line.strip_prefix("@@ -") {
            let (old, rest) = head.split_once(" +").context("Format diff invalid")?;
            let (new, tail) = rest.split_once(" @@").context("Format diff invalid")?;
            let header = if staged {
                format!("@@ -{new} +{old} @@{tail}")
            } else {
                line.to_owned()
            };
            sections.push(format!("{filename}--- a/{name}\n+++ b/{name}\n{header}"));
        } else if let Some(piece) = sections.last_mut() {
            if staged && line.starts_with(['+', '-']) {
                piece.push(if line.starts_with('+') { '-' } else { '+' });
                piece.push_str(&line[1..])
            } else {
                piece.push_str(line)
            }
        }
    }
    ensure!(!sections.is_empty(), "Niciun fragment de text eligibil");
    Ok(sections)
}
pub fn apply_hunk(root: &Path, patch: &str) -> Result<()> {
    repository(root, |lib, repo| unsafe {
        let parse = symbol!(
            lib,
            git_diff_from_buffer,
            unsafe extern "C" fn(*mut Ptr, *const c_char, usize) -> Code
        );
        let free = symbol!(lib, git_diff_free, Dropper);
        let apply = symbol!(
            lib,
            git_apply,
            unsafe extern "C" fn(Ptr, Ptr, Code, Ptr) -> Code
        );
        let mut d = std::ptr::null_mut();
        ensure!(
            parse(&mut d, patch.as_ptr().cast(), patch.len()) == 0,
            "Fragment invalid"
        );
        let _d = Handle(d, free);
        ensure!(
            apply(repo, d, 1, std::ptr::null_mut()) == 0,
            "Indexul Git s-a schimbat sau contextul nu mai corespunde"
        );
        Ok(())
    })
}
pub fn resolution(input: &str, choice: &str) -> Result<String> {
    let mut out = String::new();
    let mut side = 0;
    let mut count = 0;
    for line in input.split_inclusive('\n') {
        let s = line.trim_end();
        if s.starts_with("<<<<<<< ") {
            ensure!(side == 0, "Conflict imbricat");
            side = 1;
            continue;
        }
        if s.starts_with("||||||| ") && side == 1 {
            side = 2;
            continue;
        }
        if s == "=======" && (side == 1 || side == 2) {
            side = 3;
            continue;
        }
        if s.starts_with(">>>>>>> ") {
            ensure!(side == 3, "Conflict incomplet");
            side = 0;
            count += 1;
            continue;
        }
        if side == 0
            || side == 1 && matches!(choice, "ours" | "both")
            || side == 3 && matches!(choice, "theirs" | "both")
        {
            out.push_str(line)
        }
    }
    ensure!(side == 0 && count > 0, "Nu există un conflict complet");
    Ok(out)
}

// libgit2's stable C entry points, resolved only when the user requests Git.
#[repr(C, align(8))]
struct Oid([u8; 32]);
unsafe fn object(lib: &Library, repo: Ptr, rev: &str) -> Result<Handle> {
    let parse = symbol!(
        lib,
        git_revparse_single,
        unsafe extern "C" fn(*mut Ptr, Ptr, *const c_char) -> Code
    );
    let free = symbol!(lib, git_object_free, Dropper);
    let mut obj = std::ptr::null_mut();
    ensure!(
        parse(&mut obj, repo, CString::new(rev)?.as_ptr()) == 0 && !obj.is_null(),
        "Referință Git indisponibilă"
    );
    Ok(Handle(obj, free))
}
unsafe fn key(lib: &Library, obj: Ptr) -> Result<String> {
    let id = symbol!(lib, git_object_id, unsafe extern "C" fn(Ptr) -> *const u8);
    let ptr = id(obj);
    ensure!(!ptr.is_null(), "Lipsește ID-ul obiectului");
    Ok(hex::encode(std::slice::from_raw_parts(ptr, 20)))
}
unsafe fn normal(lib: &Library, repo: Ptr) -> Result<()> {
    let state = symbol!(lib, git_repository_state, unsafe extern "C" fn(Ptr) -> Code);
    ensure!(
        state(repo) == 0,
        "Finalizează întâi operația Git aflată în curs"
    );
    Ok(())
}
unsafe fn staged(lib: &Library, repo: Ptr) -> Result<(Oid, Option<Handle>, String)> {
    normal(lib, repo)?;
    let unborn = symbol!(
        lib,
        git_repository_head_unborn,
        unsafe extern "C" fn(Ptr) -> Code
    );
    let parent = if unborn(repo) == 1 {
        None
    } else {
        Some(object(lib, repo, "HEAD^{commit}")?)
    };
    let open = symbol!(
        lib,
        git_repository_index,
        unsafe extern "C" fn(*mut Ptr, Ptr) -> Code
    );
    let free = symbol!(lib, git_index_free, Dropper);
    let write = symbol!(
        lib,
        git_index_write_tree,
        unsafe extern "C" fn(*mut Oid, Ptr) -> Code
    );
    let mut idx = std::ptr::null_mut();
    ensure!(open(&mut idx, repo) == 0, "Index inaccesibil");
    let _index = Handle(idx, free);
    let mut oid = Oid([0; 32]);
    ensure!(write(&mut oid, idx) == 0, "Index cu conflicte nerezolvate");
    let base = if let Some(p) = &parent {
        let id = symbol!(
            lib,
            git_commit_tree_id,
            unsafe extern "C" fn(Ptr) -> *const u8
        );
        let b = id(p.0);
        ensure!(
            !b.is_null() && std::slice::from_raw_parts(b, 20) != &oid.0[..20],
            "Nicio modificare în index"
        );
        key(lib, p.0)?
    } else {
        let count = symbol!(
            lib,
            git_index_entrycount,
            unsafe extern "C" fn(Ptr) -> usize
        );
        ensure!(count(idx) > 0, "Index gol");
        "primul".into()
    };
    let stamp = sha(format!("{base} {}", hex::encode(&oid.0[..20])));
    Ok((oid, parent, stamp))
}
fn commit_staged(root: &Path, expected: &str, msg: &str) -> Result<String> {
    repository(root, |lib, repo| unsafe {
        let (oid, parent, stamp) = staged(lib, repo)?;
        ensure!(
            stamp == expected,
            "HEAD sau indexul s-au schimbat după previzualizare"
        );
        let sig_fn = symbol!(
            lib,
            git_signature_default,
            unsafe extern "C" fn(*mut Ptr, Ptr) -> Code
        );
        let sig_free = symbol!(lib, git_signature_free, Dropper);
        let mut sig = std::ptr::null_mut();
        ensure!(
            sig_fn(&mut sig, repo) == 0,
            "Configurează identitatea Git locală"
        );
        let _sig = Handle(sig, sig_free);
        let tree_fn = symbol!(
            lib,
            git_tree_lookup,
            unsafe extern "C" fn(*mut Ptr, Ptr, *const Oid) -> Code
        );
        let tf = symbol!(lib, git_tree_free, Dropper);
        let mut tree = std::ptr::null_mut();
        ensure!(tree_fn(&mut tree, repo, &oid) == 0, "Arbore Git invalid");
        let _tree = Handle(tree, tf);
        let create = symbol!(
            lib,
            git_commit_create,
            unsafe extern "C" fn(
                *mut Oid,
                Ptr,
                *const c_char,
                Ptr,
                Ptr,
                *const c_char,
                *const c_char,
                Ptr,
                usize,
                *const Ptr,
            ) -> Code
        );
        let mut out = Oid([0; 32]);
        let parents: Vec<_> = parent.iter().map(|h| h.0).collect();
        ensure!(
            create(
                &mut out,
                repo,
                c"HEAD".as_ptr(),
                sig,
                sig,
                std::ptr::null(),
                CString::new(msg)?.as_ptr(),
                tree,
                parents.len(),
                parents.as_ptr()
            ) == 0,
            "Commit refuzat de Git"
        );
        Ok(hex::encode(&out.0[..20]))
    })
}
fn branches(root: &Path) -> Result<Vec<String>> {
    repository(root, |lib, repo| unsafe {
        let new = symbol!(
            lib,
            git_branch_iterator_new,
            unsafe extern "C" fn(*mut Ptr, Ptr, Code) -> Code
        );
        let free = symbol!(lib, git_branch_iterator_free, Dropper);
        let next = symbol!(
            lib,
            git_branch_next,
            unsafe extern "C" fn(*mut Ptr, *mut Code, Ptr) -> Code
        );
        let name = symbol!(
            lib,
            git_reference_shorthand,
            unsafe extern "C" fn(Ptr) -> *const c_char
        );
        let dropper = symbol!(lib, git_reference_free, Dropper);
        let mut iter = std::ptr::null_mut();
        ensure!(
            new(&mut iter, repo, 1) == 0,
            "Lista ramurilor este indisponibilă"
        );
        let _it = Handle(iter, free);
        let mut out = vec![];
        loop {
            let mut r = std::ptr::null_mut();
            let mut ty = 0;
            let rc = next(&mut r, &mut ty, iter);
            if rc == -31 {
                break;
            }
            ensure!(rc == 0, "Eroare la următoarea ramură");
            let _ref = Handle(r, dropper);
            let s = name(r);
            if !s.is_null() {
                if let Ok(name) = CStr::from_ptr(s).to_str() {
                    out.push(name.to_string())
                }
            }
            ensure!(out.len() <= 5000, "Prea multe ramuri locale");
        }
        out.sort();
        Ok(out)
    })
}
fn new_branch(root: &Path, n: &str) -> Result<()> {
    ensure!(!n.starts_with('-') && n.len() < 256, "Nume invalid");
    repository(root, |lib, repo| unsafe {
        normal(lib, repo)?;
        let head = object(lib, repo, "HEAD^{commit}")?;
        let create = symbol!(
            lib,
            git_branch_create,
            unsafe extern "C" fn(*mut Ptr, Ptr, *const c_char, Ptr, Code) -> Code
        );
        let free = symbol!(lib, git_reference_free, Dropper);
        let mut b = std::ptr::null_mut();
        ensure!(
            create(&mut b, repo, CString::new(n)?.as_ptr(), head.0, 0) == 0,
            "Nume invalid sau ramură existentă"
        );
        let _branch = Handle(b, free);
        Ok(())
    })
}
#[repr(C)]
struct Update {
    remove: Code,
    id: [u8; 20],
    mode: Code,
    path: *const c_char,
}
/// Commits approved changes on a new branch that starts from HEAD. The files
/// on disk, the index and the current branch stay as they are.
fn commit_aside(root: &Path, branch: &str, msg: &str, changes: &[Change]) -> Result<String> {
    ensure!(!branches(root)?.iter().any(|b| b == branch), "Ramura {branch} există deja");
    repository(root, |lib, repo| unsafe {
        normal(lib, repo)?;
        let head = object(lib, repo, "HEAD^{commit}").context("Fă întâi un commit în acest proiect")?;
        let base = object(lib, repo, "HEAD^{tree}")?;
        let blob = symbol!(lib, git_blob_create_from_buffer, unsafe extern "C" fn(*mut Oid, Ptr, *const c_void, usize) -> Code);
        let find = symbol!(lib, git_tree_entry_bypath, unsafe extern "C" fn(*mut Ptr, Ptr, *const c_char) -> Code);
        let free_entry = symbol!(lib, git_tree_entry_free, Dropper);
        let entry_id = symbol!(lib, git_tree_entry_id, unsafe extern "C" fn(Ptr) -> *const u8);
        let entry_mode = symbol!(lib, git_tree_entry_filemode, unsafe extern "C" fn(Ptr) -> Code);
        let store = |text: &str| -> Result<[u8; 20]> {
            let mut id = Oid([0; 32]);
            ensure!(blob(&mut id, repo, text.as_ptr().cast(), text.len()) == 0, "Nu pot scrie în depozitul Git");
            Ok(id.0[..20].try_into()?)
        };
        let paths = changes.iter().map(|c| Ok(CString::new(c.path.as_str())?)).collect::<Result<Vec<_>>>()?;
        let mut list = vec![];
        for (c, path) in changes.iter().zip(&paths) {
            safe(root, &c.path)?;
            let mut e = std::ptr::null_mut();
            let known = (find(&mut e, base.0, path.as_ptr()) == 0).then(|| Handle(e, free_entry));
            let mut mode = 0o100644;
            // A new branch starts from the commit, so the proposal must too.
            match (&c.before, &known) {
                (None, None) => {}
                (Some(text), Some(e)) => {
                    let id = std::slice::from_raw_parts(entry_id(e.0), 20);
                    ensure!(store(text)? == id, "{} are modificări care nu sunt încă în commit. Fă întâi commit", c.path);
                    mode = entry_mode(e.0);
                }
                _ => bail!("{} nu este la fel în ultimul commit. Fă întâi commit", c.path),
            }
            list.push(Update {
                remove: c.after.is_none().into(),
                id: c.after.as_deref().map(store).transpose()?.unwrap_or_default(),
                mode,
                path: path.as_ptr(),
            });
        }
        ensure!(!list.is_empty(), "Nicio modificare");
        let make = symbol!(lib, git_tree_create_updated, unsafe extern "C" fn(*mut Oid, Ptr, Ptr, usize, *const Update) -> Code);
        let mut id = Oid([0; 32]);
        ensure!(make(&mut id, repo, base.0, list.len(), list.as_ptr()) == 0, "Git a refuzat modificările");
        let tree = object(lib, repo, &hex::encode(&id.0[..20]))?;
        let sign = symbol!(lib, git_signature_default, unsafe extern "C" fn(*mut Ptr, Ptr) -> Code);
        let mut sig = std::ptr::null_mut();
        ensure!(sign(&mut sig, repo) == 0, "Configurează identitatea Git locală");
        let sig = Handle(sig, symbol!(lib, git_signature_free, Dropper));
        let create = symbol!(
            lib,
            git_commit_create,
            unsafe extern "C" fn(*mut Oid, Ptr, *const c_char, Ptr, Ptr, *const c_char, *const c_char, Ptr, usize, *const Ptr) -> Code
        );
        let mut out = Oid([0; 32]);
        let dest = CString::new(format!("refs/heads/{branch}"))?;
        let msg = CString::new(msg)?;
        ensure!(
            create(&mut out, repo, dest.as_ptr(), sig.0, sig.0, std::ptr::null(), msg.as_ptr(), tree.0, 1, &head.0) == 0,
            "Commit refuzat de Git"
        );
        Ok(hex::encode(&out.0[..20]))
    })
}
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        match c {
            'ă' | 'â' => out.push('a'),
            'î' => out.push('i'),
            'ș' | 'ş' => out.push('s'),
            'ț' | 'ţ' => out.push('t'),
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ if out.ends_with('-') || out.is_empty() => {}
            _ => out.push('-'),
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_matches('-');
    if out.is_empty() { "propunere".into() } else { out.into() }
}
fn switch(root: &Path, n: &str) -> Result<()> {
    ensure!(
        branches(root)?.iter().any(|b| b == n),
        "Ramură locală inexistentă"
    );
    ensure!(
        status(root)?.1.is_empty(),
        "Schimbarea cere un director și un index curate"
    );
    repository(root, |lib, repo| unsafe {
        normal(lib, repo)?;
        let dest = format!("refs/heads/{n}");
        let target = object(lib, repo, &format!("{dest}^{{commit}}"))?;
        let old = object(lib, repo, "HEAD^{commit}")?;
        let init = symbol!(
            lib,
            git_checkout_options_init,
            unsafe extern "C" fn(Ptr, u32) -> Code
        );
        let checkout = symbol!(
            lib,
            git_checkout_tree,
            unsafe extern "C" fn(Ptr, Ptr, Ptr) -> Code
        );
        let set = symbol!(
            lib,
            git_repository_set_head,
            unsafe extern "C" fn(Ptr, *const c_char) -> Code
        );
        // libgit2 initializes the complete, versioned options block, including SAFE.
        let mut opts = [0u64; 128];
        let raw = opts.as_mut_ptr().cast::<c_void>();
        ensure!(init(raw, 1) == 0, "Versiune Git incompatibilă");
        *raw.cast::<u32>().add(1) |= 1 << 19; // DONT_OVERWRITE_IGNORED
        ensure!(
            checkout(repo, target.0, raw) == 0,
            "Checkout refuzat. Verifică starea proiectului"
        );
        if set(repo, CString::new(dest)?.as_ptr()) != 0 {
            let reversed = checkout(repo, old.0, raw) == 0;
            bail!("Actualizarea HEAD a eșuat. Revenire confirmată · {reversed}");
        }
        Ok(())
    })
}
impl App {
    /// The open proposal becomes a commit on its own branch.
    pub(crate) fn put_aside(&mut self) -> Result<()> {
        let p = self.pending.as_ref().context("Nicio propunere deschisă")?;
        let goal = if p.title == self.team.title() { self.team.goal() } else { &p.title };
        let list = branches(&self.root)?;
        let base = format!("argus/{}", slug(goal));
        let name = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base}-{i}") }).find(|n| !list.contains(n)).unwrap();
        let title = goal.lines().next().unwrap_or("").chars().take(72).collect::<String>();
        let hash = commit_aside(&self.root, &name, &format!("{title}\n\nPropunere făcută în ARGUS și pusă deoparte de proprietar.\n"), &p.changes)?;
        self.pending = None;
        log(&self.home, "git-aside", &format!("{name} {hash}"))?;
        self.notice = format!("Propunerea este pe ramura {name}. Fișierele tale nu s-au schimbat.");
        Ok(())
    }
    pub fn git_command(&mut self, op: &str, s: &str) -> Result<()> {
        match op {
            "message" => {
                ensure!(!s.is_empty() && s.len() <= 2048, "Mesaj invalid");
                let stamp = repository(&self.root, |l, r| unsafe { Ok(staged(l, r)?.2) })?;
                let preview = diff(&self.root, true)?;
                self.report(&preview);
                self.show_dock = true;
                self.menu(
                    "Commit local din index · fără semnare sau hooks",
                    vec![
                        ("Renunță".into(), "dismiss".into()),
                        (
                            format!("Confirmă commit · {s}"),
                            format!("gitdo:commit:{stamp}:{s}"),
                        ),
                    ],
                );
            }
            "commit" => {
                let (stamp, msg) = s.split_once(':').context("Previzualizare absentă")?;
                let hash = commit_staged(&self.root, stamp, msg)?;
                self.action("side:git")?;
                self.report(&format!("Commit local {hash}"));
                log(&self.home, "git-commit", &hash)?;
            }
            "new" => {
                new_branch(&self.root, s)?;
                self.action("side:git")?;
                self.notice = format!("Ramură creată · {s}");
            }
            "branches" => {
                let list = branches(&self.root)?;
                ensure!(!list.is_empty(), "Nicio ramură locală");
                self.menu(
                    "Schimbă ramura locală",
                    list.iter()
                        .map(|b| (b.clone(), format!("gitdo:ask:{b}")))
                        .collect(),
                );
            }
            "ask" => self.menu(
                "Se vor reîncărca fișierele deschise",
                vec![
                    ("Renunță".into(), "dismiss".into()),
                    (
                        format!("Schimbă ramura în {s}"),
                        format!("gitdo:switch:{s}"),
                    ),
                ],
            ),
            "switch" => {
                ensure!(
                    !self.docs.iter().any(Doc::dirty)
                        && self.pending.is_none()
                        && self.task.is_none()
                        && !self.debug.connected()
                        && !self.ai.busy,
                    "Salvează fișierele și încheie sarcinile active"
                );
                switch(&self.root, s)?;
                let names: Vec<_> = self.docs.iter().map(|d| d.name.clone()).collect();
                self.docs.clear();
                for name in names {
                    if let Ok(d) = open_document(&self.root, &name) {
                        self.docs.push(d)
                    }
                }
                if self.docs.is_empty() {
                    self.docs.push(Doc::from("nou.rs".into(), None))
                }
                self.active = self.active.min(self.docs.len() - 1);
                self.right = None;
                self.viewer = None;
                self.ticket = None;
                self.work.hunk = None;
                self.rescan();
                self.action("side:git")?;
                self.persist()?;
            }
            _ => bail!("Operație Git necunoscută"),
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Block {
    pub sides: [String; 3],
    pub has_base: bool,
    pub chosen: usize,
    start: usize,
    end: usize,
}
pub struct Merge {
    path: String,
    source: String,
    pub blocks: Vec<Block>,
    pub at: usize,
    pub scroll: usize,
}
fn blocks(input: &str) -> Result<Vec<Block>> {
    let mut list = vec![];
    let mut pos = 0;
    let mut part = 0;
    let mut b = Block::default();
    for l in input.split_inclusive('\n') {
        let s = l.trim_end();
        if s.starts_with("<<<<<<< ") {
            ensure!(part == 0, "Conflict imbricat");
            b.start = pos;
            part = 1;
        } else if s.starts_with("||||||| ") && part == 1 {
            b.has_base = true;
            part = 2;
        } else if s == "=======" && matches!(part, 1 | 2) {
            part = 3;
        } else if s.starts_with(">>>>>>> ") {
            ensure!(part == 3, "Conflict incomplet");
            part = 0;
            b.end = pos + l.len();
            list.push(std::mem::take(&mut b));
        } else if part != 0 {
            b.sides[part - 1].push_str(l);
        }
        pos += l.len();
    }
    ensure!(
        part == 0 && !list.is_empty(),
        "Nu există un conflict complet"
    );
    Ok(list)
}
impl App {
    pub fn merge_action(&mut self, cmd: &str) -> Result<()> {
        if cmd == "open" {
            let d = self.doc();
            ensure!(
                !d.dirty() && d.original.is_some(),
                "Salvează fișierul înainte de rezolvare"
            );
            let s = read(&safe(&self.root, &d.name)?)?;
            ensure!(
                d.original.as_ref() == Some(&s),
                "Fișierul s-a schimbat pe disc"
            );
            self.merge = Some(Merge {
                path: d.name.clone(),
                blocks: blocks(&s)?,
                source: s,
                at: 0,
                scroll: 0,
            });
            return Ok(());
        }
        let m = self.merge.as_mut().context("Comparație închisă")?;
        match cmd {
            "close" => self.merge = None,
            "down" => {
                m.scroll = m.scroll.saturating_add(5).min(
                    m.blocks[m.at]
                        .sides
                        .iter()
                        .map(|s| s.lines().count())
                        .max()
                        .unwrap_or(1)
                        .saturating_sub(1),
                )
            }
            "up" => m.scroll = m.scroll.saturating_sub(5),
            "previous" => {
                m.at = m.at.saturating_sub(1);
                m.scroll = 0;
            }
            "next" => {
                m.at = (m.at + 1).min(m.blocks.len() - 1);
                m.scroll = 0;
            }
            "ours" | "theirs" | "both" => {
                m.blocks[m.at].chosen = match cmd {
                    "ours" => 1,
                    "theirs" => 2,
                    _ => 3,
                };
            }
            "preview" => {
                let mut out = String::new();
                let mut pos = 0;
                for (i, b) in m.blocks.iter().enumerate() {
                    if b.chosen == 0 {
                        m.at = i;
                        m.scroll = 0;
                        self.notice = format!("Alege o rezolvare pentru blocul {}", i + 1);
                        return Ok(());
                    }
                    out.push_str(&m.source[pos..b.start]);
                    pos = b.end;
                    if b.chosen & 1 != 0 {
                        out.push_str(&b.sides[0])
                    }
                    if b.chosen & 2 != 0 {
                        out.push_str(&b.sides[2])
                    }
                }
                out.push_str(&m.source[pos..]);
                self.pending = Some(Pending {
                    title: "Git · rezolvare conflicte".into(),
                    changes: vec![Change {
                        path: m.path.clone(),
                        before: Some(m.source.clone()),
                        after: Some(out),
                    }],
                    top: 0,
                });
                self.merge = None;
            }
            _ => bail!("Opțiune invalidă"),
        }
        Ok(())
    }
}
#[cfg(test)]
mod merge_tests {
    use super::*;
    /// The whole local cycle, against the installed git program as a judge.
    #[test]
    fn stage_undo_commit_branch_and_switch() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("argus-git-{}", unique()));
        let (root, home) = (dir.join("p"), dir.join("s"));
        fs::create_dir_all(&root)?;
        directory(&home)?;
        let git = |a: &[&str]| -> Result<String> {
            let o = std::process::Command::new("git").args(a).current_dir(&root).output()?;
            ensure!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            Ok(String::from_utf8_lossy(&o.stdout).trim().to_owned())
        };
        for a in [&["init", "-qb", "main"][..], &["config", "user.name", "t"], &["config", "user.email", "t@localhost"]] {
            git(a)?;
        }
        let many = |n: usize| (0..40).map(|i| if i % 30 == n { format!("schimbat {i}\n") } else { format!("linia {i}\n") }).collect::<String>();
        fs::write(root.join("a.txt"), many(99))?;
        git(&["add", "."])?;
        git(&["commit", "-qm", "unu"])?;
        let mut app = App::new(root.canonicalize()?, true, true)?;
        app.home = home;
        fs::write(root.join("a.txt"), many(2))?;
        fs::write(root.join("b.txt"), "nou\n")?;
        let (head, list) = status(&root)?;
        assert_eq!((head.as_str(), list.len()), ("main   ·   2 modificări", 2));
        let hunks = parts(&root, "a.txt", false)?;
        assert_eq!(hunks.len(), 2);
        app.stage_with_history(&hunks[1], true)?;
        let staged = diff(&root, true)?;
        assert!(staged.contains("+schimbat 32") && !staged.contains("+schimbat 2\n"));
        app.undo_index("")?;
        let key = app.query.take().unwrap().items[1].1.clone();
        app.action(&key)?;
        assert!(git(&["diff", "--cached"])?.is_empty());
        app.stage_with_history("b.txt", false)?;
        app.git_command("message", "al doilea")?;
        let key = app.query.take().unwrap().items[1].1.clone();
        app.action(&key)?;
        assert_eq!(git(&["log", "--format=%s", "--name-only", "-1"])?, "al doilea\n\nb.txt");
        fs::write(root.join("a.txt"), many(99))?;
        app.git_command("new", "lucru")?;
        app.git_command("switch", "lucru")?;
        assert_eq!(git(&["branch", "--show-current"])?, "lucru");
        assert_eq!(branches(&root)?.len(), 2);
        // A proposal on its own branch leaves everything else in place.
        fs::create_dir_all(root.join("sub/dir"))?;
        fs::write(root.join("sub/dir/x.sh"), "echo\n")?;
        fs::set_permissions(root.join("sub/dir/x.sh"), std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
        git(&["add", "."])?;
        git(&["commit", "-qm", "trei"])?;
        let change = |path: &str, before: Option<&str>, after: Option<&str>| Change { path: path.into(), before: before.map(Into::into), after: after.map(Into::into) };
        let proposal = || Pending {
            title: "Adaugă ștergerea în lotul mare".into(),
            changes: vec![change("sub/dir/x.sh", Some("echo\n"), Some("echo 2\n")), change("alt/nou.txt", None, Some("nou\n")), change("b.txt", Some("nou\n"), None)],
            top: 0,
        };
        let head = git(&["rev-parse", "HEAD"])?;
        for name in ["argus/adauga-stergerea-in-lotul-mare", "argus/adauga-stergerea-in-lotul-mare-2"] {
            app.pending = Some(proposal());
            app.action("aside")?;
            assert!(app.pending.is_none());
            assert_eq!(git(&["diff", "--no-renames", "--name-status", "HEAD", name])?, "A\talt/nou.txt\nD\tb.txt\nM\tsub/dir/x.sh");
            assert!(git(&["ls-tree", name, "sub/dir/x.sh"])?.starts_with("100755") && git(&["show", &format!("{name}:sub/dir/x.sh")])? == "echo 2");
        }
        assert_eq!((git(&["rev-parse", "HEAD"])?, git(&["status", "--porcelain"])?.as_str(), git(&["branch", "--show-current"])?.as_str()), (head, "", "lucru"));
        fs::write(root.join("b.txt"), "fără commit\n")?;
        app.pending = Some(Pending { changes: vec![change("b.txt", Some("fără commit\n"), Some("x"))], ..proposal() });
        assert!(app.action("aside").unwrap_err().to_string().contains("Fă întâi commit") && app.pending.is_some());
        git(&["fsck", "--strict"])?;
        Ok(fs::remove_dir_all(dir)?)
    }
    #[test]
    fn three_sides() {
        let s = "start\r\n<<<<<<< a\r\nA\r\n||||||| old\r\nO\r\n=======\r\nB\r\n>>>>>>> b\r\nrest";
        let v = blocks(s).unwrap();
        assert_eq!(v[0].sides, ["A\r\n", "O\r\n", "B\r\n"]);
        assert_eq!(&s[v[0].end..], "rest");
        assert!(blocks("<<<<<<< a\nb").is_err());
    }
}

// Keep the index separate from working-tree rollback. Never restore over a
// third-party update. A missing index before first stage is recorded explicitly.
fn index_file(root: &Path) -> Result<PathBuf> {
    let meta = root.join(".git");
    ensure!(
        meta.is_dir() && !meta.is_symlink(),
        "Captura indexului cere un depozit local cu .git propriu"
    );
    let p = meta.join("index");
    ensure!(!p.is_symlink(), "Index legat simbolic refuzat");
    Ok(p)
}
fn index_bytes(p: &Path) -> Result<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    if !p.try_exists()? {
        return Ok(vec![]);
    }
    let f = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(p)?;
    ensure!(
        f.metadata()?.is_file() && f.metadata()?.len() <= 64_000_000,
        "Index neacceptat"
    );
    use std::io::Read;
    let mut data = Vec::new();
    f.take(64_000_001).read_to_end(&mut data)?;
    ensure!(
        data.starts_with(b"DIRC") && data.len() <= 64_000_000,
        "Index nevalid"
    );
    Ok(data)
}
fn head_stamp(root: &Path) -> Result<String> {
    repository(root, |lib, repo| unsafe {
        let unborn = symbol!(
            lib,
            git_repository_head_unborn,
            unsafe extern "C" fn(Ptr) -> Code
        );
        let mut stamp = fs::read(root.join(".git/HEAD"))?;
        if unborn(repo) != 1 {
            let h = object(lib, repo, "HEAD^{commit}")?;
            stamp.extend(key(lib, h.0)?.as_bytes());
        }
        Ok(sha(stamp))
    })
}
impl App {
    pub fn stage_with_history(&self, arg: &str, hunk: bool) -> Result<()> {
        let apply = || {
            if hunk {
                apply_hunk(&self.root, arg)
            } else {
                stage(&self.root, arg)
            }
        };
        // A linked worktree has an indirect gitdir. libgit2 still handles staging.
        if self.root.join(".git").is_file() {
            return apply();
        }
        let p = index_file(&self.root)?;
        let dir = self.home.join("git-index");
        directory(&dir)?;
        let before = index_bytes(&p)?;
        let head = head_stamp(&self.root)?;
        let id = unique();
        let data = dir.join(format!("{id}.bin"));
        atomic(&data, &before)?;
        ensure!(
            sha(index_bytes(&p)?) == sha(&before) && head == head_stamp(&self.root)?,
            "Indexul sau HEAD s-a schimbat"
        );
        apply()?;
        let after = sha(index_bytes(&p)?);
        let info = serde_json::json!({"id":id,"head":head,"before":sha(&before),"after":after,"time":now(),"op":if hunk{"fragment"}else{"fișier"}});
        atomic(&dir.join(format!("{id}.json")), &serde_json::to_vec(&info)?)?;
        atomic(&dir.join("last"), id.as_bytes())?;
        Ok(())
    }
    pub fn undo_index(&mut self, expected: &str) -> Result<()> {
        use std::{io::Write, os::unix::fs::OpenOptionsExt};
        let d = self.home.join("git-index");
        let id = fs::read_to_string(d.join("last"))
            .context("Nu există o selecție recentă a indexului")?;
        ensure!(
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'),
            "ID invalid"
        );
        let info = fs::read(d.join(format!("{id}.json")))?;
        let record: serde_json::Value = serde_json::from_slice(&info)?;
        let p = index_file(&self.root)?;
        let verify = || -> Result<()> {
            ensure!(
                record["id"] == id
                    && record["head"] == head_stamp(&self.root)?
                    && record["after"] == sha(index_bytes(&p)?),
                "Indexul sau HEAD s-a schimbat între timp. Revenire refuzată."
            );
            Ok(())
        };
        verify()?;
        let token = sha(&info);
        if expected.is_empty() {
            self.report(&diff(&self.root, true)?);
            self.show_dock = true;
            self.menu(
                "Revino la indexul anterior. Fișierele din proiect rămân intacte.",
                vec![
                    ("Renunță".into(), "dismiss".into()),
                    (
                        format!("Restabilește indexul · {id}"),
                        format!("undoindex:{token}"),
                    ),
                ],
            );
            return Ok(());
        }
        ensure!(token == expected, "Previzualizare expirată");
        let before = fs::read(d.join(format!("{id}.bin")))?;
        ensure!(
            record["before"] == sha(&before) && (before.is_empty() || before.starts_with(b"DIRC")),
            "Copie de index invalidă"
        );
        let lock = p.with_file_name("index.lock");
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&lock)
            .context("Index Git ocupat")?;
        let result = (|| -> Result<()> {
            verify()?;
            if before.is_empty() {
                if p.try_exists()? {
                    fs::remove_file(&p)?
                }
                fs::remove_file(&lock)?;
            } else {
                f.write_all(&before)?;
                f.sync_all()?;
                fs::rename(&lock, &p)?;
            }
            fs::File::open(p.parent().unwrap())?.sync_all()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(lock);
        }
        result?;
        log(&self.home, "git-index-undo", &id)?;
        self.work.hunk = None;
        self.action("side:git")?;
        self.notice = "Index restaurat".into();
        Ok(())
    }
}
