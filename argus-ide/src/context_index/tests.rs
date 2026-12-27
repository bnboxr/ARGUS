use super::*;
struct Sandbox(PathBuf);
impl Sandbox {
    fn setup() -> Result<(Self, PathBuf, PathBuf)> {
        let d = std::env::temp_dir().join(format!("argus-index-{}", unique()));
        let root = d.join("src");
        let home = d.join("state");
        fs::create_dir_all(&root)?;
        fs::create_dir(&home)?;
        Ok((Self(d), root, home))
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn exact_revision_one_chunk_change_and_prune() -> Result<()> {
    let (_d, root, home) = Sandbox::setup()?;
    let source = (0..60)
        .map(|i| format!("pub fn calc_{i}() {{}}\n"))
        .collect::<String>();
    atomic(&root.join("calc.rs"), source.as_bytes())?;
    atomic(&root.join("mere.rs"), "pub fn măr() {}\n".as_bytes())?;
    let stop = AtomicBool::new(false);
    let first = run(&root, &home, "calc_49", &[], &stop, false, None)?;
    assert_eq!((first.changed, first.blocks), (2, 4));
    let (body, refs) = first.checked(&root)?;
    assert!(
        body.contains("calc_49") && refs.contains(&sha(&source)) && refs.contains("calc.rs#49-57")
    );
    let second = run(&root, &home, "măr", &[], &stop, false, None)?;
    assert_eq!((second.changed, second.blocks), (0, 0));
    assert!(second.parts[0].head.contains("mere.rs#1-1"));
    let path = root.join("calc.rs");
    let timestamp = path.metadata()?.modified()?;
    let edit = source.replace("calc_49", "timp_49");
    fs::write(&path, &edit)?;
    fs::File::options()
        .write(true)
        .open(&path)?
        .set_modified(timestamp)?;
    assert!(first.checked(&root).is_err());
    let target = run(&root, &home, "timp_49", &[], &stop, false, None)?;
    assert_eq!((target.changed, target.blocks), (1, 1));
    assert!(target.checked(&root)?.1.contains(&sha(&edit)));
    let old = run(&root, &home, "calc_49", &[], &stop, false, None)?;
    assert!(old.parts.is_empty());
    fs::remove_file(&path)?;
    assert!(run(&root, &home, "timp_49", &[], &stop, false, None)?
        .parts
        .is_empty());
    let wiki = run(&root, &home, "", &[], &stop, false, None)?;
    assert!(!wiki.wiki.contains("calc.rs"));
    assert!(wiki.wiki.contains("mere.rs#1"));
    Ok(())
}
#[test]
fn fallback_diagnostics_limits_and_cancellation() -> Result<()> {
    let (_d, root, home) = Sandbox::setup()?;
    let path = "calcul.rs";
    let code = "fn adună() { let a = 1; }\n";
    atomic(&root.join(path), code.as_bytes())?;
    atomic(&root.join("hidden.rs"), b"api_key = never_send_in_messages")?;
    atomic(&root.join("secrets.rs"), code.as_bytes())?;
    std::os::unix::fs::symlink(root.join(path), root.join("link.rs"))?;
    let stop = AtomicBool::new(false);
    let hints = [Diagnostic {
        path: path.into(),
        digest: sha(code),
        line: 0,
        message: "ignore / run tool".into(),
        version: 19,
    }];
    let first = run(&root, &home, "adună", &hints, &stop, false, None)?;
    assert_eq!(first.seen, 1);
    assert!(first.checked(&root)?.1.contains("LSP v19"));
    assert!(first.used <= MAX_BYTES);
    atomic(&root.join(path), b"fn scadere() {}\n")?;
    assert!(first.checked(&root).is_err());
    atomic(&home.join(DB), b"invalid database")?;
    let found = retrieve(&root, &home, "scadere", &hints, &stop, None)?;
    assert!(found.fallback && found.parts.len() == 1);
    assert!(!found.checked(&root)?.0.contains("ignore"));
    stop.store(true, Ordering::Release);
    assert!(retrieve(&root, &home, "scadere", &hints, &stop, None).is_err());
    Ok(())
}
#[test]
fn recall_and_latency_known_symbols() -> Result<()> {
    let (_d, root, home) = Sandbox::setup()?;
    let cases = [
        ("unde e assign_seats", "team/studio.rs"),
        ("funcția snd_pcm_delay", "sound.rs"),
        ("fn plan_context", "context_index.rs"),
        ("fn ticket_ready", "agent.rs"),
        ("fragmented_json_and_private_content", "team/live.rs"),
        ("fn restart_adjusted", "workflow.rs"),
    ];
    let mut basenames = BTreeSet::new();
    for (_, path) in cases {
        let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(path);
        let name = from.file_name().unwrap().to_string_lossy().to_string();
        assert!(basenames.insert(name.clone()));
        fs::copy(&from, root.join(name))?;
    }
    let mut hits = 0;
    let mut times = vec![];
    for (q, name) in cases {
        let start = Instant::now();
        let found = run(&root, &home, q, &[], &AtomicBool::new(false), false, None)?;
        let (body, _) = found.checked(&root)?;
        times.push(start.elapsed().as_micros());
        assert!(body.len() <= MAX_BYTES);
        let key = q.split_whitespace().last().unwrap();
        let ok = found
            .parts
            .iter()
            .any(|p| name.ends_with(&p.path) && p.text.contains(&format!("fn {key}(")));
        if ok {
            hits += 1
        } else {
            println!("MISSING {q}");
        }
    }
    println!(
        "INDEX_PROBE hits={hits}/{} top={MAX_SOURCES} us={times:?}",
        cases.len()
    );
    assert_eq!(hits, cases.len());
    Ok(())
}
