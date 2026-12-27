//! Only the public replacement in a top-level patch can reach a monitor.
//! Partial JSON strings and UTF-8 token boundaries never enter the editor.
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Clone)]
pub(crate) struct Monitor(Arc<Mutex<String>>);
impl Monitor {
    pub(crate) fn read(&self) -> Option<String> {
        self.0
            .try_lock()
            .ok()
            .filter(|s| !s.is_empty())
            .map(|s| s.clone())
    }
    pub(crate) fn push(&self, bytes: &[u8], last: &mut Option<Instant>) {
        if last.is_some_and(|t| t.elapsed() < Duration::from_millis(70)) {
            return;
        }
        *last = Some(Instant::now());
        let Some(value) = preview(bytes) else { return };
        if let Ok(mut slot) = self.0.try_lock() {
            *slot = value;
        }
    }
}

fn trim(s: &[u8]) -> &[u8] {
    s.trim_ascii_start()
}
fn preview(bytes: &[u8]) -> Option<String> {
    let mut s = trim(bytes);
    if s.starts_with(b"<think>") {
        let end = s.windows(8).position(|w| w == b"</think>")?;
        s = trim(&s[end + 8..]);
    }
    if let Some(after) = s.strip_prefix(b"```json") {
        s = trim(after)
    }
    s = trim(s.strip_prefix(b"{")?);
    let mut action = false;
    // Scan complete fields with serde_json so braces and quotes inside an
    // old value cannot masquerade as a new top-level field.
    for _ in 0..8 {
        let mut keys = serde_json::Deserializer::from_slice(s).into_iter::<String>();
        let key = keys.next()?.ok()?;
        s = trim(trim(&s[keys.byte_offset()..]).strip_prefix(b":")?);
        if key == "new" && action {
            let raw = s.strip_prefix(b"\"")?;
            let mut end = 0;
            while end < raw.len() {
                match raw[end] {
                    b'"' => break,
                    b'\\' => {
                        let n = if raw.get(end + 1) == Some(&b'u') {
                            6
                        } else {
                            2
                        };
                        if end + n > raw.len() {
                            break;
                        }
                        end += n;
                    }
                    x if x < 32 => return None,
                    _ => end += 1,
                }
            }
            let mut packet = s[..end + 1].to_vec();
            packet.push(b'"');
            let value =
                String::deserialize(&mut serde_json::Deserializer::from_slice(&packet)).ok()?;
            if value.is_empty() || super::clean(&value).is_err() {
                return None;
            }
            let tail = value.char_indices().rev().nth(1799).map_or(0, |(i, _)| i);
            return Some(
                value[tail..]
                    .chars()
                    .map(|ch| match ch {
                        '\n' => ch,
                        _ if ch.is_control() => ' ',
                        _ => ch,
                    })
                    .collect(),
            );
        }
        let mut values = serde_json::Deserializer::from_slice(s).into_iter::<serde_json::Value>();
        let val = values.next()?.ok()?;
        if key == "action" {
            if action || val != "patch" {
                return None;
            }
            action = true;
        }
        s = trim(trim(&s[values.byte_offset()..]).strip_prefix(b",")?);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_json_and_private_content() {
        let text = r#"<think>{"action":"patch","new":"intern"}</think>{"action":"patch","old":"\"new\":\"nu","new":"întâi\nfn adună() {\"da\"}\u0021","note":"abc"}"#;
        let mut seen = false;
        for i in 0..=text.len() {
            if let Some(s) = preview(&text.as_bytes()[..i]) {
                assert!("întâi\nfn adună() {\"da\"}!".starts_with(&s));
                if i < text.find("note").unwrap() {
                    seen = true
                }
            }
        }
        assert!(seen);
        assert_eq!(
            preview(text.as_bytes()).unwrap(),
            "întâi\nfn adună() {\"da\"}!"
        );
        assert!(preview(br#"{"action":"done","new":"x"}"#).is_none());
        assert!(preview(br#"{"signal":{"new":"a"}}"#).is_none());
        assert!(preview(b"<think>pending").is_none());
        let monitor = Monitor::default();
        monitor.push(text.as_bytes(), &mut None);
        assert_eq!(monitor.read(), preview(text.as_bytes()));
        assert!(Monitor::default().read().is_none());
    }
}
