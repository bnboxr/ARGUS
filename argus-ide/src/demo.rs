//! Explicit film export only. Synthetic voices, script and timing, no inference.
//! Never reuse a demo transcript or a demo audio event in an interactive session.
use super::{sound::Meter, voice::Phase, App};
pub const PCM: &[u8] = include_bytes!("../media/Dialog.pcm");
pub const FRAMES: usize = 375;
const YOU: &str = "Argus, can you hear me?";
const REPLY: &str = "Yes. As we speak, you can follow both sides of our conversation in the chat.";
pub fn frame(app: &mut App, meter: &mut Meter, i: usize) {
    assert!(app.render);
    app.brand = i < 66;
    app.dialogue = (155..351).contains(&i);
    app.state.active_mut().title = "Demo audio".into();
    let reply = i >= 177;
    if i == 96 || i == 177 {
        *meter = Meter::default();
        app.talk.history.fill(0.);
    }
    let b = &PCM[(i * 16000 / 30) * 2..((i + 1) * 16000 / 30) * 2];
    let input: Vec<i16> = b
        .chunks_exact(2)
        .map(|p| i16::from_le_bytes([p[0], p[1]]))
        .collect();
    for block in input.chunks(160) {
        meter.push(block, 16000, reply);
        app.talk.level(meter.value);
    }
    let parts = |s: &str, num: usize| s.split_whitespace().take(num).collect::<Vec<_>>().join(" ");
    let (phase, msg) = match i {
        0..=89 => (Phase::Idle, ""),
        90..=150 => {
            app.talk.partial = parts(YOU, i.saturating_sub(96) / 10);
            (Phase::Hearing, "Te ascult · demo")
        }
        151..=158 => (Phase::Decoding, "Transcriere · demo"),
        159..=176 => {
            if i == 159 {
                app.talk.partial.clear();
                app.state
                    .active_mut()
                    .log
                    .push(("Tu · voce".into(), YOU.into()));
            }
            (Phase::Waiting, "Răspuns · demo")
        }
        177..=345 => {
            if i < 263 {
                app.stream = parts(REPLY, 1 + (i - 177) / 5).into_bytes();
            } else if i == 263 {
                app.stream.clear();
                app.state
                    .active_mut()
                    .log
                    .push(("ARGUS".into(), REPLY.into()));
            }
            (Phase::Speaking, "ARGUS vorbește · demo")
        }
        _ => (Phase::Idle, "Demo · voci sintetice"),
    };
    app.talk.phase = phase;
    app.talk.status = msg.into();
}
