//! Manual owner-run regression suite. No network and no model.
use super::*;
fn change(name: &str, a: &str, b: &str) -> Change {
    Change {
        path: name.into(),
        before: Some(a.into()),
        after: Some(b.into()),
    }
}
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let p = std::env::temp_dir().join(format!("argus-{}", unique()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn utf8_grouped_undo() {
    let mut d = Doc::from("a.rs".into(), Some("țară\r\nab".into()));
    let finish = d.group_start();
    d.edit("", 1);
    d.edit("", 1);
    finish(&mut d);
    assert_eq!(d.saved(), "ră\r\nab");
    d.undo(false);
    assert_eq!(d.saved(), "țară\r\nab");
    d.undo(true);
    assert_eq!(d.text, "ră\nab");
}
#[test]
fn fold_keeps_source() {
    let source = "fn x() {\n if true {\n }\n}\nnext";
    let mut d = Doc::from("x.rs".into(), Some(source.into()));
    d.toggle_fold(0);
    assert_eq!(d.visible(), vec![0, 4]);
    assert_eq!(d.text, source);
    d.toggle_fold(0);
    assert_eq!(d.visible().len(), 5)
}
#[test]
fn batch_refuses_changed_second_file() -> Result<()> {
    let root = Scratch::new();
    let home = Scratch::new();
    fs::write(root.0.join("a"), "A")?;
    fs::write(root.0.join("b"), "conflict")?;
    assert!(commit(
        &root.0,
        &home.0,
        "batch",
        vec![change("a", "A", "X"), change("b", "B", "Y")]
    )
    .is_err());
    assert_eq!(read(&root.0.join("a"))?, "A");
    assert_eq!(read(&root.0.join("b"))?, "conflict");
    Ok(())
}
#[test]
fn roundtrip_saved_transaction() -> Result<()> {
    let root = Scratch::new();
    let home = Scratch::new();
    fs::write(root.0.join("a"), "1")?;
    commit(
        &root.0,
        &home.0,
        "edit",
        vec![
            change("a", "1", "2"),
            Change {
                path: "b".into(),
                before: None,
                after: Some("3".into()),
            },
        ],
    )?;
    let edits = reverse(&root.0, &history(&home.0)[0])?;
    commit(&root.0, &home.0, "reverse", edits)?;
    assert_eq!(read(&root.0.join("a"))?, "1");
    assert!(!root.0.join("b").exists());
    Ok(())
}
#[test]
fn proposal_requires_exactly_one_match() {
    let files = [change("a", "abc abc", ""), change("b", "abc\r\n", "")];
    for name in ["a", "outside"] {
        let data = serde_json::json!([{"path":name,"old":"abc","new":"X"}]);
        assert!(workflow::proposal(&files, &data.to_string()).is_err())
    }
    let result = workflow::proposal(&files, r#"[{"path":"b","old":"abc","new":"X"}]"#).unwrap();
    assert_eq!(result[0].after.as_deref(), Some("X\r\n"));
}
#[test]
fn path_limits() -> Result<()> {
    let r = Scratch::new();
    std::os::unix::fs::symlink("/tmp", r.0.join("link"))?;
    fs::write(r.0.join("file"), "x")?;
    for p in ["../escape", "/tmp/demo", ".git/index", "link/data", "file/data", "file/a/b"] {
        assert!(safe(&r.0, p).is_err())
    }
    let new = |after: Option<&str>, before: Option<&str>| Change {
        path: "nou/dir/a.txt".into(),
        before: before.map(Into::into),
        after: after.map(Into::into),
    };
    commit(&r.0, &r.0, "test", vec![new(Some("text"), None)])?;
    assert_eq!(fs::read_to_string(r.0.join("nou/dir/a.txt"))?, "text");
    Ok(())
}
#[test]
fn coalesce_missed_reminders() {
    let mut state = State::default();
    state.steps.push(Step {
        title: "A".into(),
        due: now() - 86400,
        repeat: 60,
        ..Default::default()
    });
    assert_eq!(state.clock(), Some("A".into()));
    assert_eq!(state.clock(), None);
    assert_eq!(state.steps[0].hits, 1);
}
#[test]
fn interrupted_jobs_require_user_resume() -> Result<()> {
    let home = Scratch::new();
    let mut state = State::load(&home.0, true)?;
    state.active_mut().queue.push(Job {
        status: "în curs".into(),
        ..Default::default()
    });
    state.save(&home.0)?;
    let loaded = State::load(&home.0, false)?;
    assert_eq!(loaded.active().queue[0].status, "întrerupt");
    Ok(())
}
#[test]
fn merge_keeps_requested_side() -> Result<()> {
    let body = "before\n<<<<<<< ours\nA\n||||||| base\nbase\n=======\nB\n>>>>>>> theirs\nafter\n";
    assert_eq!(git::resolution(body, "theirs")?, "before\nB\nafter\n");
    Ok(())
}

#[test]
fn interrupted_answers_are_restored_once_per_saved_state() -> Result<()> {
    let dir = Scratch::new();
    let mut before = State::load(&dir.0, true)?;
    let c = before.active_mut();
    c.interrupted = "Am găsit un fișier".into();
    c.draft = "încă scriu".into();
    c.queue.push(Job {
        status: "în curs".into(),
        redirect: true,
        ..Default::default()
    });
    before.save(&dir.0)?;
    let after = State::load(&dir.0, false)?;
    assert_eq!(after.active().draft, "încă scriu");
    assert_eq!(after.active().log[0].1, "Am găsit un fișier");
    assert!(after.active().interrupted.is_empty());
    assert!(!after.active().queue[0].redirect);
    after.save(&dir.0)?;
    assert_eq!(State::load(&dir.0, false)?.active().log.len(), 1);
    Ok(())
}
#[test]
fn stopped_dictation_stays_in_its_chat() -> Result<()> {
    let dir = Scratch::new();
    let mut app = App::new(dir.0.clone(), true, true)?;
    app.state.chats.push(Chat::default());
    app.state.current = 1;
    app.talk.session = 0;
    app.talk.partial = "această replică".to_owned();
    app.stop_voice();
    app.stop_voice();
    assert_eq!(app.state.chats[0].log.len(), 1);
    assert!(app.state.chats[0].queue.is_empty());
    assert!(app.state.chats[1].log.is_empty());
    Ok(())
}
