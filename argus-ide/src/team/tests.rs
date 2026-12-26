use super::*;
use serde_json::{json, Value};

struct Workspace {
    dir: PathBuf,
    home: PathBuf,
    root: PathBuf,
}
impl Workspace {
    fn new() -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("argus-crew-{}", unique()));
        let root = dir.join("project");
        let home = dir.join("state");
        directory(&dir)?;
        directory(&root)?;
        directory(&home)?;
        atomic(&root.join("a.rs"), b"pub fn a()->i32 { 0 }\n")?;
        atomic(&root.join("b.rs"), b"pub fn b()->i32 { 0 }\n")?;
        atomic(
            &root.join(contracts::FILE),
            br#"[{"path":"a.rs","contains":["{ 2 }"]},{"path":"b.rs","contains":["{ 3 }"]}]"#,
        )?;
        Ok(Self { dir, home, root })
    }
    fn board(&self) -> Result<Board> {
        let mut b = Board::new();
        b.goal = "Repară funcțiile".into();
        b.add("a.rs")?;
        b.add("b.rs")?;
        b.testing = true;
        b.native = true;
        Ok(b)
    }
}
impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}
fn patch(old: &str, new: &str) -> String {
    json!({"action":"patch","old":old,"new":new,"note":format!("Înlocuire {old} cu {new}")})
        .to_string()
}
const DONE: &str = r#"{"action":"done","note":"Revizie pregătită"}"#;
fn drive(t: &mut Team, w: &Workspace) -> Result<()> {
    let start = Instant::now();
    while t.running || !t.active.is_empty() || t.checker.is_some() {
        ensure!(start.elapsed() < Duration::from_secs(8), "Blocaj");
        t.tick(&w.home, &w.root, true, false)?;
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}
#[test]
fn script_repair_recheck_commit_recover_rollback() -> Result<()> {
    let w = Workspace::new()?;
    let mut t = Team {
        board: w.board()?,
        running: true,
        ..Default::default()
    };
    t.seed = Some(TeamEngine::scripted(Arc::new(|request, _| {
        let v: Value = serde_json::from_str(request)?;
        Ok(
            match (v["agent"].as_u64().unwrap(), v["step"].as_u64().unwrap()) {
                (1, 0) => patch("{ 0 }", "{ 1 }"),
                (1, 2) => {
                    assert!(v["test_feedback"].as_str().unwrap().contains("EȘEC"));
                    patch("{ 1 }", "{ 2 }")
                }
                (2, 0) => patch("{ 0 }", "{ 3 }"),
                _ => DONE.into(),
            },
        )
    })));
    drive(&mut t, &w)?;
    assert_eq!(t.board.people[0].repairs, 1);
    assert_eq!(t.board.people[0].step, 4);
    assert_eq!(t.board.people[1].step, 2);
    assert!(t
        .board
        .people
        .iter()
        .all(|p| p.receipt.as_ref().is_some_and(|r| r.ok)));
    let joint = t.board.joint.as_ref().unwrap();
    assert!(joint.ok && joint.base != joint.candidate);
    let report = t.board.report(&w.home, 0)?;
    for title in [
        "Ce am observat",
        "Ce cred",
        "Ce am încercat",
        "Ce s-a reparat",
        "Ce mai trebuie verificat",
        "dovadă intactă",
    ] {
        assert!(report.contains(title))
    }
    assert!(t.board.people[0]
        .coverage
        .as_ref()
        .is_some_and(|(_, a, b)| a == b));
    assert_eq!(
        fs::read_dir(t.board.dir(&w.home).join("checks"))?.count(),
        4
    );
    let p = Pending {
        title: t.title(),
        changes: t.board.changes(&w.home, &w.root, None)?,
        top: 0,
    };
    t.guard(&w.home, &w.root, &p)?;
    let log = t
        .board
        .dir(&w.home)
        .join("checks")
        .join(&joint.id)
        .join("cargo.log");
    let bytes = fs::read(&log)?;
    atomic(&log, b"altered")?;
    assert!(t.guard(&w.home, &w.root, &p).is_err());
    atomic(&log, &bytes)?;
    assert!(read(&w.root.join("a.rs"))?.contains("{ 0 }"));
    atomic(&w.root.join("else.rs"), b"// concurrent change")?;
    assert!(t.guard(&w.home, &w.root, &p).is_err());
    fs::remove_file(w.root.join("else.rs"))?;
    let mut tamper = p.changes.clone();
    tamper[0].after = Some("fn other(){}".into());
    assert!(joint.check(&w.root, &tamper).is_err());
    t.guard(&w.home, &w.root, &p)?;
    let id = commit(&w.root, &w.home, &p.title, p.changes)?;
    // Simulate process death before Team::applied. Recovery uses the batch journal.
    let resumed = Team::load(&w.home, false)?;
    assert_eq!(resumed.board.applied, id);
    assert!(read(&w.root.join("a.rs"))?.contains("{ 2 }"));
    let undo = reverse(&w.root, &history(&w.home)[0])?;
    commit(&w.root, &w.home, "undo", undo)?;
    assert_eq!(
        jobs::fingerprint(&w.root, &AtomicBool::new(false))?,
        joint.base
    );
    Ok(())
}
#[test]
fn independent_workers_cancel_redirect_and_wait() -> Result<()> {
    let w = Workspace::new()?;
    let mut t = Team {
        board: w.board()?,
        running: true,
        slots: 2,
        ..Default::default()
    };
    let seen = Arc::new(AtomicUsize::new(0));
    let signals = seen.clone();
    t.seed = Some(TeamEngine::scripted(Arc::new(move |prompt, stop| {
        let v: Value = serde_json::from_str(prompt)?;
        signals.fetch_add(1, Ordering::SeqCst);
        let start = Instant::now();
        if v["agent"] == 1 {
            while !stop.load(Ordering::Acquire) && start.elapsed() < Duration::from_secs(4) {
                std::thread::yield_now()
            }
            return Ok(patch("0", "9")); // Deliberately late. This operation must be discarded.
        }
        Ok(patch("0", "3"))
    })));
    for i in t.board.ready() {
        let task = t.board.prepare(&w.home, &w.root, i)?;
        t.launch(task, true)?
    }
    let start = Instant::now();
    while seen.load(Ordering::SeqCst) != 2 {
        ensure!(
            start.elapsed() < Duration::from_secs(3),
            "workers not independent"
        );
        std::thread::yield_now()
    }
    t.cancel(&[0]);
    t.board.tell(Some(0), "Schimbă obiectivul");
    while !t.active.is_empty() {
        t.poll(&w.home, &w.root)?;
        ensure!(
            start.elapsed() < Duration::from_secs(4),
            "late cancellation"
        );
    }
    assert!(t.board.people[0].blob.is_empty());
    assert_eq!(t.board.people[1].step, 1);
    assert_eq!(t.board.ready(), vec![0]);
    assert!(t.board.people[1].messages.is_empty());
    t.suspend(&w.home)?;
    let mut t = Team::load(&w.home, false)?;
    assert!(!t.running);
    let task = t.board.prepare(&w.home, &w.root, 0)?;
    assert!(task.request.contains("Schimbă obiectivul"));
    t.board.accept(&w.home, &w.root, task, &patch("0", "2"))?;
    assert_eq!(t.board.ready(), vec![0, 1]);
    t.board.tell(None, "Pentru toți");
    assert!(t
        .board
        .people
        .iter()
        .all(|p| p.messages.last().unwrap() == "Pentru toți" && !p.blob.is_empty()));
    Ok(())
}
#[test]
fn overlapping_paths_remain_isolated_and_revocable() -> Result<()> {
    let w = Workspace::new()?;
    let mut b = w.board()?;
    b.people[1].file = "a.rs".into();
    for i in 0..2 {
        let task = b.prepare(&w.home, &w.root, i)?;
        b.accept(&w.home, &w.root, task, &patch("0", &format!("{}", i + 1)))?;
    }
    assert!(b.changes(&w.home, &w.root, None).is_err());
    assert_eq!(b.changes(&w.home, &w.root, Some(0))?.len(), 1);
    b.people[0].revoked = true;
    let chosen = b.changes(&w.home, &w.root, None)?;
    assert!(chosen[0].after.as_ref().unwrap().contains("{ 2 }"));
    atomic(&w.root.join("a.rs"), b"changed outside")?;
    assert!(b.changes(&w.home, &w.root, None).is_err());
    assert!(
        b.add(".env").is_err() && b.add("../other").is_err() && b.add(contracts::FILE).is_err()
    );
    Ok(())
}
#[test]
fn prerequisites_invalidate_downstream_only() -> Result<()> {
    let w = Workspace::new()?;
    let mut b = w.board()?;
    b.add("c.rs")?;
    b.people[1].depends = Some(0);
    b.people[2].depends = Some(1);
    assert_eq!(b.ready(), vec![0]);
    for i in 0..3 {
        let t = b.prepare(&w.home, &w.root, i)?;
        b.accept(&w.home, &w.root, t, DONE)?;
    }
    b.tell(Some(1), "Refă această parte");
    assert!(b.people[0].done && !b.people[1].done && !b.people[2].done);
    assert_eq!(b.ready(), vec![1]);
    b.people[0].depends = Some(2);
    assert!(b.validate().is_err());
    Ok(())
}
#[test]
fn pagination_content_and_scope_guards() -> Result<()> {
    let w = Workspace::new()?;
    let mut b = w.board()?;
    atomic(
        &w.root.join("a.rs"),
        format!("a{}// capăt", "ț".repeat(PAGE)).as_bytes(),
    )?;
    let t = b.prepare(&w.home, &w.root, 0)?;
    assert!(b.accept(&w.home, &w.root, t, DONE).is_err());
    for r in [
        patch("ț", "a"),
        patch("capăt", "altceva"),
        r#"{"action":"done","note":"x","path":"b.rs"}"#.into(),
    ] {
        let t = b.prepare(&w.home, &w.root, 0)?;
        assert!(b.accept(&w.home, &w.root, t, &r).is_err());
    }
    for _ in 0..2 {
        let t = b.prepare(&w.home, &w.root, 0)?;
        b.accept(&w.home, &w.root, t, r#"{"action":"next","note":"citit"}"#)?;
    }
    let task = b.prepare(&w.home, &w.root, 0)?;
    b.accept(&w.home, &w.root, task, &patch("capăt", "final"))?;
    atomic(&b.blob_dir(&w.home, 0).join(&b.people[0].blob), b"tamper")?;
    assert!(b.source(&w.home, &w.root, 0).is_err());
    Ok(())
}
#[test]
fn repeated_invalid_steps_trip_breaker() -> Result<()> {
    let w = Workspace::new()?;
    let mut t = Team {
        board: w.board()?,
        running: true,
        ..Default::default()
    };
    t.seed = Some(TeamEngine::scripted(Arc::new(|_, _| Ok("not json".into()))));
    drive(&mut t, &w)?;
    assert!(t
        .board
        .people
        .iter()
        .all(|p| p.fails == 3 && p.paused && p.blob.is_empty()));
    assert!(t.board.joint.is_none());
    Ok(())
}

#[test]
fn addressed_note_reaches_only_next_peer_context_and_survives_restart() -> Result<()> {
    let w = Workspace::new()?;
    let mut b = w.board()?;
    let draft = |to| {
        json!({"action":"patch","old":"{ 0 }","new":"{ 2 }","note":"contract","signal":{"to":to,"text":"funcția a întoarce 2"}}).to_string()
    };
    for invalid in [0, 1, 3] {
        // The change stands on its own. Only the misaddressed message is dropped.
        let mut b = w.board()?;
        let task = b.prepare(&w.home, &w.root, 0)?;
        b.accept(&w.home, &w.root, task, &draft(invalid))?;
        assert!(!b.people[0].blob.is_empty() && b.signal.is_none());
        assert!(b.people.iter().all(|p| p.inbox.is_empty()));
        assert!(b.events.iter().any(|e| e.2.starts_with("Mesaj ignorat")));
    }
    let task = b.prepare(&w.home, &w.root, 0)?;
    b.accept(&w.home, &w.root, task, &draft(2))?;
    assert_eq!(b.signal.map(|s| (s.0, s.1)), Some((0, 1)));
    assert!(b.people[0].inbox.is_empty() && b.people[1].messages.is_empty());
    b.save(&w.home)?;
    let mut loaded = Team::load(&w.home, false)?;
    assert!(loaded.board.signal.is_none());
    let req = loaded.board.prepare(&w.home, &w.root, 1)?;
    let value: Value = serde_json::from_str(&req.request)?;
    assert_eq!(value["inbox"][0][0], 1);
    assert_eq!(value["inbox"][0][2], "funcția a întoarce 2");
    assert!(loaded.board.report(&w.home, 1)?.contains("A1 → A2"));
    Ok(())
}

#[test]
fn office_surface_and_review_reject_conflict_then_commit() -> Result<()> {
    unsafe extern "C" {
        fn arg_surface_begin(p: *mut u8, len: usize, w: i32, h: i32, stride: i32, t: f32) -> i32;
        fn arg_surface_end() -> i32;
    }
    let frame = |app: &mut App| -> Result<String> {
        let mut pixels = vec![0u32; 1360 * 820];
        ensure!(
            unsafe {
                arg_surface_begin(
                    pixels.as_mut_ptr().cast(),
                    pixels.len() * 4,
                    1360,
                    820,
                    5440,
                    2.,
                )
            } == 0,
            "Suprafață"
        );
        app.draw(1360., 820., 2., false);
        ensure!(unsafe { arg_surface_end() } == 0, "Cadru");
        assert!(pixels.iter().any(|b| b & 255 > 222));
        Ok(sha(pixels
            .iter()
            .flat_map(|x| x.to_ne_bytes())
            .collect::<Vec<_>>()))
    };
    let click = |app: &mut App, name: &str| -> Result<()> {
        let (_, action) = app
            .hit
            .iter()
            .rev()
            .find(|(r, k)| r.2 > 0. && r.3 > 0. && k == name)
            .context("Buton inactiv")?
            .clone();
        app.action(&action)
    };
    let w = Workspace::new()?;
    let mut app = App::new(w.root.clone(), true, true)?;
    app.home = w.home.clone();
    app.team.board = w.board()?;
    app.team_action("show")?;
    let overview = frame(&mut app)?;
    click(&mut app, "team:select:1")?;
    assert_eq!(app.team.selected, 1);
    click(&mut app, "team:zoom")?;
    assert_ne!(frame(&mut app)?, overview);
    click(&mut app, "team:zoom")?;
    app.team.seed = Some(TeamEngine::scripted(Arc::new(|request, _| {
        let v: Value = serde_json::from_str(request)?;
        Ok(if v["step"] == 0 {
            if v["agent"] == 1 {
                patch("0", "2")
            } else {
                patch("0", "3")
            }
        } else {
            DONE.into()
        })
    })));
    app.team_action("native")?;
    app.team.tick(&w.home, &w.root, true, false)?;
    assert!(!app.team.active.is_empty());
    assert_ne!(overview, frame(&mut app)?);
    drive(&mut app.team, &w)?;
    assert!(app.team.board.joint.as_ref().is_some_and(|r| r.ok));
    frame(&mut app)?;
    click(&mut app, "team:preview")?;
    assert_eq!(app.pending.as_ref().unwrap().changes.len(), 2);
    frame(&mut app)?;
    click(&mut app, "decline")?;
    assert!(app.pending.is_none());
    let file = w.root.join("a.rs");
    let before = fs::read(&file)?;
    assert!(read(&file)?.contains("{ 0 }"));
    frame(&mut app)?;
    click(&mut app, "team:preview")?;
    frame(&mut app)?;
    atomic(&file, b"fn changed_elsewhere(){}")?;
    assert!(click(&mut app, "apply").is_err());
    assert_eq!(read(&file)?, "fn changed_elsewhere(){}");
    atomic(&file, &before)?;
    let approved = app.pending.as_ref().unwrap().changes.clone();
    app.pending.as_mut().unwrap().changes[0].after = Some("fn changed_after_tests(){}".into());
    assert!(click(&mut app, "apply").is_err());
    app.pending.as_mut().unwrap().changes = approved;
    click(&mut app, "apply")?;
    assert!(app.pending.is_none() && !app.team.board.applied.is_empty());
    assert!(read(&file)?.contains("{ 2 }"));
    assert!(read(&w.root.join("b.rs"))?.contains("{ 3 }"));
    Ok(())
}

#[test]
fn orbit_selects_front_seat_without_opening_file() -> Result<()> {
    let w = Workspace::new()?;
    for j in 2..24 {
        atomic(
            &w.root.join(format!("c{j}.rs")),
            format!("fn f{j}() {{}}").as_bytes(),
        )?;
    }
    let mut app = App::new(w.root.clone(), true, true)?;
    app.home = w.home.clone();
    app.assign_seats(6)?;
    assert!(app.assign_seats(3).is_err());
    app.team.visible = true;
    let t = &mut app.team;
    t.rotation(R(0., 0., 1000., 500.), 0., true);
    assert!(t.grab(500., 439., "team:file:0"));
    assert!(t.motion(502., 438., true));
    assert_eq!(t.release().as_deref(), Some("team:file:0"));
    assert!(t.grab(500., 439., "team:file:0"));
    t.motion(314., 437., true);
    assert_eq!(t.selected, 1);
    assert!(t.release().is_none());
    assert!(t.grab(360., 350., "team:select:4"));
    assert!(!t.motion(510., 355., false));
    assert!(t.release().is_none());
    t.closeup = true;
    assert!(t.grab(360., 350., "team:select:4"));
    t.motion(510., 355., true);
    assert_eq!(t.selected, 0);
    assert!(t.release().is_none());
    app.assign_seats(24)?;
    assert_eq!(app.team.board.members().count(), 24);
    assert!(app.assign_seats(25).is_err());
    assert!(app
        .team
        .board
        .members()
        .all(|(_, p)| !p.assigned_preview.is_empty()));
    Ok(())
}

#[test]
fn extension_approval_review_revocation_and_upgrade() -> Result<()> {
    let w = Workspace::new()?;
    let pkg = include_str!("../../docs/igiena-rust.json");
    atomic(&w.root.join("rules.json"), pkg.as_bytes())?;
    atomic(&w.root.join("a.rs"), b"fn f(){ result.unwrap(); todo!() }")?;
    let mut app = App::new(w.root.clone(), true, true)?;
    app.home = w.home.clone();
    app.open("rules.json")?;
    app.action("sdk:install")?;
    assert!(!w.home.join("extensions-v1.json").exists());
    let allow = app.query.take().unwrap().items[1].1.clone();
    assert!(app.action("sdk:grant:000").is_err());
    app.action(&allow)?;
    assert!(app.action(&allow).is_err());
    app.open("a.rs")?;
    app.action("sdk:run:igiena-rust:verifica-marcaje")?;
    assert!(app.output.iter().any(|l| l.contains("a.rs#1")));
    app.action("sdk:run:igiena-rust:expliciteaza-eroarea")?;
    assert!(read(&w.root.join("a.rs"))?.contains(".unwrap()"));
    app.action("sdk:toggle:igiena-rust")?;
    assert!(app.apply().is_err());
    app.pending = None;
    let v2 = pkg.replace("\"version\": 1", "\"version\": 2");
    atomic(&w.root.join("edition.json"), v2.as_bytes())?;
    app.open("edition.json")?;
    app.action("sdk:install")?;
    let allow = app.query.take().unwrap().items[1].1.clone();
    app.action(&allow)?;
    app.open("a.rs")?;
    assert!(app.action("sdk:run:igiena-rust:verifica-marcaje").is_err());
    app.action("sdk:toggle:igiena-rust")?;
    app.action("sdk:run:igiena-rust:expliciteaza-eroarea")?;
    app.apply()?;
    assert!(read(&w.root.join("a.rs"))?.contains(".expect("));
    app.action("sdk:remove:igiena-rust")?;
    assert!(app.action("sdk:run:igiena-rust:verifica-marcaje").is_err());
    Ok(())
}
#[test]
fn hooks_fail_closed_and_file_rules_override_defaults() -> Result<()> {
    let w = Workspace::new()?;
    let pkg = json!({"api":1,"id":"local","version":1,"permissions":["read","rules"],
        "rules":[{"id":"format","stage":"before_agent","path":"a.rs","require":"fn a"},
               {"id":"format","stage":"before_agent","path":"*","require":"copyright"},
               {"id":"scope","stage":"before_patch","path":"a.rs","forbid":"{ 2 }"}]});
    let mut app = App::new(w.root.clone(), true, true)?;
    app.home = w.home.clone();
    for (name, field, value) in [
        ("bad", "api", json!(2)),
        ("no", "permissions", json!(["read"])),
        ("exec", "permissions", json!(["exec"])),
        ("unknown", "command", json!("exec")),
    ] {
        let mut bad = pkg.clone();
        bad[field] = value;
        let file = format!("{name}.json");
        atomic(&w.root.join(&file), &serde_json::to_vec(&bad)?)?;
        app.open(&file)?;
        assert!(app.action("sdk:install").is_err());
    }
    let mut b = w.board()?;
    b.prepare(&w.home, &w.root, 1)?;
    assert!(b.events.iter().all(|(_, name, _)| name != "Regulă"));
    atomic(&w.root.join("pkg.json"), &serde_json::to_vec(&pkg)?)?;
    app.open("pkg.json")?;
    app.action("sdk:install")?;
    let allow = app.query.take().unwrap().items[1].1.clone();
    app.action(&allow)?;
    assert!(b.prepare(&w.home, &w.root, 1).is_err());
    let request = b.prepare(&w.home, &w.root, 0)?;
    assert!(b
        .events
        .iter()
        .any(|(_, name, receipt)| name == "Regulă" && receipt.contains("local@1")));
    assert!(b
        .accept(&w.home, &w.root, request, &patch("{ 0 }", "{ 2 }"))
        .is_err());
    assert!(b.people[0].blob.is_empty());
    let w2 = Workspace::new()?;
    assert!(w2.board()?.prepare(&w2.home, &w2.root, 1).is_ok());
    atomic(&w.home.join("extensions-v1.json"), b"{")?;
    assert!(b.prepare(&w.home, &w.root, 0).is_err());
    Ok(())
}

#[test]
fn shared_index_context_is_scoped_validated_and_revocable() -> Result<()> {
    let w = Workspace::new()?;
    atomic(
        &w.root.join("reference.rs"),
        b"pub fn distinct_symbol() {}\n",
    )?;
    let mut app = App::new(w.root.clone(), true, true)?;
    app.home = w.home.clone();
    app.team.board = w.board()?;
    app.team.board.goal = "distinct_symbol".into();
    app.index_team()?;
    let start = Instant::now();
    while !app.poll_index()? {
        ensure!(start.elapsed() < Duration::from_secs(8), "timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    for i in [0, 1] {
        let task = app.team.board.prepare(&w.home, &w.root, i)?;
        let data: Value = serde_json::from_str(&task.request)?;
        assert!(data["project_excerpts"]
            .as_str()
            .unwrap()
            .contains("[reference.rs#1-1 sha256="));
    }
    atomic(&w.root.join("reference.rs"), b"pub fn changed() {}\n")?;
    assert!(app.team.board.prepare(&w.home, &w.root, 0).is_err());
    app.action("clearteam")?;
    assert!(!app
        .team
        .board
        .prepare(&w.home, &w.root, 0)?
        .request
        .contains("reference.rs#"));
    Ok(())
}
#[test]
fn a_repeated_change_ends_the_work_and_indentation_is_forgiven() -> Result<()> {
    let w = Workspace::new()?;
    atomic(&w.root.join("a.rs"), b"pub fn a() -> i32 {\n    let x = 0;\n    x\n}\n")?;
    atomic(&w.root.join(contracts::FILE), br#"[{"path":"a.rs","contains":["let x = 2;"]},{"path":"b.rs","contains":["{ 3 }"]}]"#)?;
    let mut t = Team { board: w.board()?, running: true, ..Default::default() };
    t.seed = Some(TeamEngine::scripted(Arc::new(|request, _| {
        let v: Value = serde_json::from_str(request)?;
        Ok(if v["agent"] == 1 {
            patch("  let x = 0;\n  x", "  let x = 2;\n  x")
        } else {
            patch("{ 0 }", "{ 3 }")
        })
    })));
    drive(&mut t, &w)?;
    for p in &t.board.people {
        assert!(p.done && p.step == 2 && p.fails == 0, "{} {}", p.step, p.error);
    }
    assert!(t.board.changes(&w.home, &w.root, None)?.iter().any(|c| c.after.as_deref().is_some_and(|s| s.contains("\n    let x = 2;\n    x\n"))));
    Ok(())
}
#[test]
fn rust_slips_and_reported_lines() {
    let bad = "fn aria(a:u32)->u32{a}\nmod tests {\n use super::*;\n #[test]\n fn aria() { assert_eq!(aria(1), 1); }\n}\n";
    let (good, names) = unshadow("src/lib.rs", bad.into());
    assert!(names == ["aria"] && good.contains("fn aria_corect() { assert_eq!(aria(1), 1); }") && good.contains("pub") == bad.contains("pub"));
    assert_eq!(unshadow("src/lib.rs", good.clone()), (good.clone(), vec![]));
    // The same test sent once more is recognised under its new name.
    assert!(!holds(&good, bad) && repeated("src/lib.rs", &good, "", bad));
    assert!(!repeated("src/lib.rs", &good, "", "fn altceva() {}"));
    assert_eq!(unshadow("a.py", bad.into()).0, bad);
    assert!(rust_slip("tests/a.rs", &good).unwrap().contains("crate"));
    assert!(rust_slip("tests/a.rs", &format!("use mic::*;\n{good}")).is_none());
    let two = "#[test]\nfn a() { b(); }\n#[test]\nfn b() { a_mic(); }\nfn a_mic() {}";
    assert_eq!(unshadow("src/a.rs", two.into()).0, two);
    let report = "Cargo test\nsrc/lib.rs:5:20: error[E0061]: takes 0 arguments\nsrc/lib.rs:1:1: warning: unused\nsrc/lib.rs:900:1: error: x";
    let lines = pointed(report, "src/lib.rs", bad);
    assert!(lines.len() == 1 && lines[0].contains("fn aria()") && lines[0].contains("E0061"));
}
